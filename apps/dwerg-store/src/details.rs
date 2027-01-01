use dwerg_store::{
    App as Entry, Block, EngineKind, Error, Kind, Offer, OfferId, Permission, Reach, Release, Removal, SourceId,
    StoreList, Support, Update,
};
use nd::prelude::*;
use std::collections::HashMap;

use crate::{Change, View, layout::*, transaction::Notice};

fn size_of(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{} kB", bytes.div_ceil(1000))
    }
}

fn source(app: &Entry, offer: &Offer) -> String {
    let mut name = offer.source_name.clone();
    if app.offers.iter().any(|other| other.id != offer.id && other.id.source == offer.id.source) {
        name.push_str(", ");
        name.push_str(offer.id.name());
    }
    if let Some(installation) = offer.installation {
        name.push_str(match installation {
            Reach::User => " (user)",
            Reach::Machine => " (system)",
        });
    }
    if let Some(repo) = &offer.repository {
        name.push_str(&format!(" / {repo}"));
    }
    if let Some(version) = &offer.version {
        name.push_str(&format!("  ·  {version}"));
    }
    name
}

pub(crate) fn processor_text(support: &Support, source: &SourceId) -> Option<&'static str> {
    Some(match support {
        Support::Native | Support::Unspecified => return None,
        Support::Arm => "Runs natively on ARM.",
        Support::AppleSilicon => "Runs natively on Apple silicon.",
        Support::Fex(_) => "x86 only. Runs through FEX.",
        Support::MissingFex => "x86 only. FEX isn’t set up on this computer.",
        Support::MissingRoot => "x86 only. FEX needs an x86 system image.",
        Support::MissingGraphics => "x86 only. The Flatpak graphics extension for FEX is missing.",
        Support::MissingRuntime => "x86 only. The required Flatpak runtime is unavailable.",
        Support::MissingPages => "x86 only. FEX needs 4 KB memory pages.",
        Support::X86Only if *source == SourceId::Aur => "x86 only. Can’t build on this computer.",
        Support::X86Only => "x86 only. Can’t run on this computer.",
        Support::ArmOnly => "ARM only. Can’t run on this computer.",
        Support::Unsupported if *source == SourceId::Aur => "Can’t build on this computer.",
        Support::Unsupported => "Can’t run on this computer.",
        Support::Unknown => "Processor support unknown.",
    })
}

#[derive(Default)]
pub(crate) struct Details {
    pub(crate) access: HashMap<OfferId, Option<Vec<Permission>>>,
    pub(crate) enlarged: bool,
    pub(crate) header_size: Option<nd::core::Size>,
    pub(crate) pictures: ShelfHandle,
    failed_pictures: Vec<usize>,
    developer: ShelfHandle,
    similar: ShelfHandle,
    expanded: bool,
    older: bool,
}

fn date(stamp: i64) -> Option<String> {
    chrono::DateTime::from_timestamp(stamp, 0).map(|d| d.format("%-d %b %Y").to_string())
}

fn license_name(raw: &str) -> &'static str {
    if matches!(raw, "LicenseRef-proprietary" | "LicenseRef-Proprietary" | "Proprietary" | "proprietary") {
        return "Proprietary";
    }
    let free =
        |req: &spdx::LicenseReq| req.license.id().is_some_and(|id| id.is_fsf_free_libre() || id.is_osi_approved());
    let expression = raw.replace(" and ", " AND ").replace(" or ", " OR ");
    if expression.split(" AND ").all(|term| {
        matches!(term, "CC-BY" | "CC-BY-SA")
            || spdx::Expression::parse_mode(term, spdx::ParseMode::LAX).is_ok_and(|expr| expr.evaluate(free))
    }) {
        "Free software"
    } else {
        "Licence"
    }
}

fn facts(app: &Entry, offer: &Offer, processor: Option<&'static str>, width: f32, cx: &App) -> Option<Div> {
    let last = offer.aur.as_ref().and_then(|a| a.modified).or_else(|| app.releases.first()?.date);
    let mut tiles = Vec::new();
    let mut add = |glyph, title: &'static str, value: Option<String>| {
        if let Some(value) = value {
            let caption = h_flex()
                .items_center()
                .gap(px(6.))
                .child(icon(glyph, 16.).text_color(cx.theme().text.secondary))
                .child(note(title, cx));
            tiles.push(
                surface_box(cx)
                    .min_w_0()
                    .p(px(14.))
                    .gap(px(7.))
                    .child(caption)
                    .child(text(value).font_weight(FontWeight::SEMIBOLD).w_full()),
            );
        }
    };
    add(Icon::Download, "Download", offer.download_size.map(size_of));
    add(Icon::Disc3, "On disk", offer.installed_size.map(size_of));
    if let Some(license) = &app.license {
        if license_name(license) == "Proprietary" {
            add(Icon::FileText, "Licence", Some("Proprietary".into()));
        } else {
            add(Icon::FileText, license_name(license), Some(license.clone()));
        }
    }
    add(Icon::User, "Age rating", app.age.map(|age| format!("{age}+")));
    add(Icon::Clock, "Last updated", last.and_then(date));
    add(Icon::Settings, "Processor", processor.map(str::to_owned));
    add(Icon::ThumbsUp, "AUR votes", offer.aur.as_ref().map(|a| a.votes.to_string()));
    if tiles.is_empty() {
        return None;
    }
    let columns = ((width + 12.) / 165.).floor().max(1.) as usize;
    let columns = columns.min(tiles.len());
    let tile = (width - 12. * (columns - 1) as f32) / columns as f32;
    let last = tiles.len() - 1;
    Some(
        div().flex().flex_row().w_full().flex_wrap().gap(px(12.)).children(
            tiles
                .into_iter()
                .enumerate()
                .map(|(i, t)| t.w(px(if i == last && i % columns == 0 { width } else { tile.floor() }))),
        ),
    )
}

fn permission(item: &Permission) -> (Icon, String) {
    use Permission::*;
    let (symbol, line) = match item {
        Network => (Icon::Globe, "Connect to the internet and your local network"),
        Audio => (Icon::MicVocal, "Play audio and record from your microphone"),
        X11 => (Icon::Eye, "See and control other X11 windows"),
        Graphics => (Icon::Image, "Use your graphics processor"),
        Devices => (Icon::Settings, "Use all devices connected to this computer"),
        Input => (Icon::Hand, "Read input from devices such as your keyboard"),
        Printing => (Icon::FileText, "Send documents to printers"),
        Ssh => (Icon::Share, "Use your SSH keys to sign in to other computers"),
        Gpg => (Icon::FileText, "Ask GnuPG to sign or decrypt data"),
        SmartCards => (Icon::Settings, "Use smart card readers"),
        Kvm => (Icon::Settings, "Run virtual machines"),
        Usb => (Icon::Settings, "Connect directly to USB devices"),
        Bluetooth => (Icon::Share, "Connect to Bluetooth devices"),
        HostCommands => (Icon::Settings, "Run commands outside the sandbox"),
        Service { system, name, own } => {
            let service = if *system { "system service" } else { "session service" };
            let verb = if *own { "Register as" } else { "Talk to" };
            return (Icon::Share, format!("{verb} the {service} {name}"));
        }
        SessionBus => (Icon::Share, "Talk to all services in your session and run commands outside the sandbox"),
        SystemBus => (Icon::Settings, "Talk directly to system services"),
        Other(name) => return (Icon::Settings, format!("Other access: {name}")),
        Files { location, read_only } => {
            let (folder, child) = location.split_once('/').unwrap_or((location, ""));
            let place = match folder {
                "host" => "files across this computer",
                "home" => "files in your home folder",
                "host-os" => "operating system files",
                "host-etc" => "system settings files",
                "xdg-documents" => "your Documents folder",
                "xdg-download" => "your Downloads folder",
                "xdg-pictures" => "your Pictures folder",
                "xdg-videos" => "your Videos folder",
                "xdg-music" => "your Music folder",
                "xdg-desktop" => "your Desktop folder",
                "xdg-run" if child == "pipewire-0" => "the PipeWire media connection",
                "xdg-run" => "your session files",
                "xdg-state" => "your saved app state",
                "~" => "your home folder",
                "xdg-public-share" => "your Public folder",
                "xdg-templates" => "your Templates folder",
                "xdg-config" => "your app settings",
                "xdg-cache" => "your app caches",
                "xdg-data" => "your app data",
                _ => location.as_str(),
            };
            let verb = if *read_only { "Read" } else { "Read and change" };
            let detail = if child.is_empty() || place == location || location == "xdg-run/pipewire-0" {
                format!("{verb} {place}")
            } else {
                format!("{verb} {child} in {place}")
            };
            return (Icon::Folder, detail);
        }
    };
    (symbol, line.to_owned())
}

fn links(app: &Entry, scale: f32) -> Option<Div> {
    let destinations = app
        .links
        .iter()
        .enumerate()
        .filter_map(|(i, item)| {
            let title = match item.kind.as_str() {
                "homepage" => "Website",
                "vcs-browser" | "vcs_browser" => "Source code",
                "bugtracker" => "Report an issue",
                "donation" => "Donate",
                "help" => "Help",
                _ => return None,
            };
            Some(link(format!("link-{i}"), title).url(item.url.clone()).focusable())
        })
        .collect::<Vec<_>>();
    let room = nd_adwaita::ring::focus_room(nd_adwaita::Grid::new(scale));
    (!destinations.is_empty()).then(|| h_flex().ml(-room).w_full().flex_wrap().gap(px(16.)).children(destinations))
}

fn release(info: &Release, cx: &App) -> Div {
    let title = h_flex()
        .items_center()
        .flex_wrap()
        .gap(px(10.))
        .child(text(info.version.clone()).font_weight(FontWeight::SEMIBOLD))
        .children(info.date.and_then(date).map(|day| note(day, cx)));
    v_flex().w_full().gap(px(8.)).child(title).child(paragraphs(&info.notes))
}

pub(crate) fn slide_width(width: f32, count: usize, enlarged: bool) -> (f32, f32, f32) {
    let peek = if enlarged || count <= 1 {
        0.
    } else if width < 600. {
        0.12
    } else if width < 1100. {
        0.34
    } else {
        0.24
    };
    let inset = if peek == 0. { 0. } else { 7. };
    (peek, inset, width * (1. - peek) - 2. * inset)
}

impl View {
    fn refusal_reason(&self, error: &Error) -> String {
        if let Error::Unsupported(why) = error
            && self.support.iter().any(|(id, support)| {
                processor_text(support, &id.source) == Some(why)
                    || support
                        .graphics_package()
                        .is_some_and(|provider| *why == format!("Install {} before updating.", provider.name()))
            })
        {
            return why.clone();
        }
        let mut why = crate::transaction::reason(error);
        if matches!(error, Error::OldFormalSpec) {
            return why;
        }
        if !why.ends_with(['.', '!', '?']) {
            why.push('.');
        }
        if self.page != crate::Page::Updates && self.store.engine() == EngineKind::FormalSpec {
            why.push_str(" Your spec stays unchanged.");
        }
        why
    }

    fn plan(&self, offer: &Offer) -> String {
        if let Some(here) = &offer.installed {
            let scope = match here.reach {
                Reach::Machine => "on this machine",
                Reach::User => "for this user",
            };
            return match &here.version {
                Some(version) => format!("Version {version} is installed {scope}."),
                None => format!("Installed {scope}."),
            };
        }
        if self.recorded.contains(&offer.id) {
            return "Saved in the spec. Waiting for installation.".into();
        }
        if let Some(error) = self.refused.get(&offer.id) {
            return self.refusal_reason(error);
        }
        let Some(scope) = self.scopes.get(&offer.id) else {
            return "Checking availability…".into();
        };
        let reach = match scope.reach {
            Reach::User => "for this user",
            Reach::Machine => "for everyone on this machine",
        };
        let effect = match offer.id.source {
            SourceId::Flatpak(_) => format!("Installs a Flatpak {reach}."),
            SourceId::Distro => format!("Installs {reach}."),
            SourceId::Aur => format!("Builds as this user, then installs {reach}."),
        };
        let Some(entry) = &scope.entry else { return effect };
        let list = if entry.list == StoreList::User { "user" } else { "machine" };
        format!(
            "{effect} FormalSpec commits the change to the {list} list {} in {}, applies it and pushes it.",
            entry.key, entry.file
        )
    }

    fn actions(&self, app: &Entry, offer: &Offer, cx: &Context<Self>) -> Div {
        let mut line = h_flex().flex_wrap().gap(px(12.)).items_center();
        if offer.verified {
            line = line.child(
                h_flex()
                    .gap(px(4.))
                    .items_center()
                    .child(icon(Icon::CircleCheck, 16.).text_color(cx.theme().accent))
                    .child(note("Verified", cx)),
            );
        }
        if app.offers.len() == 1 {
            line = line.child(label(source(app, offer)).lines(2).min_w_0().max_w_full());
        } else {
            let choices = select("source", app.offers.iter().map(|offer| source(app, offer)))
                .tab_stop(!self.checking_removal)
                .disabled(self.checking_removal)
                .label("Source")
                .selected(app.offers.iter().position(|o| o.id == offer.id).unwrap_or_default())
                .on_change(cx.listener(|this, event: &SelectChanged, _, cx| {
                    this.details.header_size = None;
                    this.source = this.current().and_then(|app| app.offers.get(event.index)).map(|o| o.id.clone());
                    cx.notify();
                }));
            line = line.child(choices.min_w_0().max_w_full());
        }
        let busy = self.running.is_some() || self.loading || self.checking_removal || self.settings.saving;
        let name = app.name.clone();
        let mut target = offer.clone();
        let support = self.support.get(&offer.id).unwrap_or(&offer.support);
        target.support = support.clone();
        if offer.installed.is_none() && self.recorded.contains(&offer.id) {
            line = line.child(self.refresh_button(cx));
        } else if offer.installed.is_none() {
            let busy = busy || support.incompatible() || !self.scopes.contains_key(&offer.id);
            let caption = if offer.id.source == SourceId::Aur { "Review PKGBUILD" } else { "Install" };
            line = line.child(button("install", caption).accent().tab_stop(!busy).disabled(busy).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    if !busy {
                        this.begin(Change::Install(name.clone(), target.clone()), cx);
                    }
                }),
            ));
        } else {
            line = line.child(
                button("remove", if self.checking_removal { "Checking…" } else { "Remove…" })
                    .tab_stop(!busy)
                    .disabled(busy)
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.request_removal(name.clone(), target.clone(), cx);
                    })),
            );
            if offer.has_update() {
                line = line.child(
                    button("see-updates", "View updates")
                        .focusable()
                        .accent()
                        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.show(crate::Page::Updates, cx))),
                );
            }
        }
        if matches!(
            self.refused.get(&offer.id),
            Some(Error::OldFormalSpec | Error::Spec(_) | Error::Failed { .. } | Error::TimedOut(_) | Error::Offline(_))
        ) {
            line = line.child(self.refresh_button(cx));
        }
        line
    }

    pub(crate) fn request_removal(&mut self, name: String, offer: Offer, cx: &mut Context<Self>) {
        if self.checking_removal || self.loading || self.running.is_some() || self.settings.saving {
            return;
        }
        if self.store.engine() == EngineKind::Direct {
            self.removal_route(name, offer, Ok(Removal::Direct));
        } else {
            self.checking_removal = true;
            self.page_request += 1;
            let request = self.page_request;
            let (store, send) = (self.store.clone(), self.send.clone());
            std::thread::spawn(move || {
                let route = store.removal(&offer);
                let _ = send.send_blocking(crate::News::Removal(request, name, Box::new(offer), route));
            });
        }
        cx.notify();
    }

    pub(crate) fn removal_route(&mut self, name: String, offer: Offer, route: Result<Removal, Error>) {
        self.checking_removal = false;
        let body = match route {
            Ok(Removal::Direct) if self.store.engine() == EngineKind::Direct => {
                match offer.installed.as_ref().map(|i| i.reach) {
                    Some(Reach::User) => format!("Remove the {} copy for this user.", offer.source_name),
                    _ => format!("Remove the {} copy for everyone on this machine.", offer.source_name),
                }
            }
            Ok(Removal::FormalSpec) => "FormalSpec commits the removal to the spec, applies it and pushes it.".into(),
            Ok(Removal::Declared(file)) => {
                self.dismiss();
                self.notice = Some(Notice::new(
                    format!("Can’t remove {name}."),
                    format!("Edit {file}, where the app is declared. Your spec stays unchanged."),
                ));
                return;
            }
            Ok(Removal::Direct | Removal::Unmanaged) => {
                self.dismiss();
                self.notice = Some(Notice::new(
                    format!("Can’t remove {name}."),
                    "It isn’t in your apps list. Your spec stays unchanged.",
                ));
                return;
            }
            Err(error) => {
                self.dismiss();
                self.notice = Some(Notice::new(format!("Couldn’t check {name}."), crate::transaction::reason(&error)));
                self.failure = Some((Change::Remove(name, offer), error));
                return;
            }
        };
        self.confirmation = Some((name, offer, body));
    }

    pub(crate) fn confirm_removal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((name, offer, body)) = self.confirmation.take() else { return };
        let view = cx.entity();
        window.confirm(cx, format!("Remove {name}?"), Some(body.into()), "Remove", move |yes, cx| {
            cx.defer(move |cx| {
                view.update(cx, |v, cx| {
                    if yes {
                        v.begin(Change::Remove(name, offer), cx);
                    } else {
                        v.focus = Some("remove");
                        cx.notify();
                    }
                })
            });
        });
    }

    pub(crate) fn updates(&self, cx: &Context<Self>) -> AnyElement {
        let updates = dwerg_store::updates(&self.catalog);
        if self.loading {
            return status_page("Checking for updates…").icon(Icon::Clock).into_any_element();
        }
        if updates.is_empty() && !self.catalog.failed.is_empty() {
            return status_page("Couldn’t check every source").icon(Icon::Globe).into_any_element();
        }
        if updates.is_empty() {
            return status_page("Everything is up to date")
                .icon(Icon::CircleCheck)
                .child(self.refresh_button(cx))
                .into_any_element();
        }
        let (system, apps): (Vec<_>, Vec<_>) = updates.iter().partition(|u| u.together);
        let system_error = system.iter().find_map(|u| self.refused.get(&u.offer));
        let group: Vec<_> = system.iter().map(|u| u.offer.clone()).collect();
        let mut allowed: Vec<_> =
            apps.iter().filter(|u| !self.refused.contains_key(&u.offer)).map(|u| u.offer.clone()).collect();
        let actions = allowed.len() + usize::from(!group.is_empty() && system_error.is_none());
        if system_error.is_none() {
            allowed.extend_from_slice(&group);
        }
        let mut controls = h_flex().gap(px(12.));
        if actions > 1 {
            let caption = if allowed.len() == updates.len() { "Update all" } else { "Update others" };
            controls = controls.child(self.update_button("update-all", caption, allowed, cx).accent());
        }
        controls = controls.child(self.refresh_button(cx));
        let mut rows = section("Updates").child(controls);
        if self.checking {
            rows = rows.child(note("Checking availability…", cx));
        }
        if self.store.engine() == EngineKind::FormalSpec && actions > 0 {
            rows = rows.child(note("FormalSpec commits updates to the spec, applies them and pushes them.", cx));
        }
        let count = self.batches * crate::browse::BATCH;
        for update in apps.iter().take(count) {
            let Some(row) = self.update_row(update, cx) else { continue };
            rows = rows.child(surface_box(cx).p(px(16.)).child(row));
        }
        if !group.is_empty() && count > apps.len() {
            let title = text("System packages").font_weight(FontWeight::BOLD);
            let mut heading = h_flex().w_full().items_center().justify_between().flex_wrap().gap(px(8.)).child(title);
            if system_error.is_none() {
                let button = self.update_button("update-system", "Update system", group, cx);
                heading = heading.child(if actions == 1 { button.accent() } else { button });
            }
            let mut packages = surface_box(cx).p(px(16.)).gap(px(14.)).child(heading);
            if let Some(error) = system_error {
                packages = packages.child(label(self.refusal_reason(error)).wraps());
            }
            for update in system.iter().take(count - apps.len()) {
                if let Some(row) = self.update_row(update, cx) {
                    packages = packages.child(separator()).child(row);
                }
            }
            rows = rows.child(packages);
        }
        rows.when(updates.len() > count, |rows| rows.child(self.more(cx))).into_any_element()
    }

    fn update_button(
        &self,
        id: impl Into<SharedString>,
        caption: &'static str,
        offers: Vec<OfferId>,
        cx: &Context<Self>,
    ) -> Button {
        let pending = self.checking && offers.iter().any(|id| !self.support.contains_key(id));
        let busy = self.running.is_some() || pending || self.loading || self.settings.saving;
        button(id, caption).tab_stop(!busy).disabled(busy).on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if !busy {
                this.begin(Change::Update(offers.clone()), cx);
            }
        }))
    }

    fn update_row(&self, update: &Update, cx: &Context<Self>) -> Option<Div> {
        let app = self.catalog.get(&update.app)?;
        let version = match (&update.from, &update.to) {
            (Some(a), Some(b)) if a == b => "Update available".into(),
            (Some(a), Some(b)) => format!("{a} → {b}"),
            (_, Some(b)) => b.clone(),
            _ => "Update available".into(),
        };
        let mut info = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(6.))
            .child(identity(app, false, cx))
            .child(div().pl(px(58.)).child(note(version, cx)));
        if !self.refused.contains_key(&update.offer)
            && let Some(fact @ Support::Fex(_)) = self.support.get(&update.offer)
            && let Some(message) = processor_text(fact, &update.offer.source)
        {
            info = info.child(div().pl(px(58.)).child(note(message, cx)));
        }
        let mut action = None;
        if !update.together {
            if let Some(error) = self.refused.get(&update.offer) {
                info = info.child(div().pl(px(58.)).child(label(self.refusal_reason(error)).wraps()));
            } else {
                action = Some(
                    self.update_button(format!("apply-{}", update.offer), "Update", vec![update.offer.clone()], cx)
                        .tooltip(format!("Update {}", update.name)),
                );
            }
        }
        let id = update.app.clone();
        let offer = update.offer.clone();
        let open = icon_button(format!("update-{offer}"), Icon::ChevronRight)
            .focusable()
            .tooltip(format!("View {}", update.name))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.show(crate::Page::App(id.clone()), cx);
                this.source = Some(offer.clone());
            }));
        Some(h_flex().items_center().gap(px(12.)).child(info).children(action).child(open))
    }
}

impl View {
    fn screenshots<'a>(&self, app: &'a Entry) -> Vec<(usize, &'a dwerg_store::Screenshot)> {
        app.screenshots
            .iter()
            .enumerate()
            .filter(|(index, shot)| !shot.images.is_empty() && !self.details.failed_pictures.contains(index))
            .collect()
    }

    fn gallery(
        &self,
        app: &Entry,
        width: f32,
        height: f32,
        margin: f32,
        scale: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let shots = self.screenshots(app);
        let count = shots.len();
        let current = self.details.pictures.current_page().min(count.checked_sub(1)?);
        let enlarged = self.details.enlarged;
        let (peek, inset, side) = slide_width(width, count, enlarged);
        let caption = shots[current].1.caption.clone();
        let aspect = shots
            .iter()
            .filter_map(|(_, s)| s.images.first())
            .filter(|img| img.width != 0 && img.height != 0)
            .map(|img| img.width as f32 / img.height as f32)
            .reduce(f32::max)
            .unwrap_or(16. / 9.);
        let h = if enlarged {
            height
        } else if aspect < 1. {
            (side / aspect).min(height).min(360.)
        } else {
            (side / aspect).min(height)
        };
        let single_portrait = !enlarged && count == 1 && aspect < 1.;
        let slides = shots.into_iter().enumerate().map(|(i, (index, shot))| {
            let image = if i.abs_diff(current) <= 1 {
                picture_at(shot, &app.name, side, h, scale).map(|image| {
                    let app_id = app.id.clone();
                    image.id(format!("shot-{index}")).on_error(cx.listener(
                        move |this, _: &nd::components::ImageFailed, _, cx| {
                            if this.current().is_none_or(|app| app.id != app_id)
                                || this.details.failed_pictures.contains(&index)
                            {
                                return;
                            }
                            this.details.failed_pictures.push(index);
                            let left = this.current().map_or(0, |app| this.screenshots(app).len());
                            if left == 0 {
                                this.details.enlarged = false;
                                this.focus = None;
                            } else {
                                let page = this.details.pictures.current_page();
                                this.details
                                    .pictures
                                    .scroll_to_item(page.saturating_sub(usize::from(i < page)).min(left - 1));
                            }
                            cx.notify();
                        },
                    ))
                })
            } else {
                None
            };
            let frame = h_flex()
                .relative()
                .w_full()
                .when(single_portrait, |f| f.w(px(h * aspect)))
                .h(px(h))
                .items_center()
                .justify_center()
                .children(image);
            let frame = if enlarged {
                frame
            } else {
                let open = move |this: &mut Self, cx: &mut Context<Self>| {
                    this.details.enlarged = true;
                    this.details.pictures.scroll_to_item(i);
                    this.focus = Some(if count > 1 { "viewer" } else { "close-picture" });
                    cx.notify();
                };
                if i == current {
                    frame.child(
                        button(format!("picture-{i}"), "")
                            .borderless()
                            .tooltip(format!("Enlarge picture {}", i + 1))
                            .absolute()
                            .inset_0()
                            .size_full()
                            .focusable()
                            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| open(this, cx))),
                    )
                } else {
                    frame.on_tap(cx.listener(move |this, _: &TapEvent, _, cx| open(this, cx)))
                }
            };
            v_flex().size_full().px(px(inset)).child(frame)
        });
        let track = carousel(if enlarged { "viewer" } else { "screenshots" }, &self.details.pictures)
            .label(format!("{} screenshots", app.name))
            .bleed(margin)
            .peek(peek)
            .height(h)
            .children(slides);
        Some(
            v_flex()
                .w_full()
                .flex_none()
                .items_center()
                .child(track)
                .children(caption.map(|line| label(line).secondary().lines(1).w_full().text_center())),
        )
    }

    pub(crate) fn viewer(&self, app: &Entry, width: f32, height: f32, scale: f32, cx: &Context<Self>) -> Div {
        v_flex()
            .w_full()
            .flex_1()
            .min_h_0()
            .p(px(16.))
            .gap(px(12.))
            .items_center()
            .justify_center()
            .role(nd::native::Role::Dialog, format!("{} screenshots", app.name))
            .focus_scope(nd::dispatch::FocusScope { trap: true, dismiss_on_escape: false })
            .children(self.gallery(app, width - 32., (height - 210.).max(100.), 16., scale, cx))
            .child(
                button("close-picture", "Close")
                    .focusable()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.close_picture(cx))),
            )
    }

    pub(crate) fn close_picture(&mut self, cx: &mut Context<Self>) {
        self.details.enlarged = false;
        self.focus = Some(if self.current().is_some_and(|app| self.screenshots(app).len() == 1) {
            "picture-0"
        } else {
            "screenshots"
        });
        cx.notify();
    }

    fn header_for_app(&self, app: &Entry, offer: Option<&Offer>, layout: Layout, cx: &Context<Self>) -> Div {
        let words = v_flex()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(text(app.name.clone()).font_weight(FontWeight::BOLD).text_size(px(26.)).w_full())
            .children(app.developer.as_ref().map(|name| text(name.clone()).font_weight(FontWeight::MEDIUM)))
            .when(!app.summary.is_empty(), |d| d.child(note(app.summary.clone(), cx)));
        let identity = h_flex()
            .items_center()
            .gap(px(16.))
            .child(artwork(app, if layout.narrow { 64 } else { 88 }, cx))
            .child(words);
        let Some(offer) = offer else { return identity.w_full() };
        let actions = self.actions(app, offer, cx);
        let line = if layout.width < 820. {
            v_flex().gap(px(14.)).child(identity.w_full()).child(actions.w_full())
        } else {
            h_flex().gap(px(20.)).items_center().child(identity.flex_1().min_w_0()).child(actions.max_w(relative(0.55)))
        };
        let mut actions = v_flex().id("app-header").gap(px(12.)).w_full().child(line.w_full());
        if let Some(size) = self.details.header_size.filter(|size| (size.width - layout.width).abs() < 1.) {
            actions = actions.min_h(px(size.height));
        }
        let support = self.support.get(&offer.id).unwrap_or(&offer.support);
        let missing = support.graphics_package().filter(|_| self.refused.contains_key(&offer.id));
        if let Some(id) = missing
            && let Some((entry, _)) = self.catalog.with_offer(&id)
        {
            let page = crate::Page::App(entry.id.clone());
            actions = actions.child(h_flex().child(
                button("view-graphics", format!("View {}", id.name())).focusable().on_click(cx.listener(
                    move |this, _: &ClickEvent, _, cx| {
                        this.show(page.clone(), cx);
                        this.source = Some(id.clone());
                    },
                )),
            ));
        }
        if !support.incompatible() || offer.installed.is_some() {
            actions = actions.child(label(self.plan(offer)).wraps().secondary().w_full());
        }
        if let Support::Fex(plan) = support
            && self.scopes.contains_key(&offer.id)
        {
            let mut extras = plan
                .graphics
                .iter()
                .chain(&plan.dependencies)
                .chain(&plan.runtime)
                .chain(&plan.extensions)
                .chain(&plan.locales);
            if let Some(bytes) =
                offer.download_size.and_then(|app| extras.try_fold(app, |sum, item| sum.checked_add(item.size?)))
            {
                let total = bytes.div_ceil(1_000_000);
                actions = actions.child(note(format!("Total download · up to {total} MB"), cx));
            }
            for item in plan.graphics.iter().chain(&plan.dependencies) {
                let size = item.size.map_or_else(String::new, |bytes| format!(" ({})", size_of(bytes)));
                actions = actions.child(note(format!("Graphics for everyone · {}{size}", item.name), cx));
            }
            if let Some(item) = &plan.runtime {
                let size = item.size.map_or_else(String::new, |bytes| format!(" (up to {})", size_of(bytes)));
                actions = actions.child(note(format!("Flatpak runtime · {}{size}", item.name), cx));
            }
            for item in plan.extensions.iter().chain(&plan.locales) {
                let (id, branch) = item.name.split_once("/x86_64/").unwrap_or((&item.name, ""));
                let label = match id {
                    "org.freedesktop.Platform.GL.default" => "Default graphics",
                    "org.freedesktop.Platform.codecs-extra" => "Extra codecs",
                    "org.freedesktop.Platform.Locale" | "org.gnome.Platform.Locale" | "org.kde.Platform.Locale" => {
                        "Languages"
                    }
                    _ => id,
                };
                let limit = if plan.locales.contains(item) { "up to " } else { "" };
                let size = item.size.map_or_else(String::new, |bytes| format!(" ({limit}{})", size_of(bytes)));
                actions = actions.child(note(format!("{label} {branch}{size}"), cx));
            }
        }
        actions
    }

    fn information(
        &self,
        app: &Entry,
        offer: Option<&Offer>,
        layout: Layout,
        scale: f32,
        cx: &Context<Self>,
    ) -> Option<Div> {
        let mut main = v_flex().gap(px(24.)).min_w_0();
        let mut aside = v_flex().gap(px(24.)).min_w_0();
        let mut has_aside = false;
        if !app.description.is_empty() {
            let mut about = section("About");
            let first = &app.description[0];
            let length: usize = app
                .description
                .iter()
                .map(|block| match block {
                    Block::Paragraph(line) => line.chars().count(),
                    Block::List { items, .. } => items.iter().map(|item| item.chars().count()).sum(),
                })
                .sum();
            let fold = app.description.len() > 2 || length > 380;
            if fold && !self.details.expanded {
                about = about.child(match first {
                    Block::Paragraph(line) => label(line.clone()).lines(5).w_full().max_w(px(620.)).into_any_element(),
                    Block::List { items, .. } => label(items.join(" · ")).lines(5).into_any_element(),
                });
            } else {
                about = about.child(paragraphs(&app.description));
            }
            if fold {
                about = about.child(
                    h_flex().child(
                        button("more-description", if self.details.expanded { "Show less" } else { "Read more" })
                            .focusable()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.details.expanded = !this.details.expanded;
                                cx.notify();
                            })),
                    ),
                );
            }
            main = main.child(about);
        }
        if let Some((latest, rest)) = app.releases.split_first() {
            let mut releases = section("What’s new").child(release(latest, cx));
            if !rest.is_empty() {
                let title = if self.details.older { "Hide older releases" } else { "Older releases" };
                releases = releases.child(
                    h_flex().child(
                        button("older-releases", title)
                            .icon(if self.details.older { Icon::ChevronUp } else { Icon::ChevronDown })
                            .focusable()
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                                this.details.older = !this.details.older;
                                cx.notify();
                            })),
                    ),
                );
                if self.details.older {
                    releases = releases.children(rest.iter().map(|info| release(info, cx)));
                }
            }
            aside = aside.child(releases);
            has_aside = true;
        }
        let links = links(app, scale);
        let has_main = !app.description.is_empty() || links.is_some();
        if let Some(links) = links {
            main = main.child(links);
        }
        let copy = match (has_main, has_aside) {
            (false, false) => None,
            (true, false) => Some(main.w_full()),
            (false, true) => Some(aside.w_full()),
            (true, true) if layout.width >= 880. => {
                Some(h_flex().items_start().gap(px(40.)).w_full().child(main.flex_1()).child(aside.flex_1()))
            }
            _ => Some(main.w_full().child(aside.w_full())),
        };
        let Some(access) = offer.and_then(|o| self.details.access.get(&o.id)) else { return copy };
        let message = match access {
            None => Some("Couldn’t read this Flatpak’s permissions."),
            Some(items) if items.is_empty() => Some("No extra permissions listed."),
            _ => None,
        };
        let columns = layout.width >= 880. && access.as_ref().is_some_and(|items| items.len() > 1);
        let rows = access.iter().flatten().map(permission).map(|(symbol, line)| {
            h_flex()
                .w_full()
                .when(columns, |row| row.w(px(((layout.width - 36. - 16.) / 2.).floor())))
                .gap(px(12.))
                .items_center()
                .child(icon(symbol, 18.))
                .child(label(line).wraps().flex_1().min_w_0())
        });
        let permissions = section("Flatpak permissions").child(
            surface_box(cx)
                .p(px(18.))
                .flex_row()
                .flex_wrap()
                .gap(px(16.))
                .children(message.map(|line| label(line).wraps()))
                .children(rows),
        );
        Some(v_flex().w_full().gap(px(24.)).children(copy).child(permissions))
    }

    fn related(&self, app: &Entry, developer: bool, margin: f32, cx: &Context<Self>) -> Option<Div> {
        let (heading, handle, key) = if developer {
            (format!("More from {}", app.developer.as_ref()?), &self.details.developer, "developer")
        } else {
            ("Similar apps".into(), &self.details.similar, "similar")
        };
        let mut apps = self
            .catalog
            .apps()
            .iter()
            .filter_map(|other| {
                if other.id == app.id
                    || other.kind != Kind::Desktop
                    || !other.offers.iter().any(|o| !o.support.incompatible())
                {
                    return None;
                }
                let same = app.developer.is_some() && app.developer == other.developer;
                if same != developer {
                    return None;
                }
                let shared = app
                    .categories
                    .iter()
                    .filter(|category| {
                        !matches!(category.as_str(), "GTK" | "Qt" | "GNOME" | "KDE")
                            && other.categories.contains(category)
                    })
                    .count();
                (developer || shared > 0).then_some((shared, other))
            })
            .collect::<Vec<_>>();
        if apps.is_empty() {
            return None;
        }
        apps.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        let cards = apps.into_iter().take(10).map(|(_, other)| {
            let id = other.id.clone();
            surface_box(cx)
                .relative()
                .w(px(224.))
                .h(px(124.))
                .p(px(14.))
                .gap(px(8.))
                .child(
                    h_flex()
                        .gap(px(12.))
                        .items_center()
                        .child(artwork(other, 44, cx))
                        .child(label(other.name.clone()).text_style(TextStyle::Headline).lines(2).flex_1()),
                )
                .child(label(other.summary.clone()).secondary().lines(2))
                .child(
                    button(format!("{key}-{id}"), "")
                        .borderless()
                        .tooltip(format!("View {}", other.name))
                        .absolute()
                        .inset_0()
                        .size_full()
                        .focusable()
                        .on_click(
                            cx.listener(move |this, _: &ClickEvent, _, cx| this.show(crate::Page::App(id.clone()), cx)),
                        ),
                )
        });
        Some(
            section(heading.clone()).child(
                shelf(key, handle).bleed(margin).label(heading).gap(px(12.)).h(px(132.)).py(px(4.)).children(cards),
            ),
        )
    }

    pub(crate) fn selected_offer<'a>(&self, app: &'a Entry) -> Option<&'a Offer> {
        self.source
            .as_ref()
            .and_then(|id| app.offers.iter().find(|o| &o.id == id))
            .or_else(|| app.offers.iter().find(|o| o.installed.is_some() || self.recorded.contains(&o.id)))
            .or_else(|| app.offers.first())
    }

    pub(crate) fn details(&self, app: &Entry, layout: Layout, scale: f32, cx: &Context<Self>) -> AnyElement {
        let chosen = self.selected_offer(app);
        v_flex()
            .gap(px(20.))
            .w_full()
            .child(self.header_for_app(app, chosen, layout, cx))
            .children(self.gallery(app, layout.width, 560., layout.margin, scale, cx))
            .children(chosen.and_then(|offer| {
                let support = self.support.get(&offer.id).unwrap_or(&offer.support);
                let pending = self.checking && !self.support.contains_key(&offer.id);
                let installed_recipe = offer.id.source == SourceId::Aur && offer.installed.is_some();
                let processor = if (pending && matches!(support, Support::Unknown | Support::Fex(_)))
                    || (installed_recipe && matches!(support, Support::X86Only | Support::Unsupported))
                {
                    None
                } else if support.graphics_package().is_some() && self.refused.contains_key(&offer.id) {
                    processor_text(&Support::MissingGraphics, &offer.id.source)
                } else {
                    processor_text(support, &offer.id.source)
                };
                facts(app, offer, processor, layout.width, cx)
            }))
            .children(self.information(app, chosen, layout, scale, cx))
            .children(self.related(app, true, layout.margin, cx))
            .children(self.related(app, false, layout.margin, cx))
            .into_any_element()
    }
}
