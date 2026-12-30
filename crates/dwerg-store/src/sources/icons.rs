use std::{fs, path::Path};

use crate::{App, Environment, Icon, Kind, Offer, Reach, SourceId};

use super::{alpm, flatpak};

pub(crate) fn installed(app: &mut App, machine: &Environment) {
    if app.icon.is_some() {
        return;
    }
    for offer in app.offers.iter().filter(|o| o.installed.is_some()) {
        match &offer.id.source {
            SourceId::Flatpak(remote) => {
                if app.kind == Kind::Desktop {
                    app.icon = export(machine, remote.reach, offer);
                }
            }
            SourceId::Distro | SourceId::Aur => {
                if let Some((name, icon)) = desktop(machine, offer) {
                    if app.kind == Kind::Package {
                        app.kind = Kind::Desktop;
                        if let Some(name) = name {
                            app.name = name;
                        }
                    }
                    app.icon = Some(icon);
                }
            }
        }
        if app.icon.is_some() {
            break;
        }
    }
}

fn export(machine: &Environment, reach: Reach, offer: &Offer) -> Option<Icon> {
    let root = match reach {
        Reach::User => machine.data.join("flatpak"),
        Reach::Machine => machine.system("var/lib/flatpak"),
    };
    let id = offer.id.name();
    if !flatpak::is_whole(&offer.id.reference) {
        return None;
    }
    let exported = root.join("exports/share/icons/hicolor");
    let own = root.join(&offer.id.reference).join("active/files/share/app-info/icons/flatpak");
    for size in ["128x128", "256x256", "64x64", "512x512", "scalable", "48x48", "32x32"] {
        for extension in ["png", "svg"] {
            let name = format!("{id}.{extension}");
            for path in [exported.join(size).join("apps").join(&name), own.join(size).join(&name)] {
                if path.is_file() {
                    return Some(Icon::File(path));
                }
            }
        }
    }
    None
}

fn desktop(machine: &Environment, offer: &Offer) -> Option<(Option<String>, Icon)> {
    let name = offer.id.name();
    let version = offer.installed.as_ref()?.version.as_deref()?;
    if !alpm::is_name(name) || version.contains('/') {
        return None;
    }
    // The launcher often has a reverse domain name unrelated to the package name.
    let folder = machine.system(&format!("var/lib/pacman/local/{name}-{version}"));
    let files = fs::read_to_string(folder.join("files")).ok()?;
    files
        .lines()
        .filter_map(|path| path.strip_prefix("usr/share/applications/"))
        .filter(|file| file.ends_with(".desktop") && !file.contains('/'))
        .find_map(|file| {
            let text = fs::read_to_string(machine.system("usr/share/applications").join(file)).ok()?;
            let group = text
                .lines()
                .map(str::trim)
                .skip_while(|line| *line != "[Desktop Entry]")
                .skip(1)
                .take_while(|line| !line.starts_with('['));
            let field =
                |key: &str| group.clone().find_map(|line| line.strip_prefix(key)).filter(|value| !value.is_empty());
            if field("Type=") != Some("Application")
                || field("Hidden=") == Some("true")
                || field("NoDisplay=") == Some("true")
            {
                return None;
            }
            let icon = field("Icon=")?;
            let art = if Path::new(icon).is_absolute() {
                let file = machine.system(icon);
                file.is_file().then_some(Icon::File(file))?
            } else {
                Icon::Named(icon.to_owned())
            };
            Some((field("Name=").map(str::to_owned), art))
        })
}
