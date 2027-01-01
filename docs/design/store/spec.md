# Store

Find something to install on this computer. Every app, picture and category comes from a source the
machine already has. There is no Dwerg catalogue to download. See [the decisions](../../DECISIONS.md).

## Window

```
   Search                 Explore   Installed   Updates             Settings   Close

   Featured
   ┌──────────────────────────────────────────────────────────────────────┐
   │  Icon    App name                    First picture                   │
   │          What it does                                                │
   │          View app                                                    │
   └──────────────────────────────────────────────────────────────────────┘
   Categories
   Games   Graphics   Music & video   Internet   Office   Development   Learning   Health   Utilities
   Popular
   Icon    Name and summary                Icon    Name and summary
   Trending
   Recently updated
   Games
   Verified on Flathub
```

Open at 1040 × 760 logical pixels, minimum 360 × 420. The Adwaita header owns the window buttons.
Use the system search field and a single choice for the three destinations. Below 660 use a pop-up
choice. Back returns to the list the app came from, including the query, visible batches and scroll position. Ctrl+F searches, Ctrl+comma
opens settings, Escape and Alt+Left go back. Tab follows the reading order. Icon buttons have names.
The scroll view fades to the window colour over 16 px at each end, with enough padding to show the
first and last controls in full.

Give Explore up to 1280 px across, app details up to 1320 and other pages up to 896. Centre the content
with side margins of at least 32 px, 16 below 660. Leave 24 between
sections, 12 between neighbours and 4 between a title and its summary. The desktop supplies
the palette, accent and UI face. App name 26 bold, section 18 bold, row name 15 bold,
copy 15 regular and secondary information 13 regular. Use the monospace face for PKGBUILD.
Page changes, search and progress updates take 0 ms of added motion.
Native controls use the desktop motion setting. Pictures stay still even with motion on.

## Finding an app

* **Explore.** Use desktop apps from the local catalogue. An installation from any source
  rules an app out of Featured and the short lists. Keep it in its categories.
  Omit known incompatible builds from recommendations. Keep entries that have
  only a Flatpak summary in search until the catalogue adds more information. Wait only
  for the local catalogue. A ranking can change the order but cannot add an app, a picture
  or a source. Show each app once on the page.
  * **Featured.** Start with the first twelve popular apps with screenshots. If there
    are fewer than five, fill the pool from the local order. Start at the UTC day
    number since 1970 modulo the pool size. Take consecutive apps, wrapping once.
    Allow one slide per four available apps, at least one and at most five. Omit
    Featured when no app has a screenshot. Put the first screenshot beside the
    app name, summary and View app. Below 660 px, stack the picture under the text.
    Use the NativeDesktop carousel with one slide visible and dots below it.
    Advance every eight seconds. Pause on hover and keyboard focus, in inactive
    windows and when the desktop requests reduced motion.
    If a screenshot fails, remove its slide. If the app ranks high enough for
    Popular, put it back in rank order. Otherwise link to it in Other apps.
    Let the carousel and shelves scroll to the pane edges. Their side insets
    include all space outside the centred content, even after it reaches its cap.
  * **Categories.** One shelf of labelled icon buttons opens the full lists. Follow the
    [desktop menu categories](https://specifications.freedesktop.org/menu/latest/category-registry.html).
    Music & video matches AudioVideo, Audio or Video, even when the required parent tag
    is missing. Learning includes Education and Science. Utilities includes System and
    Settings. Health covers HealthFitness. Ignore toolkit, desktop and plugin tags.
  * **Lists.** A shelf holds up to ten app cards. Reduce that limit to a third
    of the available apps on small catalogues, with room for at least three. Show
    one to four cards across. Scroll sideways through the margins and fade the
    edges over 14 px. Keep vertical wheel motion for the page. Skip empty lists.
    Popular alternates Flathub's monthly installs and Arch's share
    of reports, starting with Flathub. Match by Flatpak app ID on an enabled Flathub
    remote or by repository package name. Skip libraries and duplicates. A package
    that installs several desktop apps cannot tell us which app people wanted.
    Skip its pkgstats rank. Within the rest of the Arch list, show applications
    with screenshots first and preserve rank within each group. Trending
    follows Flathub's two-week growth order. Recently updated uses the newest AppStream
    release in the last 30 UTC dates, newest first. If Popular has no entries, show
    Discover in local order. Follow with Games, then Verified on Flathub. Only
    accept publisher verification from Flathub's own AppStream metadata. Rotate
    through two more populated categories each day. On a catalogue with up to
    twelve available apps, put any remaining entries under Other apps. With
    eight to twelve apps, let a lone result join a later shelf. Without
    either ranking service, the release and category lists and Discover still work.
  * **Local order.** Prefer apps with icons, then screenshots, then summaries. Break
    ties by publisher verification, availability from both the distribution and a
    Flatpak remote, latest release through today and a stable hash of the app ID.
  * **Missing metadata.** The Arch package requires `archlinux-appstream-data`. When
    repository packages have no desktop metadata, name the package to install and
    keep the other sources visible. With no apps, offer Check again.
  * Icons are 72 px here and on the detail page, 44 in lists. Boxed groups have a
    14 px radius. Tab follows the visible order. Enter or Space opens the focused
    app or category.
* **Search.** Each edit replaces the local results. After 140 ms, ask the remote sources for the latest edit.
  Only the current query may deliver a result. Keep an open remote entry through a failed or declined change until a fresh copy arrives.
  Keep the field open even when empty. Show a search prompt until the first word. A miss names the query and offers a way to clear it.
  Results, categories and Installed use the same rows. One entry per app, even with several
  sources. Show more in batches of 24 so a large repository does not become a window full of controls.
* **App.** Icon, full name, summary. Show the selected source and version, and a choice if
  another source carries it. Changing source changes the action, size and version together.
  Give the scope of the change beside Install. Direct Flatpak installs use the selected
  remote's installation. FormalSpec installs for everyone even when the entry belongs to a
  user's list. Name the resolved list, its key and file. Say once that FormalSpec commits the
  change, applies it and pushes it. With FormalSpec on, all sources, including AUR and other Flatpak remotes,
  go through the spec. Keep Install disabled while the worker checks the offers.
  For a refused offer, leave the source choice available and replace the plan with the reason
  and “Your spec stays unchanged.” Use the catalogue name for a Flatpak. Add “(user)” or
  “(system)” only when both installations have a remote with the same name.
  Keep the whole reference for the operation.
  If a change times out, say that it may still be running and offer Refresh to check the result.
  After a successful install, select the installed copy even if it belongs to another installation.
  Centre each picture over the dots, including the first and last. Keep its aspect ratio
  and cap its height at 560 px (360 px for portraits). Leave 14 px between pictures
  and give the caption the full column width. A click on the part of a picture
  visible in the margin opens it in the viewer.
  Follow with the description, licence, size, rating and releases where known. Leave out missing facts.
* **AUR.** Review PKGBUILD opens the recipe before any build. Show all the text, then Build
  and install or Cancel. Withhold approval if PKGBUILD is missing or empty, or if any file
  cannot be shown, with one exception. FormalSpec lets the user approve a non-text file
  other than PKGBUILD or an `.install` script by name, byte count and SHA-256. List it
  outside the source boxes. Say that Store can’t show its contents here and that the build
  can still use it. FormalSpec checks the file against the reviewed hash. A direct build
  refuses such a file. Name each unreadable file. Cancel or Escape declines the build.
  Keep the decision in the foreground.
* **Review root privileges.** Before installing, FormalSpec can ask about files in the built
  packages that were absent from the recipe review. Use the same full-window review. Explain
  what installing the files allows. Group by package, showing name, version, archive name and
  hash. For each file show the full path, FormalSpec’s reason, mode and owner. Show a link’s
  destination and any supplied text, including the unit a link starts. With neither, show
  the byte count and SHA-256. For a directory show the total file count, byte count and
  SHA-256 alongside the supplied list, even if it omits names. Treat all values as plain
  text. Keep the engine’s visible escapes, and preserve tabs and line breaks in selectable
  monospace text. Wrap long lines.
  Show every item expanded in one named scroll area. Tab reaches it and both buttons.
  Use the arrow keys, Page Up, Page Down, Home and End to read the list. Keep Cancel and
  Install below the scroll area. Focus Cancel on opening. Escape and closing the window
  also decline. Install has no default shortcut. Its one answer covers exactly the list
  shown. A new question replaces the entire list and starts again at the top with Cancel
  focused, even when only the package hash changed.
* **Answering a transaction question.** Focus Cancel each time. It works immediately.
  Keep Build and install or Install disabled until the question has been visible in
  the active window for 500 ms. Start when the first frame showing the question reaches
  the screen. Losing activation, visibility or keyboard focus invalidates approval,
  including a press in progress. A press on Cancel can still decline the same question.
  On Dwerg, wait for an unobstructed frame on every display showing the window.
  Overlapping windows, popups, compositor decorations and overlays can interrupt
  approval even when they leave the keyboard with Store. Transparent overlays count
  too. Explain how to uncover Store beside the buttons. Start the full delay again
  when the question returns to view.
  On desktops without dwerg-obstruction-v1, including older Dwerg sessions, Store
  cannot detect a cover that leaves visibility and focus unchanged. On seats without
  a keyboard, use activation for focus. Use the usual disabled style without a countdown. Reduced motion
  keeps the same delay with no animation.
  Approve on release only if the mouse button, finger or key went down after the delay
  on this question. Neither button accepts a press that began on another question.
  Ignore key repeats, including Enter, Space and Escape.
  The interval follows desktop Firefox’s [extension installation prompt][extension-prompt],
  which uses the [notification delay][notification-delay] of [500 ms][notification-pref].
* **Installed.** Start with desktop apps. The Other packages filter shows the remaining
  installed packages, including libraries. Open an app at its installed source.
  Remove opens the system confirmation with Cancel as the default. Say whether the package
  manager removes it directly or FormalSpec commits the removal, applies it and pushes it.
  For an app declared elsewhere, refuse removal and show the file to edit. On Cancel return
  focus to Remove. Leave navigation and window closing available during the ownership check.
  Discard an answer after the user leaves.
* **Updates.** Use the same list as Settings. Show the app, old version and new version and
  show Update on independent AUR and Flatpak rows. For either engine, group repository
  packages in one surface with 16 px padding. Put Update system beside the group title.
  List the packages below it with native separators and 14 px gaps. The action covers all
  of them, including the ones beyond the first 24 rows. Check ownership for the whole page
  in one call. A refused row gives the reason in place of its Update button. When two or more
  actions are available, Update all covers all batches. Call it Update others if any row
  was refused. Explain which updates FormalSpec commits, applies and pushes. Say when everything is up to date and offer to check again.

## First start

Show installed apps and any local catalogue before fetching lists. If Explore has
nothing to recommend, centre “Fetching app catalogues…” in the available space.
With a short list already on screen, show the fetch status above it. Installed
stays usable. If a fetch fails, name the source, explain the failure and
offer Check again. Keep showing any app lists that are available. When the catalogue
has no icon for an installed app, look in the matching Flatpak installation's
exported hicolor icons and then its own app-info directory. For a pacman package,
read the launcher from its list of installed files and use the desktop entry's Icon.

## Explore requests

After the first local load the Store checks catalogue ages on a worker. For each
enabled Flatpak remote with no AppStream XML or a last check over 12 hours ago,
it runs `flatpak update --appstream` and `flatpak remote-ls --app --columns=application`
with the native architecture for that remote and installation. Flatpak contacts the configured remote for its
catalogue and summary. For each pacman repository with no list newer than one hour,
the Store requests `<repository>.db` from its configured mirrors, trying at most
four. It looks at both pacman's sync database and the Store's own cache, and writes
only to the latter. Fresh lists need no catalogue request. A startup check never
sends the installed package names to the AUR. The explicit refresh still checks
for updates from all sources and reads both Flatpak architectures.

These are the only requests for rankings. Each is a GET with the Store's fixed user
agent. The addresses never include the query, installed software, locale, processor,
remote name or a user identifier. There is no submission to pkgstats. The catalogue
and installation records stay on the machine.

| When | Address |
| --- | --- |
| An enabled, enumerable Flatpak remote uses HTTPS on dl.flathub.org | `https://flathub.org/api/v2/collection/popular?page=1&per_page=48` |
| The same | `https://flathub.org/api/v2/collection/trending?page=1&per_page=48` |
| The local pacman database exists | `https://pkgstats.archlinux.de/api/packages?limit=5000` |

Read the rankings on startup, at UTC midnight and when retrying the sources. A new
ranking takes effect with the next catalogue or visit to Explore. Leave the cards
and slides where they are while someone browses the page.
Workers read each list independently. Keep the last valid answer in the Store cache,
at most 1 MiB per list on disk and on the wire. Use it for 24 hours, then show it
while refreshing until it reaches seven days old. Ignore corrupt, oversized or empty
answers. Never wait for a request before showing the page. AppStream supplies all
artwork. As on the app page, the image loader can request the screenshot URL and
remote icon URLs from those entries. It adds no ranking or installation data.

## Processor support

Show one line of secondary text below the selected source and version. Keep it in the
reading order before the installation plan. Changing the source changes the line and
the action together. Keep the picker available even when a build cannot be installed.
In Updates show the same warning or FEX line below the version, including for a batch.
Other lists open the app page and have no Install action.

| Build on this computer | Text |
| --- | --- |
| Native on ARM | Runs natively on ARM. |
| Native on Apple silicon | Runs natively on Apple silicon. |
| Native on x86, including builds pacman accepts for that processor | Omit the line. |
| Package marked `any` | Omit the line. A wrapper can start code for a different processor. |
| x86 Flatpak on ARM with FEX | x86 only. Runs through FEX. |
| No working interpreter | x86 only. FEX isn’t set up on this computer. |
| No root filesystem | x86 only. FEX needs an x86 system image. |
| No 4 KiB mode | x86 only. FEX needs 4 KB memory pages. |
| No sandbox support | x86 only. The Flatpak graphics extension for FEX is missing. |
| Missing runtime | x86 only. The required Flatpak runtime is unavailable. |
| x86 build without a working route | x86 only. Can’t run on this computer. |
| x86 recipe on ARM, even with FEX | x86 only. Can’t build on this computer. |
| Recipe for a different processor or word size on a PC, or a 32-bit ARM recipe on 64-bit ARM | Can’t build on this computer. |
| ARM-only distribution package on x86 | ARM only. Can’t run on this computer. |
| Other incompatible build | Can’t run on this computer. |
| No answer on ARM | Processor support unknown. |
| No answer on x86, including FormalSpec search results | Omit the line. |

On x86, read only the x86 Flatpak catalog. List the components that AppStream
describes, including add-ons. A remote summary alone cannot identify desktop apps.
Check again and a package change both refresh the FEX setup. On the app page
and in Updates, enable each checked action while the Store reads AUR recipes.
When FormalSpec cannot use a remote, show its reason before planning a runtime.

Disable installation and updates for incompatible builds. Leave Remove available.
An unknown result leaves the decision to the package manager. The line is text in the
accessibility tree and wraps at the same width as the plan.

When the Store can supply the missing graphics support, show the FEX line. Before
Install, show the total download including the app when the sizes are known.
Use “up to” for language subsets and runtime updates. Keep the runtime reference
and use short names and branches for its extensions. List each extra with its size. Say which package
installs graphics for everyone and which runtime Flatpak installs. Leave out what is
already installed. Include extensions, the full dependency chain for the graphics
package and an upper bound for language files when Flatpak downloads a subset.
Include the active GTK theme and matching desktop extensions. A retry skips what
the first attempt installed. Install the package first with the selected engine.
If the engine refuses it, link to the package and keep Install disabled. Never select another source
to get around a refusal.

## Changes

Keep progress below the scroll area so the page stays put. Name the app and the current
step. Enable Cancel while the worker can still stop. Show a percentage only when the
worker reports bytes against a known total or the package manager reports a percentage.
For resource counts or steps without a measurement, clear the number and show an
indeterminate bar. Hold the segment still with reduced motion. Show “Checking installed
apps” while reading the result after FormalSpec exits. Wait for the worker to stop before
accepting a new change.
Keep Undo available after a FormalSpec install. It removes the app and saves the change
in the spec. For a change awaiting installation it removes only the entry.
The engine applies and pushes the commit.
Distinguish a local commit that still needs a push from one awaiting an administrator’s apply. Dismiss closes the
banner without changing the app. A failed operation names the app and offers Try again,
including after going offline. When package lists are out of date, Refresh checks the
sources and opens Updates so the user can update the system. An offline FormalSpec install
leaves the spec unchanged, even for a cached package. An offline removal succeeds and
the banner says that FormalSpec saved the change locally but could not push the commit.
A build failure offers Open log too. Cancel changes to Cancelling only when accepted.
The worker reports the outcome. When a batch fails before identifying an app, name system
packages if the batch contains any. Otherwise say the updates could not be installed.
Keep the title and explanation separate. The title, native action buttons, close control
and wrapping explanation share one banner surface. Tab shows the native button focus ring.

After a partial change, name what changed and what could not finish. Use the refreshed
catalogue to identify outstanding updates. Keep the banner short for a large batch by
giving names and a count of the rest. Offer the recovery for the underlying error. Try
again only submits outstanding updates, even when the first batch spanned several sources.

The session bus hands the second launch to the existing Store. Closing during a change
hides the window and keeps the worker and view alive. Reactivating, reaching a question
or finishing the change brings back the same view. While reviewing the recipe, wait for
an explicit answer. Closing the review of built files declines installation.
Tab reaches each banner action. Enter and Space activate it.

**Settings** uses the machine default on first launch. Use FormalSpec is unavailable without
a configured spec. While on, choose Automatic, This machine or This user and the file for new entries.
Automatic uses the user's list when the account has modules and the machine list otherwise.
Show the resolved list next to Install. The file must end in `.star` and be relative to the spec folder, with
`apps.star` as the default. For a missing file offer Create file before saving. It runs
`fspec app init --file <path>` only on request. After creation, remind the user to commit both files and load the module.
While off, hide those fields. Save settings writes the changes
through the store to its settings file. Back discards the draft. Let the user leave during
file checks, creation and saving. Only the current request can change the page or show an
error. Explain an unusable spec both here and next to the disabled Install button.

**Loading, empty, offline.** While reading the sources show a short status. If the machine has
no apps to offer, let the user refresh. When offline, keep local information visible and offer
to try again. Give the source name and reason room to wrap below the short title,
including at 360 px. A failure to read a source is distinct from a successful empty search.

## Checking the views

Run `cargo test --locked -p dwerg-store-app` on the Linux builder. Set `STORE_SHOTS` to an
absolute output directory under `artifacts/` to choose where to write the pictures. The default is `artifacts/store-shots`. Compare decoded pixels with
`tests/golden/store/<architecture>`. With `DWERG_BLESS=1`, stage the pictures under
`artifacts/blessed/store/<architecture>` for review. Set `STORE_SHOTS_ONLY` to a
comma-separated list of screen names to capture just those screens. A missing
renderer or set of pictures fails the test. Render both schemes with motion reduced
at 1040 × 760 and the principal pages at 360 × 760. Explore, first start, failed fetch
and missing repository data, along with the game detail page, also run at 1690 × 1390. The carousel test opens the next
slide and checks the page number. It uses local screenshots of 0 A.D. and a wallpaper
preview. The headless renderer is a
locked test dependency. After fetching dependencies, `apps/dwerg-store/tests/film/run`
runs just the picture test offline. Staging skips comparison. Inspect the staged pictures,
copy the accepted set into the architecture folder and run again without `DWERG_BLESS`.

## Needs from the backend

The view uses `Store::open`, `Store::startup`, `Store::search`, `Store::save`, `updates` and the transaction
stream. `Store::undo` takes the offer from the installation. Because the engine reads the
current preferences, saving a different destination retires this action. The application
has no second path for editing the spec or calling the package managers.

With FormalSpec enabled, `Store::search` also asks `fspec search` and merges its results
with the configured sources. When the saved engine changes, run the current query again.
All the operations above are available through the backend.

These contracts are now available. The methods on Store can block and run on the worker.

```rust
pub struct BuildScript {
    pub package: String,
    pub files: Vec<(String, String)>,
    pub not_text: Vec<NotText>,
    pub unreadable: Vec<String>,
}
pub enum Removal { Direct, FormalSpec, Declared(String), Unmanaged }
impl BuildScript {
    pub fn is_shown(&self) -> bool;
}
impl Transaction {
    pub fn answer(&self, question: QuestionId, yes: bool) -> bool;
    pub fn outcome(&self) -> Option<Outcome>;
    pub fn is_unpushed(&self) -> bool;
    pub fn engine(&self) -> EngineKind;
    pub fn cancel(&self) -> bool;
}
impl Store {
    pub fn scope(&self, offer: &OfferId) -> Result<Scope, Error>;
    pub fn update_refusals(&self, offers: &[OfferId]) -> Vec<(OfferId, Error)>;
    pub fn removal(&self, offer: &Offer) -> Result<Removal, Error>;
    pub fn spec_file_exists(&self, file: &str) -> Result<bool, Error>;
    pub fn init_spec_file(&self, file: &str) -> Result<(), Error>;
}
```

Check offers on a worker and ignore replies for a previous page or catalogue.
`Error::Partly { done: Vec<String>, error: Box<Error> }` carries the changed names
and the error that ended the transaction. An install rechecks the offer when it starts.

Include the name of every unreadable file. Require a nonempty PKGBUILD and an empty
`unreadable` list. Only FormalSpec supplies `not_text` entries. Use those fields
directly so that a file’s contents can never pass for a notice about missing text.
Keep the ID from `Event::Question` with that review and its controls. An answer counts
once and only for that ID. A yes to `Question::Build` never answers `Question::Built`.
An accepted cancellation returns true. Declared carries
the declaring file. Unmanaged means the app was installed outside the spec. Refuse both
cases while FormalSpec is on. Recheck ownership when executing a removal. Resolve Automatic to
Machine or User. Check and initialise custom paths relative to the configured spec.

[extension-prompt]: https://github.com/mozilla-firefox/firefox/blob/a4659fd0471869d7cd890de346b90f9efad642bb/browser/modules/ExtensionsUI.sys.mjs#L704-L713
[notification-delay]: https://github.com/mozilla-firefox/firefox/blob/a4659fd0471869d7cd890de346b90f9efad642bb/toolkit/modules/PopupNotifications.sys.mjs#L2040-L2053
[notification-pref]: https://github.com/mozilla-firefox/firefox/blob/a4659fd0471869d7cd890de346b90f9efad642bb/modules/libpref/init/StaticPrefList.yaml#L19904-L19912
