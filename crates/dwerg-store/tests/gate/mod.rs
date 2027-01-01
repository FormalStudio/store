//! What the gate asks pacman, on a machine that is made up.

use std::path::Path;

use fspec_gate::{Machine, Said};

/// A machine on which there is nothing of anybody.
pub fn nothing_there(root: &Path) -> Machine<'_> {
    let run = &|program: &str, arguments: &[&str]| {
        let said = |status, stdout: &str| Ok(Said { status, stdout: stdout.into(), stderr: String::new() });
        match (program, arguments) {
            ("pacman-conf", ["DBPath"]) => said(0, "/var/lib/pacman/\n"),
            ("pacman-conf", ["CacheDir"]) => said(0, "/var/cache/pacman/pkg/\n"),
            ("pacman-conf", ["GPGDir"]) => said(0, "/etc/pacman.d/gnupg/\n"),
            ("pacman-conf", ["HookDir"]) => said(0, "/etc/pacman.d/hooks/\n"),
            ("pacman", ["-Ql"]) => said(0, ""),
            ("pacman", ["-Qqo", ..]) => said(1, ""),
            _ => unreachable!("it only asks: {program} {arguments:?}"),
        }
    };
    Machine { root, run }
}
