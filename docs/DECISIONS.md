# Decisions

A store in the manner of Bazaar, written with NativeDesktop, that works with FormalSpec and without it. It has no catalogue of
its own and never will: it shows what the machine's existing sources carry.

| Question | Decision |
| --- | --- |
| Sources | Every source the machine already has: the distro's repositories (pacman's sync databases on Arch, CachyOS's included), the AUR, every Flatpak remote (Flathub first). Names, icons, pictures and ratings come from AppStream, which those sources publish |
| With FormalSpec | An install is `fspec app install <id>`: a commit to the spec, applied, pushed. Search is `fspec search`. Where the entry goes in the spec is a setting: the file, and this machine or this user |
| Nothing behind the spec | With FormalSpec on, installs, removals and updates all go through the spec, AUR packages and Flatpak remotes other than Flathub included. What the spec cannot do is refused with the reason, never done directly. Removing an app another file of the spec declares is refused and names that file |
| Without FormalSpec | The same transactions run directly: a Flatpak app into the installation its remote belongs to (the user's, or the machine's, which asks for the password), the distro's package manager through polkit, an AUR package built as the user and installed the same way |
| Which of the two | Decided when it starts: FormalSpec when `fspec` is installed and the machine has a spec, and a switch in the store's settings |
| Updates | One list with the Updates page of Dwerg's Settings, from the same crate |
| Bazaar, GNOME Software, Discover | GPL. Read for behaviour, never copied |

## A repository of its own

The Store left Dwerg's repository on 2026-12-30. Dwerg pins `crates/dwerg-store` by rev, as it pins NativeDesktop, for the Updates
page of its Settings and for its update check. Two repositories that pin each other can never both be at their newest, so
nothing goes the other way.

What the Store took from Dwerg's crates until then, and what became of it:

| From | What for | Now |
| --- | --- | --- |
| `dwerg-settings` | Three keys in the section `store` of `~/.config/dwerg/settings.toml`, with Dwerg's reader and writer for that file | A file of the Store's own, `~/.config/dwerg/store.toml`, read and written by `preferences.rs` |
| `dwerg-theme` | One function, the decoder of wallpapers, for the icons of Arch's catalog, which are JPEG XL | `jpeg_xl.rs` in the app, with limits for an icon |
| Dwerg's wallpapers | Three pictures in the tests | Copies in `apps/dwerg-store/tests/pictures`, as the golden images have them |
| `fspec-gate`, NativeDesktop | What acts as root in a built package, the toolkit | As before, by rev from their own repositories |

* **Why a file of its own for the settings.** Nobody but the Store ever read those keys. In a file of both, each program would
  have to know the other's keys to tell a mistake from a setting, and both would need the same lock and the same care for the
  user's comments. The file has the three keys at its top: `engine` (`automatic`, `formalspec`, `direct`), `spec-file` and
  `spec-list` (`automatic`, `machine`, `user`). Someone who declares their home declares this file, and a read-only one is not
  replaced.
* **Why the decoder is here.** The palette, the accent and the font come from NativeDesktop, which reads them from the desktop, and
  the app never took them from Dwerg's theme. The toolkit has no JPEG XL, and what is left is one function.

## The package

`dwerg-store` has the app, the helper in `/usr/lib/dwerg`, its policy, the desktop file and the icons. Dwerg's package has none of
them and can be installed beside it. Without `dwerg-store` the Updates page still lists what is new, and says `dwerg-store is not
installed` when it is told to update packages, as that takes the helper.
