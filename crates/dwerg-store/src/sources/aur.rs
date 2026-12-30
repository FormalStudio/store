//! The Arch User Repository, over its RPC. It has far too much to list, so only what is installed from it is, and the rest
//! is asked for.

use std::{collections::BTreeMap, sync::Arc};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::{
    AurFacts, Error, Installed, Kind, Listing, Offer, OfferId, OnMachine, Reach, Source, SourceId, SourceInfo,
    environment,
    sources::{
        alpm::{Alpm, Package, compare, is_name},
        distro::plain,
    },
    web,
};

/// How many packages are asked about at a time. The address may have 4443 bytes.
const AT_ONCE: usize = 80;
/// How many of the found ones are kept, those with the most votes.
const FOUND: usize = 100;
const LARGEST: u64 = 32 << 20;

/// What the RPC says of a package.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct Info {
    /// Its name.
    pub name: String,
    /// The name of the script that builds it, and maybe others with it.
    pub package_base: String,
    /// Its version, as far as the script knows it before it runs.
    pub version: String,
    pub(crate) description: Option<String>,
    #[serde(rename = "URL")]
    pub(crate) url: Option<String>,
    pub(crate) num_votes: u32,
    pub(crate) maintainer: Option<String>,
    pub(crate) out_of_date: Option<i64>,
    pub(crate) last_modified: Option<i64>,
    pub(crate) license: Vec<String>,
    /// What it needs to run.
    pub depends: Vec<String>,
    /// What it needs to be built.
    pub make_depends: Vec<String>,
    /// What else it stands for.
    pub provides: Vec<String>,
}

impl Info {
    /// What it would be once it is installed, as far as a dependency asks.
    pub fn package(&self) -> Package {
        let (name, version, provides) = (self.name.clone(), self.version.clone(), self.provides.clone());
        Package { name, version, provides, ..Package::default() }
    }
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    results: Vec<Info>,
    error: Option<String>,
}

/// The AUR.
pub struct Aur {
    hardware: Arc<crate::processor::Hardware>,
    alpm: Arc<Alpm>,
}

impl Aur {
    /// The one that a machine asks.
    pub fn new(hardware: Arc<crate::processor::Hardware>, alpm: Arc<Alpm>) -> Self {
        Self { hardware, alpm }
    }

    fn ask(&self, path: &[&str], query: &[(&str, &str)]) -> Result<Answer, Error> {
        let wrong = |error: &dyn std::fmt::Display| Error::failed("AUR", error);
        let mut url = Url::parse(&self.hardware.environment.aur).map_err(|error| wrong(&error))?;
        url.path_segments_mut().map_err(|()| wrong(&"no address"))?.extend(["rpc", "v5"]).extend(path);
        url.query_pairs_mut().extend_pairs(query);
        serde_json::from_slice(&web::get(url.as_str(), LARGEST)?).map_err(|error| wrong(&error))
    }

    /// What it has of these. Some may be missing.
    pub fn info(&self, names: &[&str]) -> Result<Vec<Info>, Error> {
        let names: Vec<_> = names.iter().copied().filter(|name| is_name(name)).collect();
        let mut found = Vec::new();
        for names in names.chunks(AT_ONCE) {
            let query: Vec<_> = names.iter().map(|name| ("arg[]", *name)).collect();
            let answer = self.ask(&["info"], &query)?;
            if let Some(error) = answer.error {
                return Err(Error::failed("AUR", error));
            }
            found.extend(answer.results);
        }
        // They become names of folders and arguments.
        found.retain(|info| is_name(&info.name) && is_name(&info.package_base));
        Ok(found)
    }

    /// The script that builds a package with the files that belong to it, as an archive.
    pub fn snapshot(&self, base: &str) -> Result<Vec<u8>, Error> {
        web::get(&format!("{}/cgit/aur.git/snapshot/{base}.tar.gz", self.hardware.environment.aur), LARGEST)
    }

    /// What is installed and in no repository.
    fn foreign(&self) -> Result<Vec<Package>, Error> {
        let repositories = self.alpm.repositories()?;
        let packages = self.alpm.local()?.into_iter();
        Ok(packages.filter(|package| repositories.get(&package.name).is_none()).collect())
    }

    fn recipe_support(&self, offer: &Offer) -> crate::Support {
        let name = offer.id.name();
        let base = match &offer.aur {
            Some(info) => info.base.clone(),
            None => {
                let info = self.info(&[name]).unwrap_or_default().into_iter().find(|info| info.name == name);
                let Some(info) = info else { return crate::Support::Unknown };
                info.package_base
            }
        };
        if !is_name(&base) {
            return crate::Support::Unknown;
        }
        let Ok(mut url) = Url::parse(&format!("{}/cgit/aur.git/plain/.SRCINFO", self.hardware.environment.aur)) else {
            return crate::Support::Unknown;
        };
        url.query_pairs_mut().append_pair("h", &base);
        let Ok(bytes) = web::get(url.as_str(), 1 << 20) else { return crate::Support::Unknown };
        let Ok(text) = std::str::from_utf8(&bytes) else { return crate::Support::Unknown };
        self.hardware.support(&SourceId::Aur, &architectures(text, &base, name))
    }

    fn file(&self) -> std::path::PathBuf {
        self.hardware.environment.cache.join("aur.json")
    }

    /// What the AUR said of the packages of this machine when it was asked last.
    fn known(&self) -> BTreeMap<String, Info> {
        let read = std::fs::read(self.file()).ok().and_then(|text| serde_json::from_slice::<Vec<Info>>(&text).ok());
        read.unwrap_or_default().into_iter().map(|info| (info.name.clone(), info)).collect()
    }
}

fn listing(info: Info) -> Listing {
    let package = Package {
        name: info.name,
        version: info.version,
        description: info.description.unwrap_or_default(),
        url: info.url.unwrap_or_default(),
        licenses: info.license,
        ..Package::default()
    };
    let offer = Offer {
        id: OfferId { source: SourceId::Aur, reference: package.name.clone() },
        source_name: "AUR".into(),
        support: crate::Support::Unknown,
        installation: None,
        repository: None,
        version: Some(package.version.clone()),
        download_size: None,
        installed_size: None,
        installed: None,
        aur: Some(AurFacts {
            base: info.package_base,
            votes: info.num_votes,
            maintainer: info.maintainer,
            out_of_date: info.out_of_date,
            modified: info.last_modified,
        }),
        verified: false,
    };
    plain(&package, offer)
}

impl Source for Aur {
    fn support(&self, offer: &Offer, _reach: Reach) -> crate::Support {
        if offer.installed.as_ref().is_some_and(|it| !it.update) && offer.support != crate::Support::Unknown {
            return offer.support.clone();
        }
        let answer = self.recipe_support(offer);
        if answer == crate::Support::Unknown && self.hardware.environment.arch == "x86_64" {
            return crate::Support::Unspecified;
        }
        answer
    }

    fn info(&self) -> Vec<SourceInfo> {
        vec![SourceInfo { id: SourceId::Aur, name: "AUR".into() }]
    }

    fn list(&self) -> Result<Vec<Listing>, Error> {
        let known = self.known();
        let foreign = self.foreign()?;
        Ok(foreign
            .iter()
            .filter_map(|package| {
                let mut found = listing(known.get(&package.name)?.clone());
                found.app.offers[0].support = self.hardware.support(&SourceId::Aur, &[&package.architecture]);
                Some(found)
            })
            .collect())
    }

    fn has(&self, id: &SourceId) -> bool {
        *id == SourceId::Aur
    }

    fn installed(&self) -> Result<Vec<OnMachine>, Error> {
        let known = self.known();
        // Without the lists of the repositories, which the distribution's source tells of, those that are known to be from
        // here still are.
        let packages = self.foreign().or_else(|_| self.alpm.local())?;
        let packages = packages.into_iter().filter_map(|package| {
            // One that was just installed is not known yet, unless this made it.
            let info = known.get(&package.name)?;
            Some(OnMachine {
                id: OfferId { source: SourceId::Aur, reference: package.name.clone() },
                installed: Installed {
                    update: compare(&info.version, &package.version).is_gt(),
                    version: Some(package.version),
                    commit: None,
                    needed: package.needed,
                    reach: Reach::Machine,
                },
                newer: None,
                name: package.name,
                summary: package.description,
                kind: Kind::Package,
            })
        });
        Ok(packages.collect())
    }

    fn refresh(&self) -> Result<(), Error> {
        let foreign = self.foreign()?;
        let names: Vec<_> = foreign.iter().map(|package| &*package.name).collect();
        self.remember(self.info(&names)?, false)
    }

    fn find(&self, query: &str) -> Result<Vec<Listing>, Error> {
        // It looks for one text. The longest word finds the least, and the catalog looks for the others in that.
        let Some(word) = query.split_whitespace().max_by_key(|word| word.len()).filter(|word| word.len() > 1) else {
            return Ok(Vec::new());
        };
        let answer = self.ask(&["search", &word.to_lowercase()], &[("by", "name-desc")])?;
        // It refuses to tell of too many, and does so in this way.
        if answer.error.is_some() {
            return Ok(Vec::new());
        }
        let mut found = answer.results;
        found.retain(|info| is_name(&info.name));
        found.sort_by_key(|info| std::cmp::Reverse(info.num_votes));
        found.truncate(FOUND);
        Ok(found.into_iter().map(listing).collect())
    }
}

impl Aur {
    /// Keeps what it said of packages, so that they are known to be from it. `adds` leaves the others.
    pub fn remember(&self, infos: Vec<Info>, adds: bool) -> Result<(), Error> {
        let mut known = if adds { self.known() } else { BTreeMap::new() };
        known.extend(infos.into_iter().map(|info| (info.name.clone(), info)));
        let text = serde_json::to_vec(&known.values().collect::<Vec<_>>());
        let text = text.map_err(|error| Error::failed("dwerg-store", error))?;
        environment::write(&self.file(), &text).map_err(|error| Error::failed("dwerg-store", error))
    }
}

fn architectures<'a>(text: &'a str, base: &str, name: &str) -> Vec<&'a str> {
    let (mut common, mut own) = (Vec::new(), Vec::new());
    let mut recipe = None;
    let mut package = None;
    for line in text.lines() {
        let Some((key, value)) = line.trim().split_once('=') else { continue };
        let value = value.trim();
        match key.trim() {
            "pkgbase" => recipe = Some(value),
            "pkgname" if package == Some(name) => break,
            "pkgname" => package = Some(value),
            "arch" if package.is_none() => common.push(value),
            "arch" if package == Some(name) => own.push(value),
            _ => {}
        }
    }
    if recipe != Some(base) || package != Some(name) {
        return Vec::new();
    }
    if own.is_empty() { common } else { own }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_support_of_a_split_recipe() {
        let text = "pkgbase = tools\n\tarch = x86_64\n\tarch = aarch64\npkgname = editor\npkgname = player\n\tarch = x86_64\npkgname = docs\n arch = any\n";
        assert_eq!(architectures(text, "tools", "editor"), ["x86_64", "aarch64"]);
        assert_eq!(architectures(text, "tools", "player"), ["x86_64"]);
        assert_eq!(architectures(text, "tools", "docs"), ["any"]);
        assert!(architectures(text, "tools", "missing").is_empty());
        assert!(architectures(text, "other", "player").is_empty());
        assert!(architectures("pkgbase = a\npkgname = a\n", "a", "a").is_empty());
    }
}
