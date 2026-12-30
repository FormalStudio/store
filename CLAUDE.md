# CLAUDE.md

The Store is an app store in Rust: `crates/dwerg-store` is the backend (catalog, sources, transactions, the root helper, no UI)
and `apps/dwerg-store` is the app, written with NativeDesktop. It began in Dwerg's repository and keeps the names it had there:
`dwerg-store`, `org.dwerg.Store`.

`docs/DECISIONS.md` is what was decided and why. `docs/design/store/spec.md` is how the app looks and behaves.
`docs/research/store.md` has the facts about pacman, Flatpak, AppStream, the AUR, FormalSpec and polkit that the code relies on.

## Rules

- Nothing here depends on the repository of Dwerg, which pins the backend by rev. `just lint` refuses it. What both need comes
  from NativeDesktop, or is a file that both can read.
- The backend is a library of other programs. Dwerg's Settings and its update check have it at the rev they pin, and talk to the
  helper that this repository's package installed, which can be older or newer. So the helper's arguments and the lines of
  `helper.rs` are a contract: add to them, and change none that is there.
- The helper is root. What it accepts, and each action of `packaging/store/org.dwerg.store.policy`, has a test in
  `crates/dwerg-store/tests/helper.rs`.
- GNOME Software, Discover, Bazaar, pamac and yay are GPL. The Store is MIT. Read them for behaviour and write that down as
  facts. Never copy or translate their code. MIT and Apache sources may be reused with their notice kept.
- No test touches the machine that it runs on: `tests/machine` is one in a folder.
- Nothing is done until a test ran it. A claim about speed or memory names the command that measured it.
- Comments state a constraint the code cannot. No em dashes anywhere.
- This repository is public. No key, token, password, private address or personal detail in any file, tests included.
- Build output stays in `target/`, run artifacts in `artifacts/`. Neither is committed.
- Never open a window on the owner's own session. The tests draw without one.
- The README is for people who come across the Store. It is no list of all features and no report of progress.

## Building and testing

Everything runs in the container of `dev/Dockerfile`, through `just` (`just ci`, `just test`, `just lint`) or `dev/box`.
Never build on the shared server: send the tree as it is to GitHub's runners, both architectures at once, or to a builder.

    dev/ci-run NAME 'dev/box just ci'
    meshtop build --host g815 -- dev/box just ci

`film::pictures` draws every page and compares it pixel by pixel with `tests/golden/store/<architecture>`. After a change that is
meant to be seen, look at the pictures in `artifacts/store-shots`, then take them with `just bless`, or for both architectures with
the `bless` input of the workflow and its artifacts.

A push to main releases the Arch package for both architectures as a prerelease.
