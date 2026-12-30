use dwerg_store::{App as Entry, Kind};
use nd::{
    components::{carousel, shelf},
    prelude::*,
};
use std::time::{Duration, SystemTime};

use crate::{
    Page, View,
    layout::*,
    picks::{CATEGORIES, Picks, categories},
    transaction,
};

pub(crate) const BATCH: usize = 24;

impl View {
    fn link(&self, control: Button, page: Page, cx: &Context<Self>) -> Button {
        let target = page.clone();
        control
            .focusable()
            .key_context("StoreLink")
            .on_action(cx.listener(move |this, _: &nd::actions::Confirm, _, cx| this.show(target.clone(), cx)))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.show(page.clone(), cx)))
    }

    fn open_app(&self, app: &Entry, featured: bool, cx: &Context<Self>) -> Button {
        let id = format!("app-{}", app.id);
        let open = if featured { button(id, "View app") } else { icon_button(id, Icon::ChevronRight) };
        self.link(open.tooltip(format!("View {}", app.name)), Page::App(app.id.clone()), cx)
    }

    fn slide(&self, app: &Entry, layout: Layout, height: f32, cx: &Context<Self>) -> Div {
        let padding = if layout.narrow { 16. } else { 28. };
        let available = layout.width - 2. * padding - 8.;
        let (width, height) = if layout.narrow { (available, 176.) } else { (available * 0.54, height - 2. * padding) };
        let info = v_flex()
            .gap(px(18.))
            .justify_center()
            .items_start()
            .child(app_label(app, true, false, cx).w_full())
            .child(self.open_app(app, true, cx));
        let preview = app.screenshots.first().and_then(|s| picture(s, &app.name, width, height)).map(|shot| {
            let id = app.id.clone();
            shot.id(format!("preview-{id}")).on_error(cx.listener(
                move |this, _: &nd::components::ImageFailed, _, cx| {
                    if let Some(picks) = this.picks.get_mut() {
                        picks.image_failed(&id);
                        cx.notify();
                    }
                },
            ))
        });
        let line = if layout.narrow {
            v_flex().child(info.w_full())
        } else {
            h_flex().items_center().child(info.flex_1().min_w_0())
        };
        let line =
            line.gap(px(20.)).children(preview.map(|shot| div().flex().w(px(width)).justify_center().child(shot)));
        let id = app.id.clone();
        surface_box(cx)
            .p(px(padding))
            .justify_center()
            .child(line)
            .on_tap(cx.listener(move |this, _: &TapEvent, _, cx| this.show(Page::App(id.clone()), cx)))
    }

    fn highlights(&self, picks: &Picks, layout: Layout, cx: &Context<Self>) -> Div {
        let height = if layout.narrow { 372. } else { (layout.width * 0.30).clamp(256., 364.) };
        let slides = picks
            .featured
            .iter()
            .map(|app| div().size_full().p(px(4.)).child(self.slide(app, layout, height - 8., cx).h_full()));
        section("Featured").child(
            carousel("featured", &picks.banner)
                .label("Featured apps")
                .height(height)
                .looping(true)
                .auto_advance(Duration::from_secs(8))
                .children(slides),
        )
    }

    fn tiles(&self, picks: &Picks, layout: Layout, cx: &Context<Self>) -> Div {
        let share = (layout.width + 10.) / picks.categories.len() as f32 - 10.;
        let width = if share < 140. { share - 12. } else { share }.clamp(90., 164.);
        let tiles = picks.categories.iter().map(|&(key, title)| {
            let icon = match key {
                "Game" => Icon::symbolic("applications-games-symbolic", Icon::Flag),
                "Graphics" => Icon::Image,
                "AudioVideo" => Icon::Music,
                "Network" => Icon::Globe,
                "Office" => Icon::FileText,
                "Development" => Icon::Code,
                "Education" => Icon::LibraryBig,
                "HealthFitness" => Icon::Heart,
                _ => Icon::Settings,
            };
            let tile = button(format!("category-{key}"), title).icon(icon).min_w(px(width)).h(px(52.)).flex_none();
            self.link(tile, Page::Category(key.to_owned()), cx)
        });
        section("Categories").child(shelf_edges(
            shelf("categories", &picks.tiles)
                .label("Categories")
                .bleed(layout.margin)
                .gap(px(10.))
                .py(px(4.))
                .children(tiles),
            layout.margin,
            cx,
        ))
    }

    fn collection(&self, row: &crate::picks::Row, layout: Layout, cx: &Context<Self>) -> Div {
        let count = ((layout.width + 12.) / 300.).floor().clamp(1., 4.).min(row.apps.len() as f32);
        let width = ((layout.width + 12.) / count - 12.).min(if count == 1. { 440. } else { 640. });
        let cards = row.apps.iter().map(|app| {
            let id = app.id.clone();
            let hover = cx.theme().surface.raised.blend(cx.theme().text.primary.opacity(0.055));
            surface_box(cx)
                .w(px(width))
                .min_h(px(112.))
                .p(px(16.))
                .justify_center()
                .hover(move |style| style.bg(hover))
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(app_label(app, false, false, cx).flex_1().min_w_0())
                        .child(self.open_app(app, false, cx)),
                )
                .on_tap(cx.listener(move |this, _: &TapEvent, _, cx| this.show(Page::App(id.clone()), cx)))
        });
        section(row.title).child(shelf_edges(
            shelf(format!("row-{}", row.title), &row.handle)
                .label(row.title)
                .bleed(layout.margin)
                .gap(px(12.))
                .py(px(4.))
                .children(cards),
            layout.margin,
            cx,
        ))
    }

    pub(crate) fn picks(&self) -> &Picks {
        self.picks.get_or_init(|| {
            let day = SystemTime::UNIX_EPOCH.elapsed().unwrap_or_default().as_secs() / 86400;
            Picks::new(self.catalog.apps(), &self.rankings, day)
        })
    }

    pub(crate) fn explore(&self, layout: Layout, cx: &Context<Self>) -> AnyElement {
        let picks = self.picks();
        let mut page = v_flex().gap(px(24.)).w_full();
        let center = |status: AnyElement| {
            v_flex()
                .w_full()
                .min_h(px((layout.height - 116.).max(0.)))
                .justify_center()
                .child(status)
                .into_any_element()
        };
        if picks.empty() {
            if self.loading && self.catalog.apps().is_empty() {
                return center(status_page("Loading apps…").icon(Icon::Clock).into_any_element());
            }
            if self.fetching || self.loading {
                return center(
                    status_page("Fetching app catalogues…")
                        .icon(Icon::Clock)
                        .description("You can browse installed apps while the sources update.")
                        .into_any_element(),
                );
            }
            if let Some((source, error)) = self.catalog.failed.first() {
                let reason = transaction::reason(error);
                return center(self.empty("Couldn’t fetch the app catalogue", &format!("{source}: {reason}"), cx));
            }
        }
        if self.catalog.missing_appstream {
            let hint = "Install archlinux-appstream-data to see apps from your repositories.";
            if picks.empty() {
                return center(
                    status_page("Repository catalogue missing")
                        .icon(Icon::Info)
                        .description(hint)
                        .child(self.refresh_button(cx))
                        .into_any_element(),
                );
            }
            page = page.child(note(hint, cx));
        }
        if picks.empty() && picks.categories.is_empty() {
            return center(self.empty("No apps to explore", "Check your sources or search for a package.", cx));
        }
        if self.fetching && picks.rows.len() < 2 {
            page = page.child(note("Fetching app catalogues…", cx));
        }
        if !picks.featured.is_empty() {
            page = page.child(self.highlights(picks, layout, cx));
        }
        if !picks.categories.is_empty() {
            page = page.child(self.tiles(picks, layout, cx));
        }
        for row in &picks.rows {
            page = page.child(self.collection(row, layout, cx));
        }
        page.into_any_element()
    }

    pub(crate) fn rows(&self, entries: &[&Entry], narrow: bool, cx: &Context<Self>) -> Div {
        let mut rows = v_flex().w_full().gap(px(12.));
        let count = self.batches * BATCH;
        for pair in entries[..entries.len().min(count)].chunks(if narrow { 1 } else { 2 }) {
            let mut line = h_flex().w_full().gap(px(12.));
            for app in pair {
                let id = app.id.clone();
                let mut info = v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .child(identity(app, false, cx))
                    .on_tap(cx.listener(move |this, _: &TapEvent, _, cx| this.show(Page::App(id.clone()), cx)));
                if let Some(offer) = app.installed() {
                    let version = offer.installed.as_ref().and_then(|i| i.version.as_deref()).unwrap_or("Installed");
                    info =
                        info.child(div().pl(px(58.)).child(note(format!("{}  ·  {version}", offer.source_name), cx)));
                }
                line = line.child(
                    surface_box(cx)
                        .flex_1()
                        .min_w_0()
                        .p(px(14.))
                        .justify_center()
                        .hover({
                            let hover = cx.theme().surface.raised.blend(cx.theme().text.primary.opacity(0.055));
                            move |style| style.bg(hover)
                        })
                        .child(h_flex().gap(px(8.)).items_center().child(info).child(self.open_app(app, false, cx))),
                );
            }
            if !narrow && pair.len() == 1 {
                line = line.child(div().flex_1().px(px(14.)));
            }
            rows = rows.child(line);
        }
        rows.when(entries.len() > count, |d| d.child(self.more(cx)))
    }

    pub(crate) fn more(&self, cx: &Context<Self>) -> Button {
        button("more", "Show more").focusable().on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.batches += 1;
            cx.notify();
        }))
    }

    pub(crate) fn filtered(&self, entries: &[&Entry], narrow: bool, cx: &Context<Self>) -> AnyElement {
        let (heading, matches) = match &self.page {
            Page::Category(category) => (
                CATEGORIES
                    .iter()
                    .find(|(key, _)| *key == category.as_str())
                    .map_or(category.as_str(), |(_, title)| title)
                    .to_owned(),
                entries
                    .iter()
                    .copied()
                    .filter(|a| a.kind == Kind::Desktop && categories(a).any(|key| key == category))
                    .collect::<Vec<_>>(),
            ),
            Page::Installed => {
                let filter = segmented("installed-filter", ["Apps", "Other packages"])
                    .focusable()
                    .label("Installed software")
                    .selected(usize::from(self.packages))
                    .on_change(cx.listener(|this, e: &SelectChanged, _, cx| {
                        this.packages = e.index == 1;
                        this.batches = 1;
                        cx.notify();
                    }));
                let matches = entries
                    .iter()
                    .copied()
                    .filter(|a| a.installed().is_some() && (a.kind != Kind::Desktop) == self.packages)
                    .collect::<Vec<_>>();
                let group = section("Installed").child(h_flex().child(filter));
                return if matches.is_empty() {
                    group
                        .child(
                            status_page(if self.packages { "No other packages" } else { "No apps installed" })
                                .icon(Icon::Search),
                        )
                        .into_any_element()
                } else {
                    group.child(self.rows(&matches, narrow, cx)).into_any_element()
                };
            }
            _ => ("Search results".into(), entries.to_vec()),
        };
        if !matches.is_empty() {
            return section(heading).child(self.rows(&matches, narrow, cx)).into_any_element();
        }
        let (message, action) = if self.page == Page::Search {
            (format!("No results for “{}”", self.query), "Clear search")
        } else {
            ("No apps here yet".into(), "Explore")
        };
        status_page(message)
            .icon(Icon::Search)
            .child(button("clear", action).focusable().on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.query.clear();
                this.show(Page::Explore, cx);
            })))
            .into_any_element()
    }
}
