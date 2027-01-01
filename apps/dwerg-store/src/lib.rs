//! Dwerg's Store. The view and its headless tests consume the same catalogue and transaction events.
mod browse;
mod built;
mod details;
#[cfg(test)]
#[path = "../tests/film/mod.rs"]
mod film;
mod instance;
mod jpeg_xl;
mod layout;
mod picks;
mod review_input;
mod settings;
mod transaction;
mod words;

use async_channel::{Receiver, Sender};
use dwerg_store::{App as Entry, AppId, Catalog, Error, Event, Offer, OfferId, Question, Rankings, Store, Support};
use nd::prelude::*;
use settings::Settings;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    thread,
    time::Duration,
};
use transaction::{Change, Notice, Running};

actions!(store, [Find, Back, Preferences, NoticeAction, RefreshSources]);

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Explore,
    Installed,
    Updates,
    Category(String),
    Search,
    App(AppId),
    Settings,
}

type Failures = Vec<(String, Error)>;

pub enum News {
    Activate,
    Availability(u64, usize, HashMap<OfferId, Error>, HashMap<OfferId, dwerg_store::Scope>, HashMap<OfferId, Support>),
    Permissions(u64, OfferId, Option<Vec<dwerg_store::Permission>>),
    Removal(u64, String, Box<Offer>, Result<dwerg_store::Removal, Error>),
    File(u64, String, Result<bool, Error>),
    Created(u64, Result<(), Error>),
    Local(Arc<Catalog>),
    Loaded(Arc<Catalog>),
    Rankings(Rankings),
    Results(u64, Vec<Arc<Entry>>, Failures),
    Transaction(Event),
    Saved(u64, Result<(), Error>),
}

struct History {
    page: Page,
    source: Option<OfferId>,
    details: details::Details,
    batches: usize,
    visible_bottom: f32,
}

pub struct View {
    store: Store,
    catalog: Arc<Catalog>,
    rankings: Rankings,
    picks: std::cell::OnceCell<picks::Picks>,
    send: Sender<News>,
    searches: Sender<(u64, String, Store)>,
    revision: u64,
    loading: bool,
    fetching: bool,
    searching: bool,
    query: String,
    results: Vec<Arc<Entry>>,
    failed: Failures,
    page: Page,
    previous: Vec<History>,
    restore: Option<f32>,
    packages: bool,
    opened: Option<Arc<Entry>>,
    failure: Option<(Change, Error)>,
    batches: usize,
    source: Option<OfferId>,
    details: details::Details,
    confirmation: Option<(String, Offer, String)>,
    checking_removal: bool,
    page_request: u64,
    availability_request: u64,
    checking: bool,
    refused: HashMap<OfferId, Error>,
    scopes: HashMap<OfferId, dwerg_store::Scope>,
    support: HashMap<OfferId, Support>,
    recorded: HashSet<OfferId>,
    focus: Option<&'static str>,
    files_focused: bool,
    settings: Settings,
    running: Option<Running>,
    notice: Option<Notice>,
    undo: Option<(String, Offer)>,
}

pub fn run() -> nd::Result<()> {
    Application::new(nd::manifest!()).run(|cx| {
        let (send, news) = async_channel::unbounded();
        let bus = match async_io::block_on(instance::begin(send.clone())) {
            Ok(Some(bus)) => bus,
            Ok(None) => std::process::exit(0),
            Err(error) => {
                tracing::error!("Could not claim the Store session: {error}");
                std::process::exit(1)
            }
        };
        cx.on_quit(move |_| drop(bus));
        let store = Store::open();
        if std::env::var_os("DWERG_STORE_FAKE").is_none() {
            let store = store.clone();
            let updates = send.clone();
            thread::spawn(move || {
                while !updates.is_closed() {
                    store.rankings(|lists| {
                        let _ = updates.send_blocking(News::Rankings(lists));
                    });
                    let elapsed = std::time::UNIX_EPOCH.elapsed().unwrap_or_default();
                    thread::sleep(Duration::from_secs(86400 - elapsed.as_secs() % 86400));
                }
            });
        }
        let window = start(cx, store, 1040., 760., send);
        follow(window.root().clone(), news);
    })
}

fn follow(window: Entity<View>, news: Receiver<News>) {
    let next = news.clone();
    nd::system::spawn(async move { next.recv().await }, move |received, cx| {
        let Ok(message) = received else { return };
        window.update(cx, |view, cx| view.hear(message, cx));
        follow(window, news);
    });
}

pub fn open(cx: &mut App, store: Store) -> (WindowHandle<View>, Receiver<News>) {
    open_at(cx, store, 1040., 760.)
}

pub fn open_at(cx: &mut App, store: Store, width: f32, height: f32) -> (WindowHandle<View>, Receiver<News>) {
    let (send, news) = async_channel::unbounded();
    (start(cx, store, width, height, send), news)
}

fn present(cx: &mut App, view: Entity<View>, width: f32, height: f32) -> WindowHandle<View> {
    cx.set_quit_when_windows_close(true);
    let options =
        WindowOptions::main("main").title("Store").size(size(px(width), px(height))).min_size(size(px(360.), px(420.)));
    cx.open_window(options, move |window, _| {
        let root = view.clone();
        window.on_should_close(move |_, cx| {
            let view = root.read(cx);
            if matches!(view.question(), Some((_, Question::Build(_)))) {
                return false;
            }
            if view.running.is_some() {
                cx.set_quit_when_windows_close(false);
            }
            root.update(cx, |view, _| {
                view.decline();
                view.leave_page();
            });
            true
        });
        view
    })
}

fn start(cx: &mut App, store: Store, width: f32, height: f32, send: Sender<News>) -> WindowHandle<View> {
    built::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("space", nd::actions::Confirm, Some("StoreChoice")),
        KeyBinding::new("space", nd::actions::Confirm, Some("StoreLink")),
        KeyBinding::new("enter", nd::actions::Confirm, Some("StoreLink")),
        KeyBinding::new("enter", NoticeAction, Some("StoreNotice")),
        KeyBinding::new("space", NoticeAction, Some("StoreNotice")),
        KeyBinding::new("enter", RefreshSources, Some("StoreRetry")),
        KeyBinding::new("space", RefreshSources, Some("StoreRetry")),
        KeyBinding::new("ctrl-r", RefreshSources, Some("Store")),
        KeyBinding::new("ctrl-f", Find, Some("Store")),
        KeyBinding::new("ctrl-,", Preferences, Some("Store")),
        KeyBinding::new("alt-left", Back, Some("Store")),
        KeyBinding::new("escape", Back, Some("Store")),
    ]);
    let (searches, requests) = async_channel::unbounded::<(u64, String, Store)>();
    let replies = send.clone();
    thread::spawn(move || {
        while let Ok(mut request) = requests.recv_blocking() {
            thread::sleep(Duration::from_millis(140));
            while let Ok(newer) = requests.try_recv() {
                request = newer;
            }
            let (revision, query, store) = request;
            let (results, failed) = async_io::block_on(store.search(&query));
            if replies.send_blocking(News::Results(revision, results, failed)).is_err() {
                break;
            }
        }
    });
    let view = cx.new(|_| {
        let settings = Settings::new(&store);
        let mut view = View {
            store,
            catalog: Arc::default(),
            rankings: Rankings::default(),
            picks: Default::default(),
            send,
            searches,
            revision: 0,
            loading: false,
            fetching: false,
            searching: false,
            query: String::new(),
            results: vec![],
            failed: vec![],
            page: Page::Explore,
            previous: vec![],
            batches: 1,
            source: None,
            details: details::Details::default(),
            confirmation: None,
            checking_removal: false,
            page_request: 0,
            availability_request: 0,
            checking: false,
            refused: HashMap::new(),
            scopes: HashMap::new(),
            support: HashMap::new(),
            recorded: HashSet::new(),
            failure: None,
            opened: None,
            packages: false,
            restore: None,
            focus: None,
            files_focused: false,
            settings,
            running: None,
            notice: None,
            undo: None,
        };
        view.load(false);
        view
    });
    let root = view.clone();
    cx.on_reopen(move |cx| {
        let active = cx.window_ids().next();
        let id = active.unwrap_or_else(|| present(cx, root.clone(), width, height).id());
        cx.activate_window(id);
    });
    present(cx, view, width, height)
}

impl View {
    fn load(&mut self, refresh: bool) {
        if self.loading || self.fetching || self.running.is_some() || self.checking_removal || self.settings.busy() {
            return;
        }
        self.loading = true;
        let (store, send) = (self.store.clone(), self.send.clone());
        thread::spawn(move || {
            let catalog = if refresh {
                thread::scope(|scope| {
                    scope.spawn(|| {
                        store.rankings(|lists| {
                            let _ = send.send_blocking(News::Rankings(lists));
                        });
                    });
                    async_io::block_on(store.refresh())
                })
            } else {
                async_io::block_on(store.startup(|local| {
                    let _ = send.send_blocking(News::Local(local));
                }))
            };
            let _ = send.send_blocking(News::Loaded(catalog));
        });
    }

    fn loaded(&mut self, catalog: Arc<Catalog>) {
        self.loading = false;
        if !Arc::ptr_eq(&self.catalog, &catalog) {
            self.replace_catalog(catalog);
            self.search();
            self.check_actions();
        }
    }

    fn search(&mut self) {
        self.revision += 1;
        self.failed.clear();
        self.searching = !self.query.trim().is_empty();
        self.results = self.catalog.search(&self.query);
        if self.searching {
            let _ = self.searches.try_send((self.revision, self.query.clone(), self.store.clone()));
        }
    }

    fn check_actions(&mut self) {
        self.availability_request += 1;
        self.refused.clear();
        self.scopes.clear();
        self.support.clear();
        let offers: Vec<_> = match self.page {
            Page::App(_) => self
                .current()
                .into_iter()
                .flat_map(|app| &app.offers)
                .filter(|o| {
                    o.support == Support::Unknown
                        || o.id.source == dwerg_store::SourceId::Aur
                        || matches!(o.support, Support::Fex(_))
                        || (o.installed.is_none() && !self.recorded.contains(&o.id))
                })
                .cloned()
                .collect(),
            Page::Updates => dwerg_store::updates(&self.catalog)
                .into_iter()
                .filter_map(|u| self.catalog.get(&u.app)?.offers.iter().find(|o| o.id == u.offer).cloned())
                .collect(),
            _ => vec![],
        };
        if let Some(app) = self.current() {
            let flatpaks: Vec<_> = app
                .offers
                .iter()
                .filter(|o| matches!(o.id.source, dwerg_store::SourceId::Flatpak(_)))
                .cloned()
                .collect();
            if !flatpaks.is_empty() {
                let (store, send, request) = (self.store.clone(), self.send.clone(), self.availability_request);
                thread::spawn(move || {
                    for offer in flatpaks {
                        let access = store.permissions(&offer);
                        let _ = send.send_blocking(News::Permissions(request, offer.id, access));
                    }
                });
            }
        }
        self.checking = !offers.is_empty();
        if self.checking && !self.settings.saving {
            let (store, send, request) = (self.store.clone(), self.send.clone(), self.availability_request);
            let updates = self.page == Page::Updates;
            let recorded = self.recorded.clone();
            thread::spawn(move || {
                let count = offers.len();
                let mut refused = HashMap::new();
                if updates {
                    let ids = offers.iter().map(|o| o.id.clone()).collect::<Vec<_>>();
                    refused.extend(store.update_refusals(&ids));
                }
                let check = |batch: &[Offer], mut refused: HashMap<OfferId, Error>| {
                    let mut scopes = HashMap::new();
                    let mut support = HashMap::new();
                    for offer in batch {
                        let fact = store.support(offer);
                        let id = offer.id.clone();
                        if let Some(provider) = fact.graphics_package() {
                            if updates || offer.installed.is_some() {
                                support.insert(id.clone(), fact);
                                refused.insert(
                                    id,
                                    Error::Unsupported(format!("Install {} before updating.", provider.name())),
                                );
                                continue;
                            }
                            if let Err(error) = store.scope(&provider) {
                                refused.insert(id.clone(), error);
                                support.insert(id, fact);
                                continue;
                            }
                        }
                        support.insert(id.clone(), fact.clone());
                        if fact.incompatible() {
                            if updates && let Some(reason) = details::processor_text(&fact, &id.source) {
                                refused.insert(id, Error::Unsupported(reason.into()));
                            }
                        } else if !updates && offer.installed.is_none() && !recorded.contains(&id) {
                            match store.scope(&id) {
                                Ok(scope) => {
                                    scopes.insert(id, scope);
                                }
                                Err(error) => {
                                    refused.insert(id, error);
                                }
                            }
                        }
                    }
                    send.send_blocking(News::Availability(request, count, refused, scopes, support)).is_ok()
                };
                let (recipes, others): (Vec<_>, Vec<_>) =
                    offers.into_iter().partition(|offer| offer.id.source == dwerg_store::SourceId::Aur);
                if !check(&others, refused) {
                    return;
                }
                // Recipe lookups can wait on the network. A slow one must not hold up the other sources.
                thread::scope(|scope| {
                    let workers = recipes.len().min(4);
                    for lane in 0..workers {
                        let (recipes, check) = (&recipes, &check);
                        scope.spawn(move || {
                            for offer in recipes.iter().skip(lane).step_by(workers) {
                                if !check(std::slice::from_ref(offer), HashMap::new()) {
                                    break;
                                }
                            }
                        });
                    }
                });
            });
        }
    }

    pub fn hear(&mut self, news: News, cx: &mut Context<Self>) {
        match news {
            News::Activate => cx.defer(App::reopen),
            News::Availability(request, count, refused, scopes, support) if request == self.availability_request => {
                self.refused.extend(refused);
                self.scopes.extend(scopes);
                self.support.extend(support);
                self.checking = self.support.len() < count;
            }
            News::Permissions(request, id, access) if request == self.availability_request => {
                self.details.access.insert(id, access);
            }
            News::Availability(..) | News::Permissions(..) => return,
            News::Removal(id, name, offer, result) if id == self.page_request => {
                self.removal_route(name, *offer, result)
            }
            News::File(id, file, result) if id == self.page_request => self.settings.checked(file, result),
            News::Created(id, result) if id == self.page_request => self.settings.created(result),
            News::Saved(id, result) => self.saved(id, result, cx),
            News::Removal(..) | News::File(..) | News::Created(..) => return,
            News::Rankings(rankings) => {
                self.rankings = rankings;
                if self.page != Page::Explore {
                    self.picks.take();
                } else if let Some(picks) = self.picks.get_mut() {
                    picks.refresh_on_leave = true;
                }
                return;
            }
            News::Local(catalog) => {
                self.fetching = true;
                self.loaded(catalog);
            }
            News::Loaded(catalog) => {
                self.fetching = false;
                self.loaded(catalog);
            }
            News::Results(id, found, failed) if id == self.revision => {
                self.results = found;
                self.failed = failed;
                self.searching = false;
                if matches!(self.page, Page::App(_)) {
                    self.check_actions();
                }
            }
            News::Results(..) => return,
            News::Transaction(event) => {
                if matches!(event, Event::Ended(Ok(())))
                    && let Some(window) = cx.window_ids().next()
                    && let Some(header) = cx.bounds_of(window, "app-header")
                {
                    self.details.header_size = Some(header.size);
                }
                self.transaction(event);
                if self.running.is_none() {
                    self.check_actions();
                }
                if (self.reviewing() || self.running.is_none()) && cx.window_ids().next().is_none() {
                    cx.defer(App::reopen);
                }
            }
        }
        cx.notify();
    }

    fn current(&self) -> Option<&Entry> {
        let Page::App(id) = &self.page else { return None };
        self.results
            .iter()
            .find(|app| &app.id == id)
            .or_else(|| self.catalog.get(id))
            .or_else(|| self.opened.as_ref().filter(|e| &e.id == id))
            .map(AsRef::as_ref)
    }

    fn leave_page(&mut self) {
        if self.picks.get().is_some_and(|picks| picks.refresh_on_leave) {
            self.picks.take();
        }
        self.page_request += 1;
        self.checking_removal = false;
        self.confirmation = None;
        self.settings.creating = false;
    }

    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.reviewing() {
            return;
        }
        if page == Page::Search
            && let Some(at) = self.previous.iter().rposition(|entry| entry.page == Page::Search)
        {
            self.previous.truncate(at + 1);
            self.back(cx);
            return;
        }
        if self.page != page {
            self.leave_page();
        }
        if page == Page::Settings && self.page != page && !self.settings.saving {
            self.settings = Settings::new(&self.store);
            self.check_file();
        }
        if matches!(page, Page::Explore | Page::Installed | Page::Updates) {
            self.previous.clear();
            self.query.clear();
            self.search();
        } else if page != self.page {
            self.previous.push(History {
                page: self.page.clone(),
                source: self.source.clone(),
                details: std::mem::take(&mut self.details),
                batches: self.batches,
                visible_bottom: 0.,
            });
            // Event handlers borrow the tree. Read its last frame once dispatch gives it back.
            let view = cx.entity();
            let id = self.page_id();
            cx.defer(move |cx| {
                let Some(window) = cx.window_ids().next() else { return };
                if let (Some(port), Some(start)) = (cx.bounds_of(window, &id), cx.bounds_of(window, "page-origin")) {
                    view.update(cx, |v, _| {
                        if let Some(entry) = v.previous.last_mut() {
                            let offset = port.origin.y - start.origin.y;
                            if offset > 0. {
                                entry.visible_bottom = offset + port.size.height;
                            }
                        }
                    });
                }
            });
        }
        if let Page::App(id) = &page {
            self.opened = self.results.iter().find(|e| &e.id == id).cloned().or_else(|| self.catalog.get(id).cloned());
        }
        if page == Page::Installed {
            self.packages = false;
        }
        self.page = page;
        self.source = None;
        self.details = details::Details::default();
        self.check_actions();
        self.batches = 1;

        self.focus = (self.page == Page::Search).then_some("search");
        cx.notify();
    }

    fn back(&mut self, cx: &mut Context<Self>) {
        if self.details.enlarged && !self.reviewing() {
            self.close_picture(cx);
            return;
        }
        self.leave_page();
        if let Some((id, _)) = self.question() {
            self.answer_key(id, false);
        } else if let Some(History { page, source, details, batches, visible_bottom }) = self.previous.pop() {
            self.restore = (visible_bottom > 0.).then_some(visible_bottom - 1.);
            if self.page == Page::Search {
                self.query.clear();
                self.search();
            }
            self.page = page;
            if self.page == Page::Settings && !self.settings.saving {
                self.settings = Settings::new(&self.store);
                self.check_file();
            }
            self.check_actions();
            self.source = source;
            self.details = details;
            self.batches = batches;
            self.focus = (self.page == Page::Search).then_some("search");
        } else {
            self.show(Page::Explore, cx);
        }
        cx.notify();
    }

    fn page_id(&self) -> String {
        if self.reviewing() { "review".into() } else { format!("page-{:?}", self.page) }
    }

    fn refresh_button(&self, cx: &Context<Self>) -> Button {
        let busy = self.loading || self.fetching || self.running.is_some() || self.settings.busy();
        button("refresh", "Check again").tab_stop(!busy).disabled(busy).key_context("StoreRetry").on_click(cx.listener(
            |this, _: &ClickEvent, _, cx| {
                this.load(true);
                cx.notify();
            },
        ))
    }

    fn empty(&self, title: &str, hint: &str, cx: &Context<Self>) -> AnyElement {
        status_page(title.to_owned())
            .icon(Icon::Globe)
            .description(hint.to_owned())
            .child(self.refresh_button(cx))
            .into_any_element()
    }

    fn body(&self, layout: layout::Layout, scale: f32, cx: &Context<Self>) -> AnyElement {
        if let Some(review) = self.review(cx) {
            return review;
        }
        if self.page == Page::Settings {
            return self.preferences(cx);
        }
        if self.page == Page::Explore {
            return self.explore(layout, scale, cx);
        }
        if self.loading && self.catalog.apps().is_empty() {
            return status_page("Loading apps…").icon(Icon::Clock).into_any_element();
        }
        if self.current().is_none()
            && self.catalog.apps().is_empty()
            && let Some((_, error)) = self.catalog.failed.first()
        {
            return if matches!(error, Error::Offline(_)) {
                self.empty("You’re offline", "Connect to the internet and try again.", cx)
            } else {
                self.empty("Couldn’t load apps", &transaction::reason(error), cx)
            };
        }
        match &self.page {
            Page::App(_) => match self.current() {
                Some(entry) => self.details(entry, layout, scale, cx),
                None if self.searching => status_page("Checking sources…").icon(Icon::Clock).into_any_element(),
                None => self.empty("App unavailable", "Check your sources for changes.", cx),
            },
            Page::Search if self.query.trim().is_empty() => status_page("Search apps")
                .icon(Icon::Search)
                .description("Type an app name or keyword.")
                .into_any_element(),
            Page::Search if self.searching && self.results.is_empty() => {
                status_page("Searching…").icon(Icon::Search).into_any_element()
            }
            Page::Search => {
                self.filtered(&self.results.iter().map(AsRef::as_ref).collect::<Vec<_>>(), layout.narrow, cx)
            }
            Page::Installed | Page::Category(_) => self.filtered(&self.entries(), layout.narrow, cx),
            Page::Updates => self.updates(cx),
            Page::Settings | Page::Explore => unreachable!(),
        }
    }

    fn entries(&self) -> Vec<&Entry> {
        self.catalog.apps().iter().map(AsRef::as_ref).collect()
    }

    fn header(&self, narrow: bool, cx: &Context<Self>) -> Toolbar {
        if let Some((_, question)) = self.question() {
            return toolbar().title(match question {
                Question::Build(_) => "Review PKGBUILD",
                Question::Built(_) => words::current().title,
            });
        }
        if self.details.enlarged {
            return toolbar().title("Screenshots");
        }
        let mut bar = toolbar();
        if !self.previous.is_empty() {
            bar = bar.navigation(icon_button("back", Icon::ArrowLeft).focusable().tooltip("Back").dispatch(Back));
        }
        if self.page != Page::Search && self.page != Page::Settings {
            bar = bar.navigation(icon_button("find", Icon::Search).focusable().tooltip("Search apps").dispatch(Find));
        }
        bar = match &self.page {
            Page::App(_) => bar.title("App details"),
            Page::Category(_) => bar.title("Category"),
            Page::Settings => bar.title("Store settings"),
            Page::Search => bar.hide_title().persistent_search(
                text_field("search")
                    .search()
                    .label("Search apps")
                    .placeholder("Search apps")
                    .text(self.query.clone())
                    .w(px(if narrow { 170. } else { 360. }))
                    .on_cancel(cx.listener(|this, _: &TextCancelled, _, cx| this.back(cx)))
                    .on_change(cx.listener(|this, event: &TextChanged, _, cx| {
                        this.query = event.text.to_string();
                        this.batches = 1;
                        this.search();
                        cx.notify();
                    })),
            ),
            _ => {
                let pages = ["Explore", "Installed", "Updates"];
                let choice = if narrow { select("pages", pages) } else { segmented("pages", pages) };
                bar.hide_title().centered_item(
                    choice
                        .focusable()
                        .label("Store pages")
                        .selected(match self.page {
                            Page::Installed => 1,
                            Page::Updates => 2,
                            _ => 0,
                        })
                        .on_change(cx.listener(|this, event: &SelectChanged, _, cx| {
                            this.show(
                                match event.index {
                                    1 => Page::Installed,
                                    2 => Page::Updates,
                                    _ => Page::Explore,
                                },
                                cx,
                            );
                        })),
                )
            }
        };
        if self.page != Page::Settings {
            bar = bar.flexible_space().item(
                icon_button("settings", Icon::Settings).focusable().tooltip("Store settings").dispatch(Preferences),
            );
        }
        bar
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let cap = match self.page {
            Page::Explore if !self.reviewing() && self.question().is_none() => 1280.,
            Page::App(_) if !self.reviewing() => 1320.,
            _ => 896.,
        };
        let layout = layout::Layout::new(viewport.width, viewport.height, cap);
        self.show_question(window, cx);
        if let Some(id) = self.focus.take() {
            window.focus(id);
        }
        let mut column = v_flex().size_full().bg(cx.theme().surface.base);
        if !(self.reviewing() || self.catalog.apps().is_empty() || self.page == Page::Explore && self.picks().empty()) {
            let shown = self
                .current()
                .and_then(|app| self.selected_offer(app))
                .filter(|offer| offer.installed.is_none() && !self.recorded.contains(&offer.id))
                .and_then(|offer| self.refused.get(&offer.id));
            let failed = self
                .failed
                .iter()
                .chain(&self.catalog.failed)
                .find(|(_, error)| !matches!((error, shown), (Error::OldFormalSpec, Some(Error::OldFormalSpec))));
            if let Some((name, error)) = failed {
                let notice = if matches!(error, Error::OldFormalSpec) {
                    Notice::new("FormalSpec", transaction::reason(error))
                } else if matches!(error, Error::Offline(_)) {
                    Notice::new("You’re offline", format!("Couldn’t reach {name}."))
                } else {
                    Notice::new("Source unavailable", format!("Couldn’t read {name}. {}", transaction::reason(error)))
                };
                let busy = self.loading || self.fetching || self.running.is_some() || self.settings.busy();
                let retry = button("failed", "Try again").tab_stop(!busy).disabled(busy).dispatch(RefreshSources);
                column = column.child(notice.strip(
                    "failed-title",
                    h_flex().key_context("StoreRetry").child(retry),
                    layout.narrow,
                    cx,
                ));
            }
        }
        self.confirm_removal(window, cx);
        let restore = self.restore.take();
        if restore.is_some() {
            window.scroll_into_view(cx, "scroll-position");
        }
        if let Some((id, question @ Question::Built(packages))) = self.question() {
            let words = words::current();
            let files = layout::page(built::scroll(words, cx), layout, built::files(packages, words, cx), restore, cx);
            column = column
                .role(nd::native::Role::Dialog, words.title)
                .focus_scope(nd::dispatch::FocusScope { trap: true, dismiss_on_escape: false })
                .on_action(cx.listener(|_, _: &nd::actions::FocusNext, w, cx| built::track_focus(w, cx)))
                .on_action(cx.listener(|_, _: &nd::actions::FocusPrevious, w, cx| built::track_focus(w, cx)))
                .child(files.when(self.files_focused, |d| {
                    d.child(div().absolute().inset_0().border_2().border_color(cx.theme().accent))
                }))
                .child(
                    self.review_buttons(id, transaction::complete(question), words.cancel, words.install, cx)
                        .w(px(layout.width))
                        .mx_auto()
                        .flex_none()
                        .pt(px(8.))
                        .pb(px(20.)),
                );
        } else if self.details.enlarged
            && !self.reviewing()
            && let Some(app) = self.current()
        {
            column = column.child(self.viewer(app, viewport.width, viewport.height, window.scale_factor(), cx));
        } else {
            column = column.child(layout::page(
                div().id(self.page_id()),
                layout,
                self.body(layout, window.scale_factor(), cx),
                restore,
                cx,
            ));
        }
        if !self.reviewing() {
            column = column.children(self.activity(layout.narrow, cx));
        }
        scaffold()
            .key_context("Store")
            .on_action(cx.listener(|this, _: &NoticeAction, _, cx| this.notice_action(cx)))
            .on_action(cx.listener(|this, _: &RefreshSources, _, cx| {
                this.load(true);
                cx.notify();
            }))
            .when(!self.details.enlarged, |window| {
                window
                    .on_action(cx.listener(|this, _: &Find, _, cx| this.show(Page::Search, cx)))
                    .on_action(cx.listener(|this, _: &Preferences, _, cx| this.show(Page::Settings, cx)))
            })
            .on_action(cx.listener(|this, _: &Back, _, cx| this.back(cx)))
            .toolbar(self.header(layout.narrow, cx))
            .content(column)
    }
}
