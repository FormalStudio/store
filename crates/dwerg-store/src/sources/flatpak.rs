//! The remotes that Flatpak has, for the whole machine and for the user. It reads their AppStream catalogs from the disk and
//! asks `flatpak` for the rest.

use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use crate::{
    App, AppId, Download, Environment, Error, FexPlan, Installed, Inventory, Kind, Listing, Offer, OfferId, OnMachine,
    Reach, RemoteId, Source, SourceId, SourceInfo, Support,
    appstream::{self, Component, Icons},
};

/// Before that a catalog that was fetched is not fetched again.
const FRESH: Duration = Duration::from_secs(12 * 60 * 60);

/// A remote in one of the two installations.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remote {
    /// What Flatpak calls it.
    pub name: String,
    /// What it calls itself.
    pub title: String,
    /// Where it is.
    pub url: String,
    /// Which installation has it.
    pub reach: Reach,
}

/// When a catalog was fetched, and what was read of it.
type Read = (std::time::SystemTime, Arc<Vec<Component>>);

/// What Flatpak itself knows of an app in a remote.
#[derive(Default)]
struct Facts {
    name: String,
    description: String,
    version: Option<String>,
    download_size: Option<u64>,
    installed_size: Option<u64>,
}

impl Remote {
    pub(crate) fn id(&self) -> RemoteId {
        RemoteId::new(&*self.name, self.reach)
    }

    /// Whether it is Flathub itself, whose word on who makes an app counts. Any remote can have its name.
    pub(crate) fn is_flathub(&self) -> bool {
        let url = url::Url::parse(&self.url);
        url.is_ok_and(|url| url.scheme() == "https" && url.host_str() == Some("dl.flathub.org") && url.port().is_none())
    }
}

/// Flatpak.
pub struct Flatpak {
    hardware: Arc<crate::processor::Hardware>,
    alpm: Arc<super::alpm::Alpm>,
    /// What was read of each catalog, as long as its file is the same.
    read: Mutex<HashMap<PathBuf, Read>>,
    troubles: Mutex<Vec<Error>>,
}

/// The option that says which installation is meant.
pub fn option(reach: Reach) -> &'static str {
    match reach {
        Reach::Machine => "--system",
        Reach::User => "--user",
    }
}

/// The remotes of both installations.
pub fn remotes(environment: &Environment) -> Result<Vec<Remote>, Error> {
    let said = match environment.ask("flatpak", &["remotes", "--columns=name,title,url,options"]) {
        Err(Error::Missing(_)) => return Ok(Vec::new()),
        said => said?,
    };
    let remotes = said.lines().filter_map(|line| {
        let mut cells = line.split('\t').map(str::trim);
        let (name, title, url, options) = (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
        let options: Vec<_> = options.split(',').collect();
        let reach = if options.contains(&"user") { Reach::User } else { Reach::Machine };
        let title = if title.is_empty() || title == "-" { name } else { title };
        let is_shown = !options.contains(&"no-enumerate") && !options.contains(&"disabled") && is_word(name);
        is_shown.then(|| Remote { name: name.into(), title: title.into(), url: url.into(), reach })
    });
    Ok(remotes.collect())
}

/// Whether this can be a name in a path, and an argument that is no option.
pub fn is_word(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._-".contains(&byte))
}

/// Whether this is a whole reference, `app/org.gnome.Boxes/x86_64/stable`.
pub fn is_whole(reference: &str) -> bool {
    let is_kind = reference.starts_with("app/") || reference.starts_with("runtime/");
    is_kind && reference.split('/').count() == 4 && reference.split('/').all(is_word)
}

impl Flatpak {
    /// That of a machine.
    pub fn new(hardware: Arc<crate::processor::Hardware>, alpm: Arc<super::alpm::Alpm>) -> Self {
        Self { hardware, alpm, read: Mutex::default(), troubles: Mutex::default() }
    }

    /// The remotes of both installations, Flathub first and the user's before the machine's.
    fn sources(&self) -> Result<Vec<Remote>, Error> {
        let mut remotes = remotes(&self.hardware.environment)?;
        remotes.sort_by_key(|remote| (remote.name != "flathub", remote.name.clone(), remote.reach));
        Ok(remotes)
    }

    /// The folder with the catalog that this remote has in its own installation.
    fn catalog(&self, remote: &Remote, arch: &str) -> Option<PathBuf> {
        let folder = match remote.reach {
            Reach::User => self.hardware.environment.data.join("flatpak"),
            Reach::Machine => self.hardware.environment.system("var/lib/flatpak"),
        };
        let folder = folder.join("appstream").join(&remote.name).join(arch).join("active");
        folder.is_dir().then_some(folder)
    }

    fn components(&self, folder: &std::path::Path) -> Result<Arc<Vec<Component>>, Error> {
        // Reading what is not packed is faster, where Flatpak has left it.
        let file = Some(folder.join("appstream.xml")).filter(|file| file.is_file());
        let file = file.unwrap_or_else(|| folder.join("appstream.xml.gz"));
        // Each catalog that is fetched is in a folder of its own, to which `active` points.
        let place = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
        let stamp = changed(folder).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        let mut read = self.read.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, components)) = read.get(&place).filter(|(before, _)| *before == stamp) {
            return Ok(components.clone());
        }
        let icons = Icons::Sizes(folder.join("icons"));
        let components = Arc::new(appstream::read(&file, &icons, &self.hardware.environment.languages)?);
        read.insert(place, (stamp, components.clone()));
        Ok(components)
    }

    fn architectures(&self) -> impl Iterator<Item = &str> {
        let native = self.hardware.environment.arch.as_str();
        let other = match native {
            "aarch64" => Some("x86_64"),
            "x86_64" => Some("aarch64"),
            _ => None,
        };
        std::iter::once(native).chain(other)
    }

    fn facts(&self, remote: &Remote, arch: &str) -> Result<BTreeMap<String, Facts>, Error> {
        let columns = "--columns=ref,version,download-size,installed-size,name,description";
        let arguments =
            ["remote-ls", option(remote.reach), "--app", "--cached", &format!("--arch={arch}"), columns, &remote.name];
        let said = self.hardware.environment.ask("flatpak", &arguments)?;
        let facts = said.lines().filter_map(|line| {
            let mut cells = line.split('\t');
            let id = whole(cells.next()?, true)?;
            if !id.starts_with("app/") || id.split('/').nth(2) != Some(arch) {
                return None;
            }
            let version = cells.next().filter(|version| !version.is_empty()).map(str::to_owned);
            let (download_size, installed_size) = (cells.next().and_then(size), cells.next().and_then(size));
            let name = cells.next().unwrap_or_default().to_owned();
            let description = cells.next().unwrap_or_default().to_owned();
            Some((id, Facts { version, download_size, installed_size, name, description }))
        });
        Ok(facts.collect())
    }

    fn listings(&self, remote: &Remote) -> Result<Vec<Listing>, Error> {
        let mut listings = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let native = self.hardware.environment.arch.as_str();
        for arch in self.architectures() {
            let components = self.catalog(remote, arch).map(|folder| self.components(&folder)).transpose();
            let components =
                if arch == native { components? } else { components.unwrap_or_default() }.unwrap_or_default();
            let descriptions: HashMap<_, _> = components
                .iter()
                .filter_map(|component| {
                    let reference = component
                        .bundle
                        .as_deref()
                        .filter(|r| is_whole(r) && r.starts_with("app/") && r.split('/').nth(2) == Some(arch))?;
                    Some((reference, component))
                })
                .collect();
            let answer = self.facts(remote, arch);
            let missing = answer.is_err();
            let mut facts = answer.unwrap_or_default();
            if missing && arch == native {
                for reference in descriptions.keys() {
                    facts.entry((*reference).to_owned()).or_default();
                }
            }
            for (reference, fact) in facts {
                let mut parts = reference.split('/');
                let (Some(id), Some(branch)) = (parts.nth(1), parts.nth(1)) else { continue };
                if !seen.insert((id.to_owned(), branch.to_owned())) {
                    continue;
                }
                let description = descriptions.get(reference.as_str());
                let (mut app, aliases) = match description {
                    Some(component) => (component.app.clone(), component.aliases.clone()),
                    None => {
                        let name = if fact.name.is_empty() || id.rsplit('.').next() == Some(fact.name.as_str()) {
                            id.to_owned()
                        } else {
                            fact.name
                        };
                        let app = App {
                            id: AppId(id.into()),
                            name,
                            summary: fact.description,
                            kind: Kind::Desktop,
                            ..App::default()
                        };
                        (app, Vec::new())
                    }
                };
                let source = SourceId::Flatpak(remote.id());
                let support = match self.hardware.support(&source, &[arch]) {
                    // Runtime and sandbox checks need the selected installation.
                    Support::Fex(_) => Support::Unknown,
                    fact => fact,
                };
                app.offers.push(Offer {
                    support,
                    id: OfferId { source, reference },
                    source_name: remote.title.clone(),
                    installation: None,
                    repository: None,
                    version: fact.version.or_else(|| app.releases.first().map(|release| release.version.clone())),
                    download_size: fact.download_size,
                    installed_size: fact.installed_size,
                    installed: None,
                    aur: None,
                    verified: description.is_some_and(|component| component.verified) && remote.is_flathub(),
                });
                listings.push(Listing { app, aliases });
            }
            // Without the native summary there is no evidence that a foreign build is the only one.
            if missing {
                break;
            }
        }
        Ok(listings)
    }
}

impl Flatpak {
    /// The apps of both installations, or what they run in.
    fn on_machine(&self, is_app: bool) -> Result<Vec<OnMachine>, Error> {
        let columns = "--columns=ref,origin,installation,version,active,name,description";
        let said = match self
            .hardware
            .environment
            .ask("flatpak", &["list", if is_app { "--app" } else { "--runtime" }, columns])
        {
            Err(Error::Missing(_)) => return Ok(Vec::new()),
            said => said?,
        };
        let on = said.lines().filter_map(|line| {
            let cells: Vec<_> = line.split('\t').map(str::trim).collect();
            let [reference, origin, installation, version, commit, name, description] = cells[..] else { return None };
            let reach = match installation {
                "user" => Reach::User,
                "system" => Reach::Machine,
                // Another installation of the machine, which the store does not change.
                _ => return None,
            };
            let some = |text: &str| Some(text.to_owned()).filter(|text| !text.is_empty() && text != "-");
            Some(OnMachine {
                id: OfferId {
                    source: SourceId::Flatpak(RemoteId::new(origin, reach)),
                    reference: whole(reference, is_app)?,
                },
                installed: Installed {
                    version: some(version),
                    commit: some(commit),
                    needed: !is_app,
                    reach,
                    update: false,
                },
                newer: None,
                name: name.into(),
                summary: description.into(),
                kind: if is_app { Kind::Desktop } else { Kind::Other },
            })
        });
        Ok(on.collect())
    }
}

/// Whether it is something that apps run in.
fn is_runtime(on: &OnMachine) -> bool {
    on.id.reference.starts_with("runtime/")
}

/// When the catalog in a folder was fetched. Its files say 1970.
fn changed(folder: &std::path::Path) -> Option<std::time::SystemTime> {
    let folder = folder.canonicalize().ok()?;
    folder.metadata().ok()?.modified().ok()
}

/// Bytes, of `1.5 GB` with a space that does not break.
fn size(text: &str) -> Option<u64> {
    let (number, unit) = text.trim().split_once([' ', '\u{a0}'])?;
    let factor = match unit {
        "bytes" => 1.,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    Some((number.parse::<f64>().ok()? * factor) as u64)
}

/// The whole reference: its kind, its id, its architecture and its branch. Some lists of Flatpak leave out the kind.
fn whole(reference: &str, is_app: bool) -> Option<String> {
    let whole = match reference.split('/').count() {
        3 => format!("{}/{reference}", if is_app { "app" } else { "runtime" }),
        _ => reference.to_owned(),
    };
    is_whole(&whole).then_some(whole)
}

/// Access a Flatpak asks for in its Context section.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    /// Internet and local network.
    Network,
    /// PulseAudio playback and recording.
    Audio,
    /// The X display, including other clients.
    X11,
    /// All devices visible to the user.
    Devices,
    /// Direct rendering devices.
    Graphics,
    /// Input devices.
    Input,
    /// Printing through CUPS.
    Printing,
    /// Unfiltered session bus.
    SessionBus,
    /// Unfiltered system bus.
    SystemBus,
    /// A filesystem grant, including the read-only restriction.
    Files {
        /// Flatpak's location name.
        location: String,
        /// Whether writes are forbidden.
        read_only: bool,
    },
}

fn permissions(metadata: String) -> Vec<Permission> {
    use Permission::*;
    let mut ini = configparser::ini::Ini::new_cs();
    ini.set_comment_symbols(&['#']);
    if ini.read(metadata).is_err() {
        return Vec::new();
    }
    let field = |key| ini.get("Context", key).unwrap_or_default();
    let mut access = Vec::new();
    for (column, entries) in [
        ("shared", vec![("network", Network)]),
        (
            "sockets",
            vec![
                ("pulseaudio", Audio),
                ("x11", X11),
                ("fallback-x11", X11),
                ("cups", Printing),
                ("session-bus", SessionBus),
                ("system-bus", SystemBus),
            ],
        ),
        ("devices", vec![("all", Devices), ("dri", Graphics), ("input", Input)]),
    ] {
        let grants = field(column);
        for (key, permission) in entries {
            if grants.split(';').any(|item| item == key) && !access.contains(&permission) {
                access.push(permission);
            }
        }
    }
    for grant in field("filesystems").split(';').filter(|s| !s.is_empty() && !s.starts_with('!')) {
        let (location, mode) = grant.rsplit_once(':').unwrap_or((grant, "rw"));
        access.push(Files { location: location.to_owned(), read_only: mode == "ro" });
    }
    access
}

fn graphics_branches(metadata: &str) -> Vec<&str> {
    let section = metadata.lines().skip_while(|line| line.trim() != "[Extension org.freedesktop.Platform.GL]").skip(1);
    section
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.split_once('='))
        .find(|(key, _)| key.trim() == "versions")
        .map_or_else(Vec::new, |(_, value)| value.trim().split(';').collect())
}

impl Flatpak {
    fn plan(&self, offer: &Offer, remote: &RemoteId, reach: Reach) -> Result<FexPlan, Support> {
        let env = &self.hardware.environment;
        let provider = self.hardware.graphics()?;
        let installation = option(reach);
        let ask = |args: &[&str]| env.ask("flatpak", args).map_err(|_| Support::MissingRuntime);
        let runtime = ask(&["remote-info", installation, "--show-runtime", &remote.name, &offer.id.reference])?;
        let reference = whole(runtime.trim(), false)
            .filter(|r| r.starts_with("runtime/") && r.split('/').nth(2) == Some("x86_64"))
            .ok_or(Support::MissingRuntime)?;
        let installed = ask(&["list", "--runtime", "--arch=x86_64", "--columns=ref,installation"])?;
        let has = |name: &str| {
            installed.lines().any(|line| {
                let Some((id, scope)) = line.split_once('\t') else { return false };
                (scope == "system" || (reach == Reach::User && scope == "user"))
                    && whole(id, false).as_deref() == Some(name)
            })
        };
        let mut plan = FexPlan::default();
        if !has(&reference) {
            let sizes = ask(&[
                "remote-ls",
                installation,
                "--cached",
                "--runtime",
                "--arch=x86_64",
                "--columns=ref,download-size",
                &remote.name,
            ])?;
            let bytes = sizes
                .lines()
                .find_map(|line| {
                    let (id, value) = line.split_once('\t')?;
                    (id == reference).then(|| size(value))
                })
                .ok_or(Support::MissingRuntime)?;
            plan.runtime = Some(Download { name: runtime.trim().to_owned(), size: bytes });
        }
        let Some(provider) = provider else { return Ok(plan) };
        let metadata = ask(&["remote-info", installation, "--show-metadata", &remote.name, &reference])?;
        let branches = graphics_branches(&metadata);
        let branch =
            branches.iter().find(|branch| provider.branches.contains(branch)).ok_or(Support::MissingGraphics)?;
        plan.branch = Some((*branch).to_owned());
        if !has(&format!("runtime/{}/x86_64/{branch}", provider.extension)) {
            let repositories = self.alpm.repositories().map_err(|_| Support::MissingGraphics)?;
            let package = repositories.providing(provider.package).ok_or(Support::MissingGraphics)?;
            let installed = self.alpm.local().map_err(|_| Support::MissingGraphics)?;
            if !matches!(
                self.hardware.support(&SourceId::Distro, &[&package.architecture]),
                Support::Arm | Support::AppleSilicon
            ) || installed.iter().any(|p| p.satisfies(provider.package) || p.name == package.name)
            {
                return Err(Support::MissingGraphics);
            }
            plan.graphics = Some(Download { name: package.name.clone(), size: package.download_size });
            for dependency in &package.depends {
                if installed.iter().any(|p| p.satisfies(dependency)) {
                    continue;
                }
                let required = repositories.providing(dependency).ok_or(Support::MissingGraphics)?;
                plan.dependencies.push(Download { name: required.name.clone(), size: required.download_size });
            }
        }
        Ok(plan)
    }
}

impl Source for Flatpak {
    fn permissions(&self, offer: &Offer) -> Vec<Permission> {
        let SourceId::Flatpak(remote) = &offer.id.source else { return Vec::new() };
        let reference = &offer.id.reference;
        if !is_whole(reference) || !is_word(&remote.name) {
            return Vec::new();
        }
        let reach = option(remote.reach);
        let env = &self.hardware.environment;
        let metadata = if offer.installed.is_some() {
            env.ask("flatpak", &["info", reach, "--show-permissions", reference])
        } else {
            env.ask("flatpak", &["remote-info", reach, "--cached", "--show-metadata", &remote.name, reference])
        };
        metadata.map(permissions).unwrap_or_default()
    }

    fn support(&self, offer: &Offer, reach: Reach) -> Support {
        let SourceId::Flatpak(remote) = &offer.id.source else { return Support::Unknown };
        if !is_whole(&offer.id.reference) {
            return Support::Unknown;
        }
        let arch = offer.id.reference.split('/').nth(2).unwrap_or_default();
        if offer.support == Support::Unknown && offer.installed.is_none() && arch == self.hardware.environment.arch {
            // A search hit from FormalSpec can lack a reference from the remote.
            return Support::Unknown;
        }
        match self.hardware.support(&offer.id.source, &[arch]) {
            Support::Fex(_) => {
                self.plan(offer, remote, reach).map_or_else(|reason| reason, |plan| Support::Fex(Box::new(plan)))
            }
            fact => fact,
        }
    }

    fn info(&self) -> Vec<SourceInfo> {
        let remotes = self.sources().unwrap_or_default().into_iter();
        remotes.map(|it| SourceInfo { id: SourceId::Flatpak(it.id()), name: it.title }).collect()
    }

    fn list(&self) -> Result<Vec<Listing>, Error> {
        let mut listings = Vec::new();
        let mut troubles = Vec::new();
        for remote in self.sources()? {
            match self.listings(&remote) {
                Ok(found) => listings.extend(found),
                Err(error) => troubles.push(error),
            }
        }
        *self.troubles.lock().unwrap_or_else(PoisonError::into_inner) = troubles;
        Ok(listings)
    }

    fn troubles(&self) -> Vec<Error> {
        self.troubles.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn has(&self, id: &SourceId) -> bool {
        matches!(id, SourceId::Flatpak(_))
    }

    fn installed(&self) -> Result<Vec<OnMachine>, Error> {
        self.inventory().map(|inventory| inventory.on)
    }

    fn inventory(&self) -> Result<Inventory, Error> {
        let mut machine = self.on_machine(true)?;
        let (mut doubts, mut keeps) = (Vec::new(), None);
        match self.on_machine(false) {
            Ok(runtimes) => machine.extend(runtimes),
            Err(error) => {
                doubts.push(error);
                keeps = Some(is_runtime as fn(&OnMachine) -> bool);
            }
        }
        let remotes = self.sources().unwrap_or_else(|error| {
            doubts.push(error);
            Vec::new()
        });
        // Each remote by itself: one whose list was never fetched ends the answer for all.
        for remote in remotes {
            let id = SourceId::Flatpak(remote.id());
            if !machine.iter().any(|on| on.id.source == id) {
                continue;
            }
            let columns = "--columns=ref,version";
            let arches = machine
                .iter()
                .filter(|on| on.id.source == id)
                .filter_map(|on| on.id.reference.split('/').nth(2).map(str::to_owned))
                .collect::<std::collections::BTreeSet<_>>();
            for arch in arches {
                let arguments = [
                    "remote-ls",
                    option(remote.reach),
                    "--updates",
                    "--cached",
                    &format!("--arch={arch}"),
                    columns,
                    &remote.name,
                ];
                // Without a list of it there is nothing newer in it.
                let said = self.hardware.environment.ask("flatpak", &arguments).unwrap_or_default();
                for line in said.lines() {
                    let mut cells = line.split('\t').map(str::trim);
                    let Some(reference) = cells.next() else { continue };
                    let version = cells.next().filter(|version| !version.is_empty());
                    let same = |on: &&mut OnMachine| on.id.source == id && on.id.reference == reference;
                    if let Some(on) = machine.iter_mut().find(same) {
                        on.installed.update = true;
                        on.newer = version.map(str::to_owned);
                    }
                }
            }
        }
        Ok(Inventory { on: machine, doubts, keeps })
    }

    fn refresh_catalogs(&self) -> Result<bool, Error> {
        self.refresh_lists(true)
    }

    fn refresh(&self) -> Result<(), Error> {
        self.refresh_lists(false).map(drop)
    }
}

impl Flatpak {
    fn refresh_lists(&self, startup: bool) -> Result<bool, Error> {
        let mut fetched = false;
        let mut failure = None;
        for remote in self.sources()? {
            let machine = &self.hardware.environment;
            for arch in self.architectures() {
                let native = arch == machine.arch;
                if startup && !native {
                    continue;
                }
                let age = self.catalog(&remote, arch).and_then(|folder| {
                    if !folder.join("appstream.xml").is_file() && !folder.join("appstream.xml.gz").is_file() {
                        return None;
                    }
                    // Flatpak rewrites only .timestamp when the remote has the same revision.
                    let checked = changed(&folder.with_file_name(".timestamp"));
                    changed(&folder).max(checked)?.elapsed().ok()
                });
                let arch = format!("--arch={arch}");
                if age.is_none_or(|age| age > FRESH) {
                    let arguments = ["update", "--appstream", option(remote.reach), &arch, &remote.name];
                    if let Err(error) = machine.fetch("flatpak", &arguments)
                        && native
                    {
                        failure = Some(error);
                        if startup {
                            continue;
                        }
                    }
                } else if startup {
                    continue;
                }
                fetched = true;
                // Asking without the cache flag saves the remote summary for the catalog.
                let arguments =
                    ["remote-ls", option(remote.reach), "--app", &arch, "--columns=application", &remote.name];
                let result = machine.fetch("flatpak", &arguments);
                if native {
                    failure = result.err().or(failure);
                }
            }
        }
        failure.map_or(Ok(fetched), Err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_read_as_flatpak_writes_them() {
        assert_eq!(size("685.2\u{a0}MB"), Some(685_200_000));
        assert_eq!(
            (size("1.1 GB"), size("83.6 kB"), size("12 bytes"), size("?")),
            (Some(1_100_000_000), Some(83_600), Some(12), None)
        );
    }

    #[test]
    fn flathub_is_told_by_its_address() {
        let is_flathub = |name: &str, url: &str| {
            Remote { name: name.into(), title: "Flathub".into(), url: url.into(), reach: Reach::User }.is_flathub()
        };
        assert!(
            is_flathub("flathub", "https://dl.flathub.org/repo/")
                && is_flathub("hub", "https://dl.flathub.org/beta-repo/")
        );
        for other in [
            "http://dl.flathub.org/repo/",
            "https://flathub.org/repo/",
            "https://dl.flathub.org.example.org/repo/",
            "https://dl.flathub.org@example.org/repo/",
            "https://dl.flathub.org:8443/repo/",
            "https://example.org/dl.flathub.org/",
            "file:///dl.flathub.org",
            "",
        ] {
            assert!(!is_flathub("flathub", other), "{other}");
        }
    }

    #[test]
    fn a_reference_is_whole_and_never_an_option_or_a_path() {
        assert!(is_whole("app/org.gnome.Boxes/x86_64/stable") && is_whole("runtime/org.gnome.Platform/x86_64/51"));
        for wrong in ["", "--system", "app/a//b", "app/../x/y", "app/a b/c/d", "/etc", "org.a.B", "org.a.B/x86_64/1"] {
            assert!(!is_whole(wrong), "{wrong}");
        }
        assert_eq!(whole("org.a.B/x86_64/stable", true).as_deref(), Some("app/org.a.B/x86_64/stable"));
        assert_eq!(whole("org.a.C/x86_64/1", false).as_deref(), Some("runtime/org.a.C/x86_64/1"));
        assert_eq!(whole("app/org.a.B/x86_64/beta", true).as_deref(), Some("app/org.a.B/x86_64/beta"));
        assert_eq!(whole("org.a.B", true), None);
    }
}
