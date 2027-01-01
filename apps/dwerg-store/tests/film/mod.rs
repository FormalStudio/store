//! Run with STORE_SHOTS set to the destination for a light and dark print of every page.
#![allow(clippy::unwrap_used, reason = "a missing view, renderer or picture fails the test")]

#[path = "../support/pictures.rs"]
mod pictures;
mod presses;
mod review;
#[path = "../support/mod.rs"]
mod support;

use super::*;
use dwerg_store::{Block, BuildScript, Icon as Artwork, Listing, OnMachine, Phase, Progress, Question};
use gpui::HeadlessAppContext;
use gpui_platform::{current_headless_renderer, current_platform};
use nd_backend_gpui::{GpuiBackend, GpuiChrome, GpuiHost};
use nd_theme::{OsTheme, Scheme};
use pictures::Pictures;
use std::path::Path;

fn catalogue_icon(pictures: &Pictures, id: &str) -> Artwork {
    let path = Path::new("tests/pictures/catalogue").join(format!("{id}.png"));
    let url = pictures.show(&path);
    for side in [44., 64., 88.] {
        Pictures::decode(&url, side, side, 2.);
    }
    Artwork::Web(url)
}

fn installed_packages(app: &Entry) -> impl Iterator<Item = OnMachine> {
    app.offers.iter().filter_map(|offer| {
        let installed = offer.installed.as_ref()?;
        Some(OnMachine {
            id: offer.id.clone(),
            installed: dwerg_store::Installed { update: installed.update || app.name == "Boxes", ..installed.clone() },
            newer: (app.name == "Boxes").then(|| "50.0".to_owned()),
            name: app.name.clone(),
            summary: app.summary.clone(),
            kind: app.kind,
        })
    })
}

fn catalogue(pictures: &Pictures, include: impl Fn(&str, &[String]) -> bool) -> Vec<Listing> {
    let mut entries = vec![];
    for line in include_str!("../pictures/catalogue/apps.tsv").lines() {
        let fields = line.split('\t').collect::<Vec<_>>();
        let [id, name, summary, developer, categories, license] = fields[..] else { panic!("{line}") };
        let categories: Vec<String> = categories.split(',').map(String::from).collect();
        if !include(id, &categories) {
            continue;
        }
        let offer = Offer {
            id: OfferId {
                source: dwerg_store::SourceId::Flatpak("flathub".into()),
                reference: format!("app/{id}/{}/stable", std::env::consts::ARCH),
            },
            source_name: "Flathub".into(),
            support: Support::Native,
            installation: None,
            repository: None,
            version: None,
            download_size: None,
            installed_size: None,
            installed: None,
            aur: None,
            verified: false,
        };
        let other = Entry {
            id: AppId(id.into()),
            name: name.into(),
            summary: summary.into(),
            developer: Some(developer.into()),
            kind: dwerg_store::Kind::Desktop,
            icon: Some(catalogue_icon(pictures, id)),
            categories,
            license: Some(license.into()),
            offers: vec![offer],
            ..Default::default()
        };
        entries.push(Listing { app: other, aliases: vec![] });
    }
    entries
}

fn with_related(pictures: &Pictures, app: Entry) -> Arc<Catalog> {
    let mut entries =
        catalogue(pictures, |id, categories| app.id.0 != id && categories.iter().any(|c| app.categories.contains(c)));
    let machine = installed_packages(&app).collect::<Vec<_>>();
    entries.push(Listing { app, aliases: vec![] });
    Arc::new(Catalog::new(vec![], entries, &machine))
}

const LANDSCAPES: [&str; 3] = ["caldera-light", "strait-dark", "dunes-light"];
const LANDSCAPE_SIZE: (u32, u32) = (1280, 800);

// The fake's pictures live on example.org. Exercise the real decoder without a network.
fn local_pictures(catalog: &Catalog, pictures: &Pictures, previews: &Path) -> Arc<Catalog> {
    let mut machine = support::packages(5);
    for package in &mut machine {
        package.installed.update = false;
    }

    let mut entries = Vec::new();
    for entry in catalog.apps() {
        let mut app = (**entry).clone();
        machine.extend(installed_packages(&app));
        if app.kind == dwerg_store::Kind::Desktop {
            app.icon = Some(catalogue_icon(pictures, &app.id.0));
        }
        app.description = match app.name.as_str() {
            "Firefox" => {
                vec![Block::Paragraph("Group related tabs, save bookmarks and sync them across your devices.".into())]
            }
            "Spotify" => vec![Block::Paragraph(
                "Browse albums and podcasts, build playlists and share them with friends.".into(),
            )],
            _ => app.description,
        };
        app.screenshots.clear();
        entries.push(Listing { app, aliases: vec![] });
    }
    let mut app = (**catalog.get(&AppId("org.inkscape.Inkscape".into())).unwrap()).clone();
    app.name = "Backgrounds".into();
    app.offers[0].id.reference = "dwerg-backgrounds".into();
    app.summary = "Choose a landscape for your desktop".into();
    app.id = AppId("org.example.Backgrounds".into());
    app.developer = Some("Dwerg".into());
    app.icon = Some(catalogue_icon(pictures, "org.gnome.Loupe"));
    app.description = vec![Block::Paragraph("Choose a picture for each display. Follow the daylight with matching light and dark versions of the same landscape.".into())];
    app.categories = vec!["Graphics".into(), "Utility".into()];
    for (shot, scene) in app.screenshots.iter_mut().zip(LANDSCAPES) {
        shot.caption = Some(scene.into());
        for picture in &mut shot.images {
            picture.url = pictures.show(&previews.join(format!("{scene}.png")));
            (picture.width, picture.height) = LANDSCAPE_SIZE;
        }
    }
    entries.push(Listing { app, aliases: vec![] });
    Arc::new(Catalog::new(catalog.sources.clone(), entries, &machine))
}

fn front_page(catalog: &Catalog, game: &Entry, pictures: &Pictures) -> Vec<Arc<Entry>> {
    let mut entries = catalog.apps().to_vec();
    entries.push(Arc::new(game.clone()));
    let more = catalogue(pictures, |id, _| {
        matches!(
            id,
            "org.chromium.Chromium"
                | "org.gnome.Epiphany"
                | "org.mozilla.Thunderbird"
                | "org.wesnoth.Wesnoth"
                | "io.bassi.Amberol"
                | "com.github.neithern.g4music"
        )
    });
    entries.extend(more.into_iter().map(|listing| Arc::new(listing.app)));
    entries
}

fn next_review(view: &mut View, events: &Receiver<News>, cx: &mut Context<View>) {
    let start = std::time::Instant::now();
    while !view.reviewing() {
        assert!(view.running.is_some() && start.elapsed() < Duration::from_secs(8), "missing review");
        if let Ok(event) = events.try_recv() {
            view.hear(event, cx);
        } else {
            thread::sleep(Duration::from_millis(4));
        }
    }
}

fn dimensions(narrow: bool, wide: bool) -> (f32, f32) {
    if wide {
        (1690., 1390.)
    } else if narrow {
        (360., 760.)
    } else {
        (1040., 760.)
    }
}

fn desktop(narrow: bool, wide: bool) -> (HeadlessAppContext, GpuiHost, WindowHandle<View>, Receiver<News>) {
    nd_icons::theme_name();
    let mut cx = HeadlessAppContext::with_platform(
        current_platform(true).text_system(),
        Arc::new(()),
        current_headless_renderer,
    );
    let mut opened = None;
    let host = cx.update(|cx| {
        cx.set_reduce_motion(true);
        GpuiHost::builder().quit_when_empty(false).start(cx, |app| {
            let chrome = GpuiChrome::new(app.backend_as::<GpuiBackend>().unwrap().clone());
            app.set_global(nd::chrome::Chrome(chrome));
            let store = dwerg_store::fake::store(Default::default());
            let (width, height) = dimensions(narrow, wide);
            opened = Some(open_at(app, store, width, height));
        })
    });
    let (window, news) = opened.unwrap();
    let handle = host.window_handle(window.id()).unwrap();
    if wide {
        // The test display clamps the initial window to 1080 points high.
        cx.update_window(handle, |_, window, cx| {
            window.resize(gpui::size(gpui::px(1690.), gpui::px(1390.)));
            window.bounds_changed(cx);
        })
        .unwrap();
    }
    cx.update_window(handle, |_, window, _| window.activate_window()).unwrap();
    cx.run_until_parked();
    (cx, host, window, news)
}

fn game(pictures: &Pictures) -> Entry {
    use dwerg_store::{Image, Kind, Link, Release, Screenshot, SourceId};
    let files = Path::new("tests/pictures/0ad").canonicalize().unwrap();
    let captions = [
        "Maurya village with buildings and farms",
        "Carthaginian biremes in a tranquil cove",
        "Republican Roman village in a desert setting",
        "Cycladic archipelago with six small islands",
    ];
    let screenshots = captions
        .iter()
        .enumerate()
        .map(|(i, caption)| Screenshot {
            caption: Some((*caption).into()),
            images: vec![Image { url: pictures.show(&files.join(format!("{}.png", i + 1))), width: 1248, height: 702 }],
        })
        .collect();
    let id = AppId("com.play0ad.zeroad".into());
    let offer = Offer {
        id: OfferId {
            source: SourceId::Flatpak("flathub".into()),
            reference: format!("app/{id}/{}/stable", std::env::consts::ARCH),
        },
        source_name: "Flathub".into(),
        installation: None,
        repository: None,
        version: Some("0.28.0".into()),
        download_size: Some(1_899_525_512),
        installed_size: Some(3_690_634_240),
        installed: None,
        aur: None,
        verified: true,
        support: Support::Native,
    };
    Entry {
        id, kind: Kind::Desktop, name: "0 A.D.".into(), summary: "Real-time strategy game".into(),
        developer: Some("Wildfire Games".into()), icon: Some(Artwork::Web(pictures.show(&files.join("icon.png")))),
        description: vec![Block::Paragraph("Lead one of fifteen ancient civilizations through war and trade. Build a settlement, gather resources and train an army to defend it.".into()),
            Block::Paragraph("Each civilization has its own architecture, military units and technologies, from the Roman Republic to the Maurya Empire.".into())],
        screenshots, categories: vec!["Game".into(), "StrategyGame".into()], license: Some("GPL-2.0+ and CC-BY-SA".into()),
        links: [("homepage", "https://play0ad.com/"), ("vcs-browser", "https://gitea.wildfiregames.com/0ad/0ad"),
            ("bugtracker", "https://gitea.wildfiregames.com/0ad/0ad/issues/"), ("donation", "https://play0ad.com/community/donate/")]
            .into_iter().map(|(kind, url)| Link { kind: kind.into(), url: url.into() }).collect(),
        releases: vec![
            Release { version: "0.28.0".into(), date: Some(1_771_200_000), notes: vec![Block::Paragraph("Boiorix adds the German tribes as a playable faction, changes civilian units and includes fonts for Chinese, Japanese and Korean.".into())] },
            Release { version: "0.27.1".into(), date: Some(1_752_364_800), notes: vec![Block::Paragraph("Fixes rendering, performance and multiplayer issues.".into())] },
        ],
        age: Some(14), offers: vec![offer], ..Default::default()
    }
}

fn render(out: &Path, narrow: bool, wide: bool, pictures: &Pictures, previews: &Path) {
    let (mut cx, host, window, news) = desktop(narrow, wide);
    let News::Loaded(initial) = news.recv_blocking().unwrap() else { unreachable!() };
    let catalog = local_pictures(&initial, pictures, previews);
    let game = game(pictures);
    let front = front_page(&catalog, &game, pictures);
    let (width, height) = dimensions(narrow, wide);
    let layout = layout::Layout::new(width, height, 1280.);
    let (_, width, height) = layout.preview();
    for app in &front {
        if let Some(shot) = app.screenshots.first()
            && let Some(first) = shot.images.first()
            && let Some(source) = shot.at_least((layout::picture_size(first, width, height).0 * 2.).ceil() as u32)
        {
            let (w, h) = layout::picture_size(source, width, height);
            Pictures::decode(&source.url, w, h, 2.);
        }
        if let Some(Artwork::Web(url)) = &app.icon {
            Pictures::decode(url, 72., 72., 2.);
        }
    }
    let direct = dwerg_store::fake::store(Default::default());
    let (spec, engine) = support::recorded(catalog.clone());
    *engine.entry.lock().unwrap() = Some(dwerg_store::SpecEntry {
        file: "hosts/laptop/apps.star".into(),
        list: dwerg_store::StoreList::User,
        key: "laptop/ana".into(),
    });
    async_io::block_on(spec.load());
    spec.prefer(dwerg_store::Preferences {
        spec_file: Some("hosts/laptop/apps.star".into()),
        spec_list: dwerg_store::StoreList::User,
        ..Default::default()
    });
    let id = AppId("org.example.Backgrounds".into());
    let app = catalog.get(&id).unwrap();
    if !wide {
        let (_, _, side) = details::slide_width(if narrow { 328. } else { 976. }, app.screenshots.len(), false);
        for shot in &app.screenshots {
            let source = &shot.images[0];
            let (w, h) = layout::picture_size(source, side, 560.);
            Pictures::decode(&source.url, w, h, 2.);
        }
    }
    let selection = std::env::var("STORE_SHOTS_ONLY").ok();
    let selected = |name: &str| selection.as_deref().is_none_or(|names| names.split(',').any(|n| n == name));
    let mut print = |name: &str, setup: &dyn Fn(&mut View, &mut Context<View>)| {
        if !selected(name) {
            return;
        }
        let (send, events) = async_channel::unbounded();
        cx.update(|cx| {
            host.update(cx, |nd| {
                // The Tab of an earlier picture would outline what this one focuses.
                nd.pointer_down(window.id());
                window.root().update(nd, |view, cx| {
                    if view.reviewing() {
                        view.decline();
                    }
                    view.running = None;
                    view.store = direct.clone();
                    view.catalog = catalog.clone();
                    view.picks.take();
                    if matches!(name, "explore" | "explore-next" | "back" | "partial-offline" | "focused-retry") {
                        let rankings = Rankings {
                            flathub: vec!["flathub".into()],
                            popular: vec![
                                "org.mozilla.firefox".into(),
                                "com.spotify.Client".into(),
                                "org.chromium.Chromium".into(),
                            ],
                            packages: vec!["firefox".into(), "inkscape".into()],
                            trending: vec!["org.gnome.Epiphany".into(), "org.mozilla.Thunderbird".into()],
                        };
                        view.picks = std::cell::OnceCell::from(picks::Picks::new(&front, &rankings, 20817));
                    }
                    view.loading = false;
                    view.fetching = false;
                    view.dismiss();
                    view.settings = Settings::new(&view.store);
                    view.show(Page::Explore, cx);
                    view.send = send;
                    setup(view, cx);
                    if matches!(name, "missing-recipe" | "built" | "non-text" | "built-inactive" | "review-inactive") {
                        next_review(view, &events, cx);
                    }
                    while view.checking {
                        let event = events.recv_blocking().unwrap();
                        if matches!(event, News::Availability(..)) {
                            view.hear(event, cx);
                        }
                    }
                    if name == "refused" {
                        assert!(view.refused.contains_key(view.source.as_ref().unwrap()));
                    }
                    cx.notify();
                })
            })
        });
        for (scheme, suffix) in [(Scheme::Light, "light"), (Scheme::Dark, "dark")] {
            cx.update(|cx| {
                host.update(cx, |app| {
                    nd::theme::update_registry(app, |registry| {
                        let mut os = OsTheme { scheme: Some(scheme), ..Default::default() };
                        os.metrics.reduce_motion = Some(true);
                        registry.set_os(os);
                    });
                })
            });
            let handle = host.window_handle(window.id()).unwrap();
            let settle = |cx: &mut HeadlessAppContext| {
                for _ in 0..6 {
                    cx.run_until_parked();
                    cx.update_window(handle, |_, window, cx| window.simulate_next_frame(cx)).unwrap();
                    cx.update(|cx| {
                        host.pump(cx);
                        host.draw(cx);
                    });
                    thread::sleep(Duration::from_millis(20));
                }
            };
            settle(&mut cx);
            if matches!(
                name,
                "remove" | "undo" | "transaction-error" | "review" | "partial" | "stale" | "offline-install"
            ) && suffix == "light"
            {
                let picture_y = |cx: &mut HeadlessAppContext| {
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            let picture = app.node_with_id(window.id(), "screenshots").unwrap().0;
                            assert_ne!(app.focused(window.id()), Some(picture));
                            app.bounds_of(window.id(), "picture-0").unwrap().origin.y
                        })
                    })
                };
                let start = |cx: &mut HeadlessAppContext| {
                    let (send, events) = async_channel::unbounded();
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            window.root().update(app, |view, _| view.send = send);
                            let control = match name {
                                "remove" => "remove",
                                "partial" => "update-all",
                                _ => "install",
                            };
                            let node = app.node_with_id(window.id(), control).unwrap().0;
                            app.perform(node, &nd::test::SemanticAction::Click).unwrap();
                        })
                    });
                    settle(cx);
                    events
                };
                let before = (name == "undo").then(|| picture_y(&mut cx));
                if let Some(y) = before {
                    *engine.install_error.lock().unwrap() = Some(dwerg_store::Error::Cancelled);
                    let events = start(&mut cx);
                    let hear = |cx: &mut HeadlessAppContext, until: fn(&View) -> bool| {
                        cx.update(|cx| {
                            host.update(cx, |app| {
                                window.root().update(app, |v, cx| {
                                    while !until(v) {
                                        v.hear(events.recv_blocking().unwrap(), cx);
                                    }
                                })
                            })
                        });
                        settle(cx);
                    };
                    hear(&mut cx, |v| v.running.is_none());
                    assert_eq!(picture_y(&mut cx), y, "cancelling the install moved the picture");
                    hear(&mut cx, |v| !v.checking);
                    *engine.install_error.lock().unwrap() = None;
                }
                let events = start(&mut cx);
                if let Some(y) = before {
                    assert_eq!(picture_y(&mut cx), y, "starting the install moved the picture");
                }
                cx.update(|cx| {
                    host.update(cx, |app| {
                        if name != "remove" {
                            window.root().update(app, |v, cx| {
                                assert!(v.running.is_some(), "{name} did not start");
                                while v.checking || (v.running.is_some() && !v.reviewing()) {
                                    v.hear(events.recv_blocking().unwrap(), cx);
                                }
                                assert_eq!(v.reviewing(), name == "review");
                                assert_eq!(v.undo.is_some(), name == "undo");
                                assert_eq!(
                                    v.failure.is_some(),
                                    matches!(name, "transaction-error" | "partial" | "stale" | "offline-install")
                                );
                                if name == "partial" {
                                    assert!(v.notice.as_ref().unwrap().details.contains("Updated Boxes."));
                                }
                            });
                        }
                    })
                });
                settle(&mut cx);
                if let Some(y) = before {
                    assert_eq!(picture_y(&mut cx), y, "finishing the install moved the picture");
                    cx.update(|cx| {
                        host.update(cx, |app| window.root().update(app, |v, cx| v.show(Page::Installed, cx)))
                    });
                    settle(&mut cx);
                }
            }
            if matches!(name, "review" | "non-text" | "built") && suffix == "light" {
                cx.advance_clock(Duration::from_millis(500));
                settle(&mut cx);
            }
            if name == "focused-retry" {
                cx.update(|cx| {
                    host.update(cx, |app| {
                        let node = app.node_with_id(window.id(), "failed").unwrap().0;
                        let order = app.focus_order(window.id());
                        let at = order.iter().position(|id| *id == node).unwrap();
                        assert!(app.focus(window.id(), order[(at + order.len() - 1) % order.len()]));
                    })
                });
                settle(&mut cx);
                cx.update(|cx| {
                    host.update(cx, |app| {
                        let node = app.node_with_id(window.id(), "failed").unwrap().0;
                        app.dispatch_keystroke(window.id(), &gpui::Keystroke::parse("tab").unwrap());
                        assert!(app.focus_visible(window.id()));
                        assert_eq!(app.focused(window.id()), Some(node));
                        window.root().update(app, |_, cx| cx.notify());
                    })
                });
                cx.advance_clock(Duration::from_millis(250));
                cx.update_window(handle, |_, window, _| window.refresh()).unwrap();
                settle(&mut cx);
            }
            if name == "explore-next" && suffix == "light" {
                cx.update(|cx| {
                    host.update(cx, |app| {
                        let dot = app.node_with_id(window.id(), "featured-page-1").unwrap().0;
                        app.perform(dot, &nd::test::SemanticAction::Click).unwrap();
                    });
                });
                settle(&mut cx);
                cx.update(|cx| {
                    host.update(cx, |app| {
                        assert_eq!(window.root().read(app).picks().banner.current_page(), 1);
                    });
                });
            }
            if name == "back" && suffix == "light" {
                let last = catalog.apps().iter().find(|app| app.name == "SuperTuxKart").unwrap();
                let card = format!("app-{}", last.id);
                cx.update(|cx| host.update(cx, |app| app.scroll_into_view(window.id(), &card)));
                settle(&mut cx);
                let mut before = 0.;
                cx.update(|cx| {
                    host.update(cx, |app| {
                        before = app.bounds_of(window.id(), "page-origin").unwrap().origin.y;
                        let port = app.bounds_of(window.id(), "page-Explore").unwrap().origin.y;
                        assert!(before < port - 1., "expected a scroll, origin at {before}, viewport at {port}");
                        let node = app.node_with_id(window.id(), &card).unwrap().0;
                        app.perform(node, &nd::test::SemanticAction::Click).unwrap();
                    })
                });
                settle(&mut cx);
                cx.update(|cx| {
                    host.update(cx, |app| {
                        assert_eq!(window.root().read(app).page, Page::App(last.id.clone()));
                        assert!(app.dispatch_action(window.id(), &Back));
                    })
                });
                settle(&mut cx);
                cx.update(|cx| {
                    host.update(cx, |app| {
                        let after = app.bounds_of(window.id(), "page-origin").unwrap().origin.y;
                        assert!((before - after).abs() < 2., "scroll changed from {before} to {after}");
                    })
                });
            }
            let capture = cx.capture_screenshot(handle).unwrap();
            if wide {
                assert_eq!(capture.dimensions(), (3380, 2780));
            }
            let size = if wide {
                "-wide"
            } else if narrow {
                "-narrow"
            } else {
                ""
            };
            capture.save(out.join(format!("{name}{size}-{suffix}.png"))).unwrap();
            if name == "game" {
                use nd::components::ShelfScroll;
                let frame = cx.update(|cx| host.update(cx, |app| app.bounds_of(window.id(), "picture-0").unwrap()));
                let y = (2. * frame.origin.y + frame.size.height) as u32;
                let margin = if wide {
                    185
                } else if narrow {
                    16
                } else {
                    32
                };
                let center = frame.origin.x + frame.size.width / 2.;
                assert!((center - capture.width() as f32 / 4.).abs() <= 1., "picture centre {center}");
                let edges = |shot: &::image::RgbaImage| {
                    let picture = |x| (y - 48..y + 48).any(|row| shot.get_pixel(x, row) != capture.get_pixel(2, y));
                    let right = shot.width() - 1;
                    [picture(2), picture(2 * margin + 4), picture(right - 2 * margin - 4), picture(right - 2)]
                };
                assert_eq!(edges(&capture), [false, false, true, true], "first picture{size}");
                for (position, request) in [
                    ("middle", ShelfScroll::Offset(frame.size.width * 0.4)),
                    ("end", ShelfScroll::Item(usize::MAX)),
                    ("start", ShelfScroll::Item(0)),
                ] {
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            window.root().update(app, |view, cx| {
                                view.details.pictures.scroll(request);
                                cx.notify();
                            })
                        })
                    });
                    settle(&mut cx);
                    if position != "start" {
                        let shot = cx.capture_screenshot(handle).unwrap();
                        let expected = if position == "middle" { [true; 4] } else { [true, true, false, false] };
                        assert_eq!(edges(&shot), expected, "{position} picture{size}");
                        shot.save(out.join(format!("game-{position}{size}-{suffix}.png"))).unwrap();
                    }
                }
            }
            if name == "game" && suffix == "dark" {
                let controls = if wide {
                    use gpui::PlatformInput::{MouseDown, MouseMove, MouseUp};
                    use gpui::{MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent};
                    let start = cx.update_window(handle, |_, window, _| window.mouse_position()).unwrap();
                    let next = cx.update(|cx| host.update(cx, |app| app.bounds_of(window.id(), "shot-1").unwrap()));
                    let position = gpui::point(px(1600.), px(next.origin.y + next.size.height / 4.));
                    let button = MouseButton::Left;
                    let modifiers = gpui::Modifiers::default();
                    let click_count = 1;
                    let down = MouseDownEvent { button, position, modifiers, click_count, first_mouse: false };
                    let up = MouseUpEvent { button, position, modifiers, click_count };
                    let back = MouseMoveEvent { position: start, pressed_button: None, modifiers };
                    for event in [MouseDown(down), MouseUp(up), MouseMove(back)] {
                        cx.update_window(handle, |_, window, cx| window.dispatch_event(event, cx)).unwrap();
                        settle(&mut cx);
                    }
                    &["close-picture"][..]
                } else {
                    &["picture-0", "viewer-page-1", "close-picture"][..]
                };
                for control in controls {
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            let node = app.node_with_id(window.id(), control).unwrap().0;
                            app.perform(node, &nd::test::SemanticAction::Click).unwrap();
                        })
                    });
                    settle(&mut cx);
                    cx.update(|cx| host.update(cx, |app| assert!(!app.focus_visible(window.id()))));
                }
                cx.update(|cx| {
                    host.update(cx, |app| {
                        assert!(app.node_with_id(window.id(), "picture-1").is_some());
                    })
                });
            }
            if name == "built" && suffix == "dark" {
                let previous = cx.update(|cx| {
                    host.update(cx, |app| {
                        window.root().update(app, |view, cx| {
                            let previous = view.question().unwrap().0;
                            view.answer_to(previous, true);
                            next_review(view, &events, cx);
                            previous
                        })
                    })
                });
                settle(&mut cx);
                cx.advance_clock(Duration::from_millis(500));
                settle(&mut cx);
                // Even once the new button works, an old reply is still stale.
                cx.update(|cx| {
                    host.update(cx, |app| {
                        window.root().update(app, |view, _| {
                            let current = view.question().unwrap().0;
                            assert_ne!(previous, current);
                            view.answer_to(previous, true);
                            assert_eq!(view.question().unwrap().0, current);
                        });
                    })
                });
                let id = window.id();
                let bounds = |cx: &mut HeadlessAppContext| {
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            let port = app.bounds_of(id, "built-files").unwrap();
                            let page = app.bounds_of(id, "page-origin").unwrap();
                            let install = app.bounds_of(id, "approve").unwrap();
                            assert!(install.origin.y >= port.origin.y + port.size.height - 1.);
                            assert!(install.origin.y + install.size.height <= 760.);
                            (port.origin.y - page.origin.y, page.size.height - port.size.height)
                        })
                    })
                };
                let key = |cx: &mut HeadlessAppContext, key| {
                    cx.update(|cx| {
                        host.update(cx, |app| {
                            app.dispatch_keystroke(id, &gpui::Keystroke::parse(key).unwrap());
                        })
                    });
                    settle(cx);
                };
                let (top, extent) = bounds(&mut cx);
                assert!(top.abs() < 2. && extent > 760.);
                key(&mut cx, "shift-tab");
                key(&mut cx, "pagedown");
                let offset = bounds(&mut cx).0;
                assert!(offset > 100. && offset < extent);
                key(&mut cx, "end");
                assert!((bounds(&mut cx).0 - extent).abs() < 2.);
                key(&mut cx, "home");
                assert!(bounds(&mut cx).0.abs() < 2.);
                key(&mut cx, "shift-tab");
                cx.update(|cx| {
                    host.update(cx, |app| {
                        assert_eq!(app.focused(id), Some(app.node_with_id(id, "approve").unwrap().0));
                    })
                });
            }
        }
    };
    print("game", &|v, cx| {
        let game = game.clone();
        let width = if wide {
            1320.
        } else if narrow {
            328.
        } else {
            976.
        };
        let (_, _, side) = details::slide_width(width, game.screenshots.len(), false);
        for shot in &game.screenshots {
            let source = &shot.images[0];
            let (w, h) = layout::picture_size(source, side, 560.);
            Pictures::decode(&source.url, w, h, 2.);
        }
        if let Some(Artwork::Web(url)) = &game.icon {
            let size = if narrow { 64. } else { 88. };
            Pictures::decode(url, size, size, 2.);
        }
        let id = game.id.clone();
        let offer = game.offers[0].id.clone();
        v.catalog = with_related(pictures, game);
        v.show(Page::App(id), cx);
        use dwerg_store::Permission::*;
        v.details.access.insert(offer, Some(vec![Network, Audio, X11, Graphics]));
    });
    let details = |view: &mut View, cx: &mut Context<View>| view.show(Page::App(id.clone()), cx);
    print("explore", &|_, _| {});
    for name in ["first-start", "catalogue-offline", "missing-metadata"] {
        print(name, &|view, _| {
            let machine = catalog.installed().flat_map(|app| installed_packages(app)).collect::<Vec<_>>();
            let mut local = Catalog::new(catalog.sources.clone(), vec![], &machine);
            local.missing_appstream = true;
            view.fetching = name == "first-start";
            if name == "catalogue-offline" {
                local.failed.push(("Flathub".into(), Error::Offline("No network".into())));
            }
            view.catalog = Arc::new(local);
        });
    }
    if wide {
        return;
    }
    print("explore-next", &|_, _| {});
    print("back", &|_, _| {});
    print("app", &details);
    for (name, support, index) in [
        ("processor-arm", Support::Arm, 0),
        ("processor-apple", Support::AppleSilicon, 0),
        (
            "processor-fex",
            Support::Fex(Box::new(dwerg_store::FexPlan {
                graphics: Some(dwerg_store::Download {
                    name: "aurora-flatpak-gl-x86_64".into(),
                    size: Some(37_416_199),
                }),
                runtime: Some(dwerg_store::Download {
                    name: "org.freedesktop.Platform/x86_64/25.08".into(),
                    size: Some(260_300_000),
                }),
                branch: Some("25.08".into()),
                extensions: [
                    ("org.freedesktop.Platform.GL.default/x86_64/25.08", 147_800_000),
                    ("org.freedesktop.Platform.GL.default/x86_64/25.08-extra", 147_900_000),
                    ("org.freedesktop.Platform.codecs-extra/x86_64/25.08-extra", 14_800_000),
                ]
                .into_iter()
                .map(|(name, size)| dwerg_store::Download { name: name.into(), size: Some(size) })
                .collect(),
                locales: vec![dwerg_store::Download {
                    name: "org.freedesktop.Platform.Locale/x86_64/25.08".into(),
                    size: Some(380_100_000),
                }],
                dependencies: vec![],
            })),
            1,
        ),
        ("processor-no-fex", Support::MissingFex, 1),
        ("processor-no-graphics", Support::MissingGraphics, 1),
        ("processor-no-runtime", Support::MissingRuntime, 1),
        ("processor-no-root", Support::MissingRoot, 1),
        ("processor-pages", Support::MissingPages, 1),
        ("processor-x86", Support::X86Only, 1),
        ("processor-arm-only", Support::ArmOnly, 1),
        ("processor-unknown", Support::Unknown, 0),
        ("processor-other", Support::Unsupported, 0),
        ("processor-aur", Support::X86Only, 1),
    ] {
        print(name, &|v, cx| {
            let mut entry = if name == "processor-aur" {
                (**catalog.get(&AppId("com.spotify.Client".into())).unwrap()).clone()
            } else {
                (**app).clone()
            };
            if name == "processor-fex" {
                entry.offers[0].support = Support::AppleSilicon;
                entry.offers[1].download_size = Some(160_600_000);
            }
            entry.offers[index].support = support.clone();
            let selected = entry.offers[index].id.clone();
            let page = Page::App(entry.id.clone());
            v.catalog = Arc::new(Catalog::new(vec![], vec![Listing { app: entry, aliases: vec![] }], &[]));
            v.show(page, cx);
            v.source = Some(selected);
        });
    }
    print("formal-install", &|v, cx| {
        v.store = spec.clone();
        details(v, cx);
    });
    print("aur", &|v, cx| {
        let id = AppId("com.spotify.Client".into());
        let mut app = (**catalog.get(&id).unwrap()).clone();
        app.license = Some("Proprietary".into());
        app.developer = Some("Spotify".into());
        app.releases.clear();
        let package = &mut app.offers[1];
        package.version = Some("1:1.3.12.2781-1".into());
        package.download_size = None;
        package.installed_size = None;
        let facts = package.aur.as_mut().unwrap();
        facts.votes = 276;
        facts.modified = Some(1_796_741_665);
        let mut other = package.clone();
        other.id.reference = "spotify-dev".into();
        other.version = Some("1.3.12.2781-1".into());
        let facts = other.aur.as_mut().unwrap();
        facts.votes = 26;
        facts.modified = Some(1_797_673_631);
        app.offers.push(other);
        v.catalog = with_related(pictures, app);
        v.show(Page::App(id), cx);
        v.source = v.current().map(|app| app.offers[1].id.clone());
    });
    print("search", &|v, cx| {
        v.show(Page::Search, cx);
        v.query = "graphics".into();
        v.results =
            v.catalog.apps().iter().filter(|e| e.categories.contains(&"Graphics".to_owned())).cloned().collect();
    });
    print("installed", &|v, cx| v.show(Page::Installed, cx));
    print("updates", &|v, cx| v.show(Page::Updates, cx));
    print("settings", &|v, cx| v.show(Page::Settings, cx));
    print("destination", &|v, cx| {
        v.show(Page::Settings, cx);
        v.settings.available = true;
        v.settings.draft.spec_file = Some("hosts/laptop/apps.star".into());
        v.settings.draft.spec_list = dwerg_store::StoreList::User;
        v.settings.exists = Some(true);
    });
    print("create-file", &|v, cx| {
        v.store = spec.clone();
        v.show(Page::Settings, cx);
        v.settings.draft.spec_file = Some("hosts/desktop/apps.star".into());
        v.hear(News::File(v.page_request, "hosts/desktop/apps.star".into(), Ok(false)), cx);
    });
    print("formal-updates", &|v, cx| {
        let (backend, engine) = support::recorded(catalog.clone());
        *engine.outside_spec.lock().unwrap() = Some("org.gnome.Boxes".into());
        v.catalog = async_io::block_on(backend.load());
        v.store = backend;
        v.show(Page::Updates, cx);
    });
    for (name, error) in [("stale", Error::Stale), ("offline-install", Error::Offline("No network".into()))] {
        print(name, &|v, cx| {
            let (backend, engine) = support::recorded(catalog.clone());
            *engine.install_error.lock().unwrap() = Some(error.clone());
            backend.prefer(spec.preferences());
            v.catalog = async_io::block_on(backend.load());
            v.store = backend;
            details(v, cx);
        });
    }
    print("offline-removal", &|v, cx| {
        let (backend, engine) = support::recorded(catalog.clone());
        *engine.install_error.lock().unwrap() = Some(Error::Offline("No network".into()));
        v.catalog = async_io::block_on(backend.load());
        v.store = backend;
        let boxes = v.catalog.get(&AppId("org.gnome.Boxes".into())).unwrap();
        let change = Change::Remove(boxes.name.clone(), boxes.installed().unwrap().clone());
        let (send, events) = async_channel::unbounded();
        v.send = send;
        v.show(Page::Installed, cx);
        v.begin(change, cx);
        while v.running.is_some() {
            v.hear(events.recv_blocking().unwrap(), cx);
        }
        assert!(v.notice.as_ref().unwrap().details.contains("couldn’t push"));
    });
    print("refused", &|v, cx| {
        v.store = spec.clone();
        v.catalog = spec.catalog();
        details(v, cx);
        v.source = v.current().map(|app| app.offers[1].id.clone());
    });
    print("partial", &|v, cx| {
        let (backend, engine) = support::recorded(catalog.clone());
        *engine.interrupt_update.lock().unwrap() = Some(Error::Offline("lost connection".into()));
        v.catalog = async_io::block_on(backend.load());
        v.store = backend;
        v.show(Page::Updates, cx);
    });
    print("declared", &|v, cx| {
        v.store = spec.clone();
        let id = AppId("org.mozilla.firefox".into());
        let app = catalog.get(&id).unwrap();
        v.catalog = with_related(pictures, (**app).clone());
        v.show(Page::App(id.clone()), cx);
        assert!(v.current().unwrap().installed().is_some());
        let (send, events) = async_channel::unbounded();
        v.send = send;
        v.request_removal(app.name.clone(), app.installed().unwrap().clone(), cx);
        v.hear(events.recv_blocking().unwrap(), cx);
        assert!(v.notice.as_ref().unwrap().details.contains("desktop.star"));
    });
    print("packages", &|v, cx| {
        v.show(Page::Installed, cx);
        v.packages = true;
    });
    for name in ["partial-offline", "focused-retry"] {
        print(name, &|v, _| {
            v.failed.push(("Flathub".into(), Error::Offline("Offline".into())));
        });
    }
    if !narrow {
        print("direct", &|v, cx| {
            v.store = spec.clone();
            v.show(Page::Settings, cx);
            v.settings.draft.engine = dwerg_store::StoreEngine::Direct;
        });
        print("invalid-file", &|v, cx| {
            v.store = spec.clone();
            v.show(Page::Settings, cx);
            v.settings.draft.spec_file = Some("../apps.star".into());
        });
        print("checking", &|v, cx| {
            v.show(Page::Updates, cx);
            v.loading = true;
        });
        print("searching", &|v, cx| {
            v.show(Page::Search, cx);
            v.query = "paper plane".into();
            v.searching = true;
        });
        print("unavailable", &|v, cx| v.show(Page::App(AppId("removed".into())), cx));
        print("category", &|v, cx| v.show(Page::Category("Graphics".into()), cx));
        print("no-results", &|v, cx| {
            v.show(Page::Search, cx);
            v.query = "paper plane".into();
        });
        for name in ["empty", "offline", "loading", "error", "up-to-date", "none-installed"] {
            print(name, &|v, cx| {
                let mut empty = Catalog::default();
                match name {
                    "offline" => empty.failed.push(("Flathub".into(), Error::Offline("Offline".into()))),
                    "error" => empty.failed.push(("AUR".into(), Error::Busy)),
                    "loading" => v.loading = true,
                    "up-to-date" => v.show(Page::Updates, cx),
                    "none-installed" => v.show(Page::Installed, cx),
                    _ => {}
                }
                v.catalog = Arc::new(empty);
            });
        }
    }
    for (name, phase, done) in [("progress", Phase::Downloading, Some(0.58)), ("authorizing", Phase::Authorizing, None)]
    {
        print(name, &|v, cx| {
            details(v, cx);
            v.begin(Change::Install(app.name.clone(), app.offers[0].clone()), cx);
            v.transaction(Event::Progress(Progress {
                phase,
                offer: None,
                done,
                item: None,
                can_cancel: done.is_some(),
            }));
        });
    }
    let review = |v: &mut View, cx: &mut Context<View>, questions| {
        let (backend, engine) = support::recorded(catalog.clone());
        *engine.questions.lock().unwrap() = questions;
        v.catalog = async_io::block_on(backend.load());
        v.store = backend;
        let spotify = catalog.get(&AppId("com.spotify.Client".into())).unwrap();
        v.begin(Change::Install(spotify.name.clone(), spotify.offers[1].clone()), cx);
    };
    print("missing-recipe", &|v, cx| {
        review(
            v,
            cx,
            vec![Question::Build(vec![BuildScript {
                not_text: vec![],
                unreadable: vec!["PKGBUILD".into()],
                package: "spotify".into(),
                files: vec![],
            }])],
        );
    });
    print("review", &|v, cx| {
        v.show(Page::App(AppId("com.spotify.Client".into())), cx);
        v.source = v.current().map(|app| app.offers[1].id.clone());
    });
    print("review-inactive", &|v, cx| review(v, cx, vec![support::recipe("spotify")]));
    print("built-inactive", &|v, cx| review(v, cx, vec![Question::Built(vec![support::built()])]));
    print("non-text", &|v, cx| review(v, cx, vec![support::with_binary()]));
    print("built", &|v, cx| {
        let mut package = support::built();
        package.items = (0..40)
            .map(|i| {
                let mut item = package.items[1].clone();
                item.path = format!("/usr/bin/snapshot-{i}");
                item
            })
            .collect();
        review(v, cx, vec![Question::Built(vec![support::built()]), Question::Built(vec![package])]);
    });
    print("undo", &|v, cx| {
        v.store = spec.clone();
        details(v, cx);
    });
    print("transaction-error", &|v, cx| {
        v.store = dwerg_store::fake::store(dwerg_store::fake::Behaviour { step: Duration::ZERO, fails: true });
        async_io::block_on(v.store.load());
        details(v, cx);
    });
    print("remove", &|v, cx| v.show(Page::App(AppId("org.mozilla.firefox".into())), cx));
    if selected("remove") {
        assert!(host.backend().showing_dialog(window.id()).is_some());
    }
}

#[test]
fn pictures() {
    // llvmpipe rounds differently at different vector widths. Cargo can run other
    // tests on sibling threads, so set the environment only on the rendering process.
    if std::env::var("LP_NATIVE_VECTOR_WIDTH").as_deref() != Ok("128") {
        let data = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "film::pictures", "--nocapture"])
            .env("LP_NATIVE_VECTOR_WIDTH", "128")
            .env("ND_APP_DATA_DIR", data.path())
            .status()
            .unwrap();
        assert!(status.success(), "store picture process exited with {status}");
        return;
    }
    let folder = std::env::var_os("STORE_SHOTS")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from("../../artifacts/store-shots"));
    let photos = tempfile::tempdir().unwrap();
    // At 2x a slide is up to 1270 pixels wide. Upscaling a smaller image samples
    // adjacent atlas tiles, whose contents depend on the decode order.
    let previews = tempfile::tempdir().unwrap();
    let (width, height) = LANDSCAPE_SIZE;
    for scene in LANDSCAPES {
        ::image::open(format!("tests/pictures/{scene}.webp"))
            .unwrap()
            .thumbnail_exact(width, height)
            .save(previews.path().join(format!("{scene}.png")))
            .unwrap();
    }
    let pictures = Pictures::serve();
    render(photos.path(), false, false, &pictures, previews.path());
    render(photos.path(), true, false, &pictures, previews.path());
    render(photos.path(), false, true, &pictures, previews.path());

    let files = std::fs::read_dir(photos.path()).unwrap().map(|f| f.unwrap().path()).collect::<Vec<_>>();
    let selected = std::env::var("STORE_SHOTS_ONLY").ok();
    let required = if let Some(names) = selected.as_deref() {
        names.split(',').collect::<Vec<_>>()
    } else {
        assert!(files.len() >= 154, "only {} pictures", files.len());
        vec![
            "explore",
            "explore-next",
            "first-start",
            "catalogue-offline",
            "missing-metadata",
            "game",
            "updates",
            "partial-offline",
            "focused-retry",
            "stale",
            "offline-install",
            "offline-removal",
            "refused",
            "partial",
            "review",
            "built",
            "built-inactive",
            "review-inactive",
            "non-text",
            "progress",
            "remove",
            "undo",
            "transaction-error",
            "back",
            "create-file",
            "declared",
            "formal-updates",
        ]
    };
    for name in required {
        for scheme in ["light", "dark"] {
            if name == "game" {
                for position in ["-middle", "-end"] {
                    for size in ["", "-narrow", "-wide"] {
                        assert!(photos.path().join(format!("game{position}{size}-{scheme}.png")).is_file());
                    }
                }
            }
            let widths =
                if matches!(name, "game" | "explore" | "first-start" | "catalogue-offline" | "missing-metadata") {
                    &["", "-narrow", "-wide"][..]
                } else if matches!(name, "offline" | "error" | "loading" | "empty") {
                    &[""][..]
                } else {
                    &["", "-narrow"][..]
                };
            for width in widths {
                let file = photos.path().join(format!("{name}{width}-{scheme}.png"));
                assert!(file.is_file(), "missing {}", file.display());
            }
        }
    }
    let bless = std::env::var_os("DWERG_BLESS").is_some_and(|value| value == "1");
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let base = if bless { "artifacts/blessed" } else { "tests/golden" };
    let expected = root.join(base).join("store").join(std::env::consts::ARCH);
    if bless {
        std::fs::create_dir_all(&expected).unwrap();
    }
    std::fs::create_dir_all(&folder).unwrap();
    let mut different = Vec::new();
    for file in files {
        let filename = file.file_name().unwrap().to_str().unwrap();
        assert!(photos.path().join(filename.replace("-light.png", "-dark.png")).exists());
        assert!(std::fs::copy(&file, folder.join(filename)).unwrap() > 0);
        let golden = expected.join(filename);
        if bless {
            std::fs::copy(&file, &golden).unwrap();
            continue;
        }
        let actual = ::image::open(&file).unwrap().into_rgba8();
        if !::image::open(&golden).is_ok_and(|image| image.into_rgba8() == actual) {
            different.push(filename.to_owned());
        }
    }
    for scheme in ["light", "dark"] {
        for width in ["", "-narrow"] {
            let plain = photos.path().join(format!("partial-offline{width}-{scheme}.png"));
            let focused = photos.path().join(format!("focused-retry{width}-{scheme}.png"));
            if plain.exists() && focused.exists() {
                let plain = ::image::open(plain).unwrap().into_rgba8();
                let focused = ::image::open(focused).unwrap().into_rgba8();
                let changed = plain
                    .pixels()
                    .zip(focused.pixels())
                    .take((plain.width() * plain.height() / 4) as usize)
                    .filter(|(a, b)| a != b)
                    .count();
                assert!(changed > 100, "no visible focus on Try again{width}-{scheme}");
            }
        }
    }
    assert!(different.is_empty(), "Store pictures differ in {}: {different:?}", folder.display());
}

/// The compositor tests launch this test binary in an isolated Wayland session.
#[test]
#[ignore = "requires dwerg-test's obstruction fixture"]
fn review_window() -> nd::Result<()> {
    let barrier = std::path::PathBuf::from(std::env::var_os("DWERG_REVIEW_BARRIER").unwrap());
    Application::new(nd::manifest!()).run(move |cx| {
        let (send, news) = async_channel::unbounded();
        let catalog = async_io::block_on(dwerg_store::fake::store(Default::default()).load());
        let (store, engine) = support::recorded(catalog.clone());
        let mut second = support::built();
        second.package = "second-package".into();
        *engine.review_barrier.lock().unwrap() = Some(barrier);
        *engine.questions.lock().unwrap() =
            vec![Question::Built(vec![support::built()]), Question::Built(vec![second])];
        let window = start(cx, store, 1040., 760., send);
        let view = window.root().clone();
        let begin = view.clone();
        nd::system::spawn(async { async_io::Timer::after(Duration::from_millis(1500)).await }, move |_, cx| {
            begin.update(cx, |view, cx| {
                let spotify = catalog.get(&AppId("com.spotify.Client".into())).unwrap();
                view.begin(Change::Install(spotify.name.clone(), spotify.offers[1].clone()), cx);
            });
        });
        follow(view, news);
    })
}
