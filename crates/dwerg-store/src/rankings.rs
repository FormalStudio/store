//! Public lists used only to order apps already in the catalogue.

use std::{fs::File, io::Read, path::Path, sync::Mutex, thread, time::Duration};

use serde::Deserialize;

use crate::{Environment, RemoteId, environment, sources::flatpak, web};

const LIMIT: u64 = 1024 * 1024;
const DAY: Duration = Duration::from_secs(86400);

/// Source identifiers in order of popularity or growth.
#[derive(Clone, Default)]
pub struct Rankings {
    /// Enabled installations of the official remote.
    pub flathub: Vec<RemoteId>,
    /// Flathub installs over the last month.
    pub popular: Vec<String>,
    /// Flathub install growth over two weeks.
    pub trending: Vec<String>,
    /// Share of reports containing each package last month.
    pub packages: Vec<String>,
}

#[derive(Clone, Copy)]
enum Feed {
    Popular,
    Trending,
    Packages,
}

impl Rankings {
    /// Takes a later answer. Loads can overlap, and one that got nothing must not empty a list that another has filled.
    pub fn take(&mut self, later: Self) {
        self.flathub = later.flathub;
        for (list, ids) in [
            (&mut self.popular, later.popular),
            (&mut self.trending, later.trending),
            (&mut self.packages, later.packages),
        ] {
            if !ids.is_empty() {
                *list = ids;
            }
        }
    }

    /// Run on a worker. Each list can arrive from disk and again from the network.
    pub fn load(machine: &Environment, publish: impl Fn(Self) + Sync) {
        let flathub: Vec<_> = flatpak::remotes(machine)
            .unwrap_or_default()
            .iter()
            .filter(|remote| remote.is_flathub())
            .map(flatpak::Remote::id)
            .collect();
        let mut feeds = Vec::new();
        if !flathub.is_empty() {
            feeds.extend([Feed::Popular, Feed::Trending]);
        }
        if machine.has_pacman() {
            feeds.push(Feed::Packages);
        }
        let lists = Mutex::new(Self { flathub, ..Self::default() });
        thread::scope(|scope| {
            for feed in feeds {
                let (file, address) = match feed {
                    Feed::Popular => {
                        ("popular.json", "https://flathub.org/api/v2/collection/popular?page=1&per_page=48")
                    }
                    Feed::Trending => {
                        ("trending.json", "https://flathub.org/api/v2/collection/trending?page=1&per_page=48")
                    }
                    Feed::Packages => ("packages.json", "https://pkgstats.archlinux.de/api/packages?limit=5000"),
                };
                let (lists, publish) = (&lists, &publish);
                scope.spawn(move || {
                    feed.load(
                        &machine.cache.join(file),
                        || web::get(address, LIMIT).ok(),
                        |ids| {
                            let Ok(mut lists) = lists.lock() else { return };
                            match feed {
                                Feed::Popular => lists.popular = ids,
                                Feed::Trending => lists.trending = ids,
                                Feed::Packages => lists.packages = ids,
                            }
                            publish(lists.clone());
                        },
                    );
                });
            }
        });
        if let Ok(lists) = lists.into_inner()
            && lists.popular.is_empty()
            && lists.trending.is_empty()
            && lists.packages.is_empty()
        {
            publish(lists);
        }
    }
}

impl Feed {
    fn parse(self, bytes: &[u8]) -> Option<Vec<String>> {
        #[derive(Deserialize)]
        struct Hit {
            app_id: String,
        }
        #[derive(Deserialize)]
        struct Hits {
            hits: Vec<Hit>,
        }
        #[derive(Deserialize)]
        struct Package {
            name: String,
            popularity: f64,
        }
        #[derive(Deserialize)]
        struct Stats {
            #[serde(rename = "packagePopularities")]
            packages: Vec<Package>,
        }

        if bytes.len() as u64 > LIMIT {
            return None;
        }
        let ids: Vec<_> = match self {
            Self::Popular | Self::Trending => {
                let hits = serde_json::from_slice::<Hits>(bytes).ok()?.hits;
                hits.into_iter().take(48).map(|hit| hit.app_id).collect()
            }
            Self::Packages => {
                let mut packages = serde_json::from_slice::<Stats>(bytes).ok()?.packages;
                packages.sort_by(|a, b| b.popularity.total_cmp(&a.popularity));
                packages.into_iter().take(5000).map(|package| package.name).collect()
            }
        };
        (!ids.is_empty() && ids.iter().all(|id| !id.is_empty() && id.len() <= 255)).then_some(ids)
    }

    fn cached(self, file: &Path) -> Option<(Duration, Vec<String>)> {
        let input = File::open(file).ok()?;
        let age = input.metadata().ok()?.modified().ok()?.elapsed().ok()?;
        if age >= DAY * 7 {
            return None;
        }
        let mut bytes = Vec::new();
        input.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
        Some((age, self.parse(&bytes)?))
    }

    fn load(self, file: &Path, fetch: impl FnOnce() -> Option<Vec<u8>>, mut publish: impl FnMut(Vec<String>)) {
        if let Some((age, ids)) = self.cached(file) {
            publish(ids);
            if age < DAY {
                return;
            }
        }
        if let Some(bytes) = fetch()
            && let Some(ids) = self.parse(&bytes)
        {
            let _ = environment::write(file, &bytes);
            publish(ids);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a missing fixture fails this test")]

    use super::*;
    use std::{fs, time::SystemTime};

    const POPULAR: &[u8] = include_bytes!("../tests/collections/popular.json");
    const TRENDING: &[u8] = include_bytes!("../tests/collections/trending.json");
    const PACKAGES: &[u8] = include_bytes!("../tests/collections/packages.json");

    #[test]
    fn public_lists_keep_source_order() {
        let ids = Feed::Popular.parse(POPULAR).unwrap();
        assert_eq!(&ids[..2], ["org.mozilla.firefox", "org.vinegarhq.Sober"]);
        assert_eq!(Feed::Trending.parse(TRENDING).unwrap()[0], "org.kde.optiimage");
        assert_eq!(
            Feed::Packages.parse(PACKAGES).unwrap(),
            ["acl", "firefox", "gimp", "inkscape", "blender", "supertuxkart"]
        );
        assert!(Feed::Packages.parse(POPULAR).is_none());
        assert!(Feed::Popular.parse(br#"{"hits":[]}"#).is_none());
    }

    #[test]
    fn a_fresh_file_needs_no_request_and_stale_answers_survive_a_failed_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("popular.json");
        let mut reads = Vec::new();
        let mut load = |answer: Option<&[u8]>| {
            let mut called = false;
            let mut seen = Vec::new();
            Feed::Popular.load(
                &file,
                || {
                    called = true;
                    answer.map(<[u8]>::to_vec)
                },
                |ids| seen.push(ids[0].clone()),
            );
            reads.push((called, seen));
        };
        load(Some(POPULAR));
        load(None);
        let age = |days: u64| {
            File::open(&file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(days * 86400)).unwrap()
        };
        age(2);
        load(None);
        load(Some(TRENDING));
        age(8);
        load(None);
        let first = "org.mozilla.firefox".to_owned();
        assert_eq!(
            reads,
            [
                (true, vec![first.clone()]),
                (false, vec![first.clone()]),
                (true, vec![first.clone()]),
                (true, vec![first, "org.kde.optiimage".into()]),
                (true, vec![])
            ]
        );
    }

    #[test]
    fn corrupt_or_oversized_data_never_replaces_a_good_list() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("popular.json");
        for bad in [b"broken".to_vec(), [POPULAR, &vec![b' '; LIMIT as usize]].concat()] {
            fs::write(&file, &bad).unwrap();
            let mut seen = Vec::new();
            Feed::Popular.load(&file, || Some(POPULAR.to_vec()), |ids| seen.push(ids));
            assert_eq!(seen.len(), 1);
            assert_eq!(fs::read(&file).unwrap(), POPULAR);
            File::open(&file).unwrap().set_modified(SystemTime::now() - Duration::from_secs(86400)).unwrap();
            Feed::Popular.load(&file, || Some(bad), |ids| seen.push(ids));
            assert_eq!(seen.len(), 2);
            assert_eq!(fs::read(&file).unwrap(), POPULAR);
        }
    }
}
