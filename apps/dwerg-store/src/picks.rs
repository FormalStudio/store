use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    sync::Arc,
};

use dwerg_store::{App as Entry, AppId, Kind, Rankings, SourceId};
use nd::components::ShelfHandle;

pub(crate) const CATEGORIES: &[(&str, &str)] = &[
    ("Game", "Games"),
    ("Graphics", "Graphics"),
    ("AudioVideo", "Music & video"),
    ("Network", "Internet"),
    ("Office", "Office"),
    ("Development", "Development"),
    ("Education", "Learning"),
    ("HealthFitness", "Health"),
    ("Utility", "Utilities"),
];

pub(crate) fn category(tag: &str) -> Option<&'static str> {
    let key = match tag {
        "Audio" | "Video" => "AudioVideo",
        "Science" => "Education",
        "Settings" | "System" => "Utility",
        other => other,
    };
    CATEGORIES.iter().find(|(id, _)| *id == key).map(|&(id, _)| id)
}

pub(crate) fn categories(app: &Entry) -> impl Iterator<Item = &'static str> + '_ {
    app.categories.iter().filter_map(|tag| category(tag))
}

#[derive(Default)]
pub(crate) struct Picks {
    pub featured: Vec<Arc<Entry>>,
    pub refresh_on_leave: bool,
    popular: HashMap<AppId, usize>,
    pub banner: ShelfHandle,
    pub tiles: ShelfHandle,
    pub categories: Vec<(&'static str, &'static str)>,
    pub rows: Vec<Row>,
}

pub(crate) struct Row {
    pub title: &'static str,
    pub apps: Vec<Arc<Entry>>,
    pub handle: ShelfHandle,
}

fn release(app: &Entry, day: u64) -> Option<u64> {
    app.releases.iter().filter_map(|release| u64::try_from(release.date?).ok()).find(|date| date / 86400 <= day)
}

fn pictured(app: &Entry) -> bool {
    app.screenshots.first().is_some_and(|s| !s.images.is_empty())
}

fn tie(app: &Entry) -> u64 {
    let mut hash = DefaultHasher::new();
    app.id.hash(&mut hash);
    hash.finish()
}

impl Picks {
    pub fn empty(&self) -> bool {
        self.rows.is_empty() && self.featured.is_empty()
    }

    pub fn image_failed(&mut self, id: &AppId) {
        let Some(index) = self.featured.iter().position(|app| app.id == *id) else { return };
        let mut app = self.featured.remove(index);
        if let Some(rank) = self.popular.get(id) {
            let Some(row) = self.rows.iter_mut().find(|row| row.title == "Popular") else {
                self.rows.insert(0, Row { title: "Popular", apps: vec![app], handle: ShelfHandle::new() });
                return;
            };
            let at = row.apps.partition_point(|entry| self.popular.get(&entry.id).is_some_and(|other| other < rank));
            row.apps.insert(at, app);
            if row.apps.len() <= self.popular.len() {
                return;
            }
            app = row.apps.remove(self.popular.len());
        }
        if let Some(row) = self.rows.iter_mut().find(|row| row.title == "Other apps") {
            row.apps.push(app);
        } else {
            self.rows.push(Row { title: "Other apps", apps: vec![app], handle: ShelfHandle::new() });
        }
    }

    pub fn new(catalog: &[Arc<Entry>], rankings: &Rankings, day: u64) -> Self {
        let mut available = HashSet::new();
        let mut local = Vec::new();
        let mut flatpaks = HashMap::new();
        let mut packages = HashMap::new();
        for app in catalog.iter().filter(|a| a.kind == Kind::Desktop) {
            available.extend(categories(app));
            // Flatpak can list names and one-line summaries before it has any AppStream data.
            let summary_only = app.icon.is_none()
                && !pictured(app)
                && app.categories.is_empty()
                && app.releases.is_empty()
                && app.offers.iter().all(|o| matches!(o.id.source, SourceId::Flatpak(_)));
            if summary_only || app.installed().is_some() || app.offers.iter().all(|o| o.support.incompatible()) {
                continue;
            }
            local.push(app);
            for offer in app.offers.iter().filter(|o| !o.support.incompatible()) {
                match &offer.id.source {
                    SourceId::Flatpak(remote) if rankings.flathub.contains(remote) => {
                        flatpaks.insert(offer.id.name(), app);
                    }
                    SourceId::Distro => {
                        // One package can install a whole suite. Its rank says nothing about an individual launcher.
                        packages.entry(offer.id.name()).and_modify(|slot| *slot = None).or_insert(Some(app));
                    }
                    _ => {}
                }
            }
        }
        let categories: Vec<_> = CATEGORIES.iter().copied().filter(|(id, _)| available.contains(id)).collect();
        local.sort_by_cached_key(|app| {
            std::cmp::Reverse((
                app.icon.is_some(),
                pictured(app),
                !app.summary.is_empty(),
                app.offers.iter().any(|o| o.verified),
                app.offers.iter().any(|o| o.id.source == SourceId::Distro)
                    && app.offers.iter().any(|o| matches!(o.id.source, SourceId::Flatpak(_))),
                release(app, day),
                tie(app),
            ))
        });
        let from_hub = |id: &String| flatpaks.get(id.as_str()).copied();
        let mut hub = rankings.popular.iter().filter_map(from_hub);
        let mut arch: Vec<_> =
            rankings.packages.iter().filter_map(|name| packages.get(name.as_str()).copied().flatten()).collect();
        arch.sort_by_key(|app| !pictured(app));
        let mut arch = arch.into_iter();
        // Install counts and percentages have different denominators. Alternate the two lists by rank.
        let mut popular = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let pair = [hub.next(), arch.next()];
            if pair.iter().all(Option::is_none) {
                break;
            }
            popular.extend(pair.into_iter().flatten().filter(|app| seen.insert(&app.id)));
        }

        let mut pool: Vec<_> = popular.iter().copied().filter(|a| pictured(a)).take(12).collect();
        if pool.len() < 5 {
            pool.extend(local.iter().copied().filter(|a| pictured(a) && !seen.contains(&a.id)).take(12 - pool.len()));
        }
        let slides = (local.len() / 4).clamp(1, 5).min(pool.len());
        let featured: Vec<_> =
            pool.iter().cycle().skip(day as usize % pool.len().max(1)).take(slides).map(|&app| app.clone()).collect();
        let mut used: HashSet<_> = featured.iter().map(|app| app.id.clone()).collect();
        let mut rows = Vec::new();
        let limit = (local.len() / 3).clamp(3, 10);
        let small = (8..=12).contains(&local.len());
        let mut add = |title, candidates: Vec<&Arc<Entry>>| {
            let other = title == "Other apps";
            let mut apps = Vec::new();
            for app in candidates {
                if used.insert(app.id.clone()) {
                    apps.push(app.clone());
                    if !other && apps.len() == limit {
                        break;
                    }
                }
            }
            if small && apps.len() == 1 && !other {
                used.remove(&apps[0].id);
                return 0;
            }
            let count = apps.len();
            if count > 0 {
                rows.push(Row { title, apps, handle: ShelfHandle::new() });
            }
            count
        };
        let ranks = popular.iter().take(limit).enumerate().map(|(index, app)| (app.id.clone(), index)).collect();
        let popular_count = add("Popular", popular);
        add("Trending", rankings.trending.iter().filter_map(from_hub).collect());
        let mut recent: Vec<_> =
            local.iter().copied().filter(|a| release(a, day).is_some_and(|date| day - date / 86400 < 30)).collect();
        recent.sort_by_key(|app| std::cmp::Reverse(release(app, day)));
        add("Recently updated", recent);
        if popular_count == 0 {
            add("Discover", local.clone());
        }
        let matches = |key| local.iter().copied().filter(|a| self::categories(a).any(|id| id == key)).collect();
        add("Games", matches("Game"));
        add("Verified on Flathub", local.iter().copied().filter(|a| a.offers.iter().any(|o| o.verified)).collect());
        let mut sections = 0;
        for &(key, title) in
            categories.iter().cycle().skip(day as usize % categories.len().max(1)).take(categories.len())
        {
            if key != "Game" && add(title, matches(key)) > 0 {
                sections += 1;
                if sections == 2 {
                    break;
                }
            }
        }
        if local.len() <= 12 {
            add("Other apps", local);
        }
        Self { featured, categories, rows, popular: ranks, ..Self::default() }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a missing pick fails this test")]

    use super::*;

    fn desktop() -> Vec<Arc<Entry>> {
        let catalog = async_io::block_on(dwerg_store::fake::store(Default::default()).load());
        catalog.apps().iter().filter(|a| a.kind == Kind::Desktop).cloned().collect()
    }

    #[test]
    fn local_choices_rotate_without_featuring_an_installation_or_a_future_release() {
        let mut apps = desktop();
        for app in &mut apps {
            Arc::make_mut(app).releases[0].date = Some(match app.name.as_str() {
                "SuperTuxKart" => 105 * 86400,
                "Spotify" => 99 * 86400,
                _ => 95 * 86400,
            });
        }
        let picks = Picks::new(&apps, &Rankings::default(), 100);
        let next = Picks::new(&apps, &Rankings::default(), 101);
        assert_ne!(picks.featured[0].id, next.featured[0].id);
        assert!(picks.featured[0].installed().is_none());
        apps.iter_mut().for_each(|app| Arc::make_mut(app).screenshots.clear());
        let local = Picks::new(&apps, &Rankings::default(), 100);
        assert!(local.featured.is_empty());
        assert_eq!(local.rows[0].title, "Recently updated");
        assert_eq!(local.rows[0].apps[0].name, "Spotify");
        assert_eq!(local.rows[0].apps.len(), 2);
        assert_eq!(local.rows[1].apps[0].name, "SuperTuxKart");
    }

    #[test]
    fn rankings_match_offers_and_never_repeat_an_app() {
        let mut apps = desktop();
        for app in &mut apps {
            Arc::make_mut(app).screenshots.clear();
        }
        let mut rankings = Rankings {
            flathub: vec!["flathub".into()],
            popular: vec!["org.mozilla.firefox".into(), "com.spotify.Client".into()],
            packages: vec!["linux".into(), "inkscape".into()],
            trending: vec!["org.inkscape.Inkscape".into()],
        };
        let picks = Picks::new(&apps, &rankings, 100);
        assert_eq!(picks.rows[0].title, "Popular");
        assert_eq!(picks.rows[0].apps[0].name, "Spotify");
        assert_eq!(picks.rows[0].apps[1].name, "Inkscape");
        assert_eq!(picks.rows[1].apps[0].name, "SuperTuxKart");
        rankings.packages.clear();
        let picks = Picks::new(&apps, &rankings, 100);
        assert_eq!(picks.rows[1].title, "Trending");
        assert_eq!(picks.rows[1].apps[0].name, "Inkscape");
        rankings.flathub.clear();
        assert_eq!(Picks::new(&apps, &rankings, 100).rows[0].title, "Discover");
    }

    #[test]
    fn package_popularity_is_ambiguous_for_a_bundle_of_desktop_apps() {
        let mut apps = desktop();
        let mut companion = (**apps.iter().find(|app| app.name == "Inkscape").unwrap()).clone();
        companion.id.0 = "org.example.Companion".into();
        companion.name = "Companion".into();
        apps.push(Arc::new(companion));
        let rankings = Rankings { packages: vec!["inkscape".into(), "supertuxkart".into()], ..Default::default() };
        for app in &mut apps {
            Arc::make_mut(app).screenshots.clear();
        }
        let picks = Picks::new(&apps, &rankings, 0);
        assert_eq!(picks.rows[0].title, "Popular");
        assert_eq!(picks.rows[0].apps.len(), 1);
        assert_eq!(picks.rows[0].apps[0].name, "SuperTuxKart");
    }

    #[test]
    fn only_a_matching_offer_counts_and_an_installation_in_another_source_wins() {
        let apps = desktop();
        let rankings = Rankings {
            flathub: vec!["flathub".into()],
            popular: vec!["org.mozilla.firefox".into(), "org.inkscape.Inkscape".into(), "com.spotify.Client".into()],
            packages: vec!["firefox".into(), "inkscape".into(), "supertuxkart".into()],
            ..Default::default()
        };
        let picks = Picks::new(&apps, &rankings, 0);
        assert_eq!(picks.featured[0].name, "Inkscape");
        let titles: Vec<_> = picks.rows.iter().flat_map(|row| row.apps.iter().map(|app| app.name.as_str())).collect();
        assert_eq!(titles, ["Spotify", "SuperTuxKart"]);
        let arch = Picks::new(&apps, &Rankings { flathub: vec![], ..rankings }, 1);
        assert_eq!(arch.featured[0].name, "SuperTuxKart");
        assert_eq!(arch.rows[0].apps[0].name, "Inkscape");
    }

    #[test]
    fn the_local_order_prefers_a_verified_app_then_one_available_in_both_formats() {
        let mut apps = desktop();
        for app in &mut apps {
            let app = Arc::make_mut(app);
            app.screenshots.clear();
            app.releases.clear();
            if app.name == "Spotify" {
                app.offers[0].verified = true;
            }
        }
        let local = Picks::new(&apps, &Rankings::default(), 0);
        let names = local.rows[0].apps.iter().map(|app| app.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names, ["Spotify", "Inkscape", "SuperTuxKart"]);
    }

    #[test]
    fn ten_apps_leave_room_for_rows_and_keep_a_daily_first_slide() {
        let template = desktop().into_iter().find(|app| app.name == "Spotify").unwrap();
        let apps: Vec<_> = (0..10)
            .map(|i| {
                let mut app = (*template).clone();
                app.id.0 = format!("app{i}");
                app.categories = vec![if i < 3 { "Game" } else { "Utility" }.into()];
                app.offers[0].verified = i >= 3;
                app.releases.clear();
                Arc::new(app)
            })
            .collect();
        let today = Picks::new(&apps, &Rankings::default(), 0);
        assert!(today.rows.iter().all(|row| row.apps.len() >= 2));
        let tomorrow = Picks::new(&apps, &Rankings::default(), 1);
        assert!(today.featured.len() > 1);
        assert_eq!(today.featured[1].id, tomorrow.featured[0].id);
        let all: HashSet<_> =
            today.featured.iter().chain(today.rows.iter().flat_map(|row| &row.apps)).map(|app| &app.id).collect();
        assert_eq!(all.len(), 10);
        let games = today.rows.iter().find(|row| row.title == "Games").unwrap();
        assert!(games.apps.iter().all(|app| categories(app).any(|tag| tag == "Game")));
        let verified = today.rows.iter().find(|row| row.title == "Verified on Flathub").unwrap();
        assert!(verified.apps.iter().all(|app| app.offers[0].verified));
    }

    #[test]
    fn failed_popular_previews_keep_their_rank() {
        let rankings = Rankings { packages: vec!["inkscape".into(), "supertuxkart".into()], ..Default::default() };
        let mut picks = Picks::new(&desktop(), &rankings, 0);
        let id = picks.featured[0].id.clone();
        picks.image_failed(&id);
        assert_eq!(picks.rows[0].title, "Popular");
        assert_eq!(picks.rows[0].apps[0].id, id);
        assert_eq!(picks.rows.iter().flat_map(|row| &row.apps).filter(|app| app.id == id).count(), 1);
    }

    #[test]
    fn a_failed_screenshot_leaves_a_link_to_the_app_without_an_empty_slide() {
        let mut picks = Picks::new(&desktop(), &Rankings::default(), 0);
        let id = picks.featured[0].id.clone();
        picks.image_failed(&id);
        picks.image_failed(&id);
        assert!(picks.featured.is_empty());
        assert_eq!(picks.rows.iter().flat_map(|row| &row.apps).filter(|app| app.id == id).count(), 1);
    }

    #[test]
    fn a_remote_summary_or_an_incompatible_build_cannot_fill_explore() {
        let mut apps = desktop();
        for app in &mut apps {
            let app = Arc::make_mut(app);
            if app.name == "Spotify" {
                app.offers.truncate(1);
                app.icon = None;
                app.categories.clear();
                app.releases.clear();
                app.screenshots.clear();
            } else {
                for offer in &mut app.offers {
                    offer.support = dwerg_store::Support::Unsupported;
                }
            }
        }
        let lists = Rankings {
            flathub: vec!["flathub".into()],
            popular: vec!["com.spotify.Client".into()],
            ..Default::default()
        };
        assert!(Picks::new(&apps, &lists, 100).empty());
    }

    #[test]
    fn the_music_and_video_filter_accepts_each_main_tag() {
        for tag in ["Audio", "AudioVideo", "Video"] {
            assert_eq!(category(tag), Some("AudioVideo"));
        }
        assert_eq!(category("GTK"), None);
    }
}
