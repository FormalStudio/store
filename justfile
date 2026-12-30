# Every recipe runs in the build container, from inside it or from outside.
box := if env("STORE_DEV", "") == "1" { "" } else { "dev/box " }

[private]
default:
    @just --list

# Everything a change has to pass.
ci: lint test

# The format, clippy without a warning, and that nothing comes from the repository of Dwerg, which depends on this one.
lint:
    # Cargo builds the commit after the `#`, also when the one that Cargo.toml asks for is another.
    ! {{ box }}grep -nP '\brev=([0-9a-f]+)#(?!\1)' Cargo.lock
    ! {{ box }}grep -niE 'FormalStudio/dwerg\b' Cargo.lock Cargo.toml
    {{ box }}cargo fmt --all --check
    {{ box }}cargo clippy --locked --workspace --all-targets --all-features -- --deny warnings
    # Alone, as other programs have it: in the workspace it has the features that the app asked for.
    {{ box }}cargo check --locked --package dwerg-store

# The tests, all or those nextest's arguments choose.
test *arguments:
    {{ box }}cargo nextest run --no-fail-fast --locked --workspace {{ arguments }}

# Takes what the app draws as the golden images of this architecture. Look at them first, in artifacts/store-shots.
bless:
    rm -rf artifacts/blessed
    DWERG_BLESS=1 {{ box }}cargo nextest run --locked --package dwerg-store-app film::pictures
    cp -r artifacts/blessed/store/. tests/golden/store/
