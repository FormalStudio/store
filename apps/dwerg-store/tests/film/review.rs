//! States of the app page that no golden picture has. Pictures land in artifacts/review-shots.
use super::*;
use dwerg_store::{Image, Kind, Screenshot, Support};
use gpui::{KeyDownEvent, PlatformInput};
use nd::core::WindowId;

struct Stage {
    cx: HeadlessAppContext,
    host: GpuiHost,
    window: WindowHandle<View>,
}

fn stage(size: &str, listings: Vec<Entry>, id: &str) -> Stage {
    let (mut cx, host, window, news) = desktop(size == "narrow", size == "wide");
    let News::Loaded(_) = news.recv_blocking().unwrap() else { unreachable!() };
    let (send, events) = async_channel::unbounded();
    let id = AppId(id.into());
    cx.update(|cx| {
        // The build image has no Arabic fallback for the right-to-left sample.
        cx.text_system()
            .add_fonts(vec![std::borrow::Cow::Borrowed(include_bytes!("fonts/NotoSansArabic-Regular.ttf"))])
            .unwrap();
        host.update(cx, |app| {
            nd::theme::update_registry(app, |registry| {
                let mut os = OsTheme { scheme: Some(Scheme::Light), ..Default::default() };
                os.metrics.reduce_motion = Some(true);
                registry.set_os(os);
            });
            window.root().update(app, |view, cx| {
                view.send = send;
                view.loading = false;
                let listings = listings.into_iter().map(|app| Listing { app, aliases: vec![] }).collect();
                view.catalog = Arc::new(Catalog::new(vec![], listings, &[]));
                view.show(Page::App(id), cx);
                while view.checking {
                    let event = events.recv_blocking().unwrap();
                    if matches!(event, News::Availability(..)) {
                        view.hear(event, cx);
                    }
                }
                cx.notify();
            })
        })
    });
    let mut stage = Stage { cx, host, window };
    stage.settle();
    stage
}

impl Stage {
    fn handle(&self) -> gpui::AnyWindowHandle {
        self.host.window_handle(self.window.id()).unwrap()
    }

    fn settle(&mut self) {
        let handle = self.handle();
        for _ in 0..12 {
            self.cx.run_until_parked();
            self.cx.update_window(handle, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
            let host = &self.host;
            self.cx.update(|cx| {
                host.pump(cx);
                host.draw(cx);
            });
            thread::sleep(Duration::from_millis(30));
        }
    }

    fn with<R>(&mut self, act: impl FnOnce(&mut App, WindowId) -> R) -> R {
        let (host, id) = (&self.host, self.window.id());
        self.cx.update(|cx| host.update(cx, |app| act(app, id)))
    }

    fn has(&mut self, id: &str) -> bool {
        self.with(|app, window| app.node_with_id(window, id).is_some())
    }

    fn click(&mut self, id: &str) {
        self.with(|app, window| {
            let node = app.node_with_id(window, id).unwrap().0;
            app.perform(node, &nd::test::SemanticAction::Click).unwrap();
        });
        self.settle();
    }

    fn focus(&mut self, id: &str) {
        self.with(|app, window| {
            let node = app.node_with_id(window, id).unwrap().0;
            assert!(app.focus(window, node), "{id} takes no focus");
        });
        self.settle();
    }

    fn focused(&mut self) -> Option<String> {
        let names = ["screenshots", "viewer", "close-picture", "picture-0", "picture-1", "picture-2", "picture-3"];
        self.with(|app, window| {
            let focused = app.focused(window)?;
            let found = names.iter().find(|name| app.node_with_id(window, name).is_some_and(|n| n.0 == focused));
            Some(found.map_or_else(|| "another".to_owned(), |name| (*name).to_owned()))
        })
    }

    fn key(&mut self, key: &'static str) {
        let handle = self.handle();
        let event = PlatformInput::KeyDown(KeyDownEvent {
            keystroke: gpui::Keystroke::parse(key).unwrap(),
            is_held: false,
            prefer_character_input: false,
        });
        self.cx.update_window(handle, |_, window, cx| window.dispatch_event(event, cx)).unwrap();
        self.settle();
    }

    fn shoot(&mut self, name: &str) {
        let folder = Path::new("../../artifacts/review-shots");
        std::fs::create_dir_all(folder).unwrap();
        let handle = self.handle();
        self.cx.capture_screenshot(handle).unwrap().save(folder.join(format!("{name}.png"))).unwrap();
    }
}

fn other(game: &Entry, name: &str, developer: &str, support: Support) -> Entry {
    let mut app = game.clone();
    app.screenshots.clear();
    app.id = AppId(format!("org.example.{}", name.replace(' ', "")));
    app.name = name.into();
    app.summary = format!("{name} is a game for one or more players with a summary of usual length");
    app.developer = Some(developer.into());
    app.icon = None;
    app.offers[0].id.reference = format!("app/{}/{}/stable", app.id, std::env::consts::ARCH);
    app.offers[0].support = support;
    app
}

fn neighbours() -> Vec<Entry> {
    let pictures = Pictures::serve();
    let game = game(&pictures);
    vec![
        game.clone(),
        other(&game, "2048", "Someone", Support::Native),
        other(&game, "Alien Arena", "Someone else", Support::X86Only),
        other(&game, "Hyperborea", "Wildfire Games", Support::Native),
        other(&game, "Pyrogenesis Atlas Scenario Editor and Tools", "Wildfire Games", Support::Native),
        other(&game, "Mindustry", "Anuken", Support::Native),
        other(&game, "Warzone 2100", "Warzone 2100 Project", Support::Native),
    ]
}

const GAME: &str = "com.play0ad.zeroad";

#[test]
fn shots_of_related_apps_and_the_viewer() {
    for size in ["wide", "usual", "narrow"] {
        let mut stage = stage(size, neighbours(), GAME);
        stage.with(|app, window| app.scroll_into_view(window, "similar-org.example.2048"));
        stage.settle();
        stage.shoot(&format!("related-{size}"));
        stage.click("picture-0");
        stage.shoot(&format!("viewer-{size}"));
    }
}

#[test]
fn an_app_that_cannot_run_here_is_not_suggested() {
    let mut stage = stage("usual", neighbours(), GAME);
    assert!(stage.has("similar-org.example.2048"));
    assert!(!stage.has("similar-org.example.AlienArena"), "an x86 only app is suggested on another processor");
}

#[test]
fn the_same_genre_ranks_above_an_earlier_name() {
    let pictures = Pictures::serve();
    let game = game(&pictures);
    let mut apps = (0..10)
        .map(|i| {
            let mut listing = other(&game, &format!("Arcade {i}"), "Someone", Support::Native);
            listing.categories = vec!["Game".into(), "ArcadeGame".into()];
            listing
        })
        .collect::<Vec<_>>();
    apps.push(other(&game, "Warzone 2100", "Warzone 2100 Project", Support::Native));
    apps.push(game);
    let mut stage = stage("usual", apps, GAME);
    assert!(stage.has("similar-org.example.Warzone2100"));
    assert!(!stage.has("similar-org.example.Arcade9"));
}

#[test]
fn the_right_key_pages_on_from_a_focused_picture() {
    let mut stage = stage("usual", neighbours(), GAME);
    assert!(stage.has("shot-0") && !stage.has("shot-2"));
    stage.focus("picture-0");
    stage.key("right");
    let (second, focus) = (stage.has("picture-1"), stage.focused());
    stage.key("right");
    let third = stage.has("picture-2");
    assert!(second && third, "second {second}, third {third}, focus after the first press {focus:?}");
}

#[test]
fn the_viewer_pages_and_closes_with_the_keyboard() {
    let mut stage = stage("usual", neighbours(), GAME);
    stage.click("picture-0");
    assert_eq!(stage.focused().as_deref(), Some("viewer"));
    assert!(!stage.has("shot-2"));
    stage.key("right");
    stage.key("right");
    stage.key("escape");
    assert!(!stage.has("viewer") && stage.has("picture-2"));
    assert_eq!(stage.focused().as_deref(), Some("screenshots"));
}

#[test]
fn shots_of_pictures_that_do_not_come() {
    let pictures = Pictures::serve();
    let mut app = game(&pictures);
    for shot in &mut app.screenshots {
        for image in &mut shot.images {
            image.url = image.url.rsplit_once('/').unwrap().0.to_owned() + "/999";
        }
    }
    for size in ["usual", "narrow"] {
        let mut stage = stage(size, vec![app.clone()], GAME);
        thread::sleep(Duration::from_secs(3));
        stage.settle();
        assert!(!stage.has("screenshots") && !stage.has("picture-0"));
        stage.shoot(&format!("failed-{size}"));
    }
}

#[test]
fn shots_of_odd_content() {
    let pictures = Pictures::serve();
    let folder = tempfile::tempdir().unwrap();
    let tall = folder.path().join("tall.png");
    ::image::open("tests/pictures/caldera-light.webp")
        .unwrap()
        .resize_exact(400, 860, ::image::imageops::FilterType::Triangle)
        .save(&tall)
        .unwrap();
    let tall = Screenshot { caption: None, images: vec![Image { url: pictures.show(&tall), width: 400, height: 860 }] };
    let usual = game(&pictures);
    let landscape = usual.screenshots[0].clone();
    let mut single = usual.clone();
    single.screenshots.truncate(1);
    let mut portrait = usual.clone();
    portrait.screenshots = vec![tall.clone(), landscape.clone(), tall.clone()];
    let mut one_tall = usual.clone();
    one_tall.screenshots = vec![tall];
    let mut bare = usual.clone();
    bare.screenshots.clear();
    bare.description.clear();
    bare.releases.clear();
    bare.links.clear();
    bare.license = None;
    bare.age = None;
    bare.developer = None;
    bare.kind = Kind::Desktop;
    let mut long = usual.clone();
    long.name = "An Extraordinarily Long Application Name That Nobody Shortened For The Store".into();
    long.developer = Some("The Association of Everyone Who Ever Contributed to This Program e.V.".into());
    long.summary = "A summary that goes on for longer than the guidelines of AppStream allow and says little".into();
    long.license = Some("GPL-2.0-or-later AND LGPL-2.1-or-later AND CC-BY-SA-3.0 AND MIT AND BSD-3-Clause AND LicenseRef-something-very-long-without-a-space=https://example.org/licence".into());
    long.offers[0].version = Some("1:2026.12.30.r1234.gabcdef0123456789-1".into());
    let mut right = usual.clone();
    right.name = "محرر النصوص".into();
    right.developer = Some("مشروع جنوم".into());
    right.summary = "حرر الملفات النصية".into();
    right.description = vec![Block::Paragraph(
        "هذا تطبيق لتحرير النصوص مع دعم اللغات التي تكتب من اليمين إلى اليسار. يمكنك فتح عدة ملفات في وقت واحد.".into(),
    )];
    right.screenshots[0].caption = Some("النافذة الرئيسية".into());
    for (name, app) in [
        ("single", single),
        ("portrait", portrait),
        ("one-tall", one_tall),
        ("bare", bare),
        ("long", long),
        ("right", right),
    ] {
        for size in ["usual", "narrow"] {
            let mut stage = stage(size, vec![app.clone()], GAME);
            stage.shoot(&format!("{name}-{size}"));
        }
    }
}
