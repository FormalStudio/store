use std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use crate::{Environment, OfferId, SourceId};

/// Whether the selected source has a build for this machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Support {
    /// The source did not report its architectures.
    #[default]
    Unknown,
    /// Native on a non-ARM machine.
    Native,
    /// Installable without a statement about the code that runs.
    Unspecified,
    /// Native on ARM.
    Arm,
    /// Native on Apple silicon.
    AppleSilicon,
    /// A Flatpak with an x86_64 build and a configured interpreter.
    Fex(Box<FexPlan>),
    /// No enabled x86_64 interpreter.
    MissingFex,
    /// FEX could not provide an x86_64 filesystem.
    MissingRoot,
    /// The sandbox has no compatible FEX graphics extension.
    MissingGraphics,
    /// The selected remote cannot supply the needed platform.
    MissingRuntime,
    /// The kernel cannot start FEX with 4 KiB pages.
    MissingPages,
    /// Only x86 builds, with no way to install and run one here.
    X86Only,
    /// Only ARM builds on another processor.
    ArmOnly,
    /// None of the listed architectures work here.
    Unsupported,
}

impl Support {
    pub(crate) fn covers(&self, current: &Self) -> bool {
        let (Self::Fex(approved), Self::Fex(needed)) = (self, current) else {
            return self == current;
        };
        // A retry can find downloads that succeeded before the failure.
        approved.branch == needed.branch
            && needed.graphics.iter().all(|d| approved.graphics.as_ref() == Some(d))
            && needed.runtime.iter().all(|d| approved.runtime.as_ref() == Some(d))
            && needed.dependencies.iter().all(|d| approved.dependencies.contains(d))
            && needed.extensions.iter().all(|d| approved.extensions.contains(d))
            && needed.locales.iter().all(|d| approved.locales.contains(d))
    }

    /// The package the engine must install before the Flatpak.
    pub fn graphics_package(&self) -> Option<OfferId> {
        let Self::Fex(plan) = self else { return None };
        Some(OfferId { source: SourceId::Distro, reference: plan.graphics.as_ref()?.name.clone() })
    }

    /// An unanswered query still leaves the decision to the package manager.
    pub fn incompatible(&self) -> bool {
        matches!(
            self,
            Self::X86Only
                | Self::ArmOnly
                | Self::Unsupported
                | Self::MissingFex
                | Self::MissingRoot
                | Self::MissingGraphics
                | Self::MissingRuntime
                | Self::MissingPages
        )
    }
}

/// Additional downloads for the selected x86_64 Flatpak.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FexPlan {
    /// The branch of the sandbox graphics extension.
    pub branch: Option<String>,
    /// Flatpak installs the runtime with the app.
    pub runtime: Option<Download>,
    /// The distribution installs the extension before Flatpak runs.
    pub graphics: Option<Download>,
    /// Extensions that Flatpak downloads with the app or its runtime.
    pub extensions: Vec<Download>,
    /// Language subsets. The remote reports only the full archive size.
    pub locales: Vec<Download>,
    /// Dependencies the package manager will bring.
    pub dependencies: Vec<Download>,
}

/// One item of the installation plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Download {
    /// The full runtime reference or package name.
    pub name: String,
    /// Bytes reported by the source.
    pub size: Option<u64>,
}

pub(crate) struct GraphicsProvider {
    pub package: &'static str,
    pub branches: &'static [&'static str],
    pub extension: &'static str,
    pub driver: &'static str,
}

// The interpreter path is part of the Flatpak extension's ABI. A host binary alone
// says nothing about whether its loader exists inside a sandbox.
const FEX_ROUTES: &[(&str, Option<GraphicsProvider>)] = &[
    (
        "/usr/lib/x86_64-linux-gnu/GL/aurora/fex/FEX",
        Some(GraphicsProvider {
            package: "aurora-flatpak-gl-x86_64",
            branches: &["25.08", "26.08"],
            extension: "org.freedesktop.Platform.GL.aurora",
            driver: "aurora",
        }),
    ),
    ("/usr/bin/FEX", None),
    ("/usr/local/bin/FEX", None),
];

pub(crate) struct Hardware {
    pub environment: Arc<Environment>,
    processor: Mutex<Option<Processor>>,
}

impl Hardware {
    pub fn new(environment: Arc<Environment>) -> Self {
        Self { environment, processor: Mutex::default() }
    }

    pub fn refresh(&self) {
        *self.processor.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    pub fn graphics(&self) -> Result<Option<&'static GraphicsProvider>, Support> {
        self.processor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| Processor::detect(&self.environment))
            .fex
            .clone()
    }

    pub fn support(&self, source: &SourceId, arches: &[&str]) -> Support {
        self.processor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_or_insert_with(|| Processor::detect(&self.environment))
            .support(source, arches)
    }
}

struct Processor {
    arch: String,
    apple: bool,
    pacman: Vec<String>,
    fex: Result<Option<&'static GraphicsProvider>, Support>,
}

impl Processor {
    fn detect(env: &Environment) -> Self {
        let arm = env.arch == "aarch64";
        let apple = arm
            && fs::read(env.system("proc/device-tree/compatible"))
                .is_ok_and(|bytes| bytes.split(|byte| *byte == 0).any(|id| id.starts_with(b"apple,")));
        let pacman = env
            .ask("pacman-conf", &["Architecture"])
            .unwrap_or_default()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        Self { arch: env.arch.clone(), apple, pacman, fex: if arm { fex_ready(env) } else { Err(Support::MissingFex) } }
    }

    fn support(&self, source: &SourceId, arches: &[&str]) -> Support {
        if arches.is_empty() || arches.contains(&"") {
            return Support::Unknown;
        }
        let flatpak = matches!(source, SourceId::Flatpak(_));
        if !flatpak && arches.contains(&"any") {
            return Support::Unspecified;
        }
        let accepted = *source == SourceId::Distro && self.pacman.iter().any(|arch| arches.contains(&arch.as_str()));
        if arches.contains(&self.arch.as_str()) || accepted {
            return match self.arch.as_str() {
                "aarch64" if self.apple => Support::AppleSilicon,
                "aarch64" => Support::Arm,
                _ => Support::Native,
            };
        }
        if self.arch == "aarch64" && flatpak && arches.contains(&"x86_64") {
            return match &self.fex {
                Ok(_) => Support::Fex(Box::default()),
                Err(reason) => reason.clone(),
            };
        }
        if *source == SourceId::Distro && self.pacman.is_empty() {
            return Support::Unknown;
        }
        if self.arch == "aarch64" && arches.iter().all(|arch| matches!(*arch, "x86_64" | "i686" | "i386")) {
            Support::X86Only
        } else if self.arch == "x86_64"
            && *source != SourceId::Aur
            && arches.iter().all(|arch| matches!(*arch, "aarch64" | "arm" | "armv7h" | "armv6h"))
        {
            Support::ArmOnly
        } else {
            Support::Unsupported
        }
    }
}

fn fex_ready(env: &Environment) -> Result<Option<&'static GraphicsProvider>, Support> {
    let dir = env.system("proc/sys/fs/binfmt_misc");
    if !fs::read_to_string(dir.join("status")).is_ok_and(|s| s.trim() == "enabled") {
        return Err(Support::MissingFex);
    }
    let Ok(registration) = fs::read_to_string(dir.join("FEX-x86_64")) else { return Err(Support::MissingFex) };
    let field = |key| registration.lines().find_map(|line| line.strip_prefix(key));
    let interpreter = field("interpreter ").ok_or(Support::MissingFex)?;
    let executable = |path: &Path| path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if registration.lines().next() != Some("enabled")
        || !interpreter.starts_with('/')
        || !executable(&env.system(interpreter))
        || field("offset ") != Some("0")
        || !field("flags: ").is_some_and(|flags| flags.contains('F'))
        || !field("magic ").is_some_and(|magic| magic.starts_with("7f454c4602") && magic.get(36..40) == Some("3e00"))
    {
        return Err(Support::MissingFex);
    }
    let (_, provider) = FEX_ROUTES.iter().find(|(path, _)| interpreter == *path).ok_or(Support::MissingGraphics)?;
    if provider.is_some() {
        // Aurora exports these files into the sandbox along with the interpreter.
        let bundle = env.system(interpreter);
        let bundle = bundle.parent().ok_or(Support::MissingFex)?;
        if !["FEXServer", "ld-linux-aarch64.so.1"].iter().all(|file| executable(&bundle.join(file)))
            || !["libc.so.6", "GuestThunks/libVDSO-guest.so"].iter().all(|file| bundle.join(file).is_file())
        {
            return Err(Support::MissingFex);
        }
    }
    let small_pages = env.ask("getconf", &["PAGESIZE"]).is_ok_and(|size| size.trim() == "4096");
    let user_pages = provider.is_some()
        && fs::read_to_string(env.system("proc/cmdline"))
            .is_ok_and(|line| line.split_whitespace().any(|arg| arg == "user4k=on"));
    if !small_pages && !user_pages {
        return Err(Support::MissingPages);
    }
    // FEXServer resolves named images and mounts compressed filesystems.
    let root = env.ask("FEXGetConfig", &["--current-rootfs"]).map_err(|_| Support::MissingRoot)?;
    let root = root.trim();
    if !root.starts_with('/')
        || !["lib64/ld-linux-x86-64.so.2", "lib/x86_64-linux-gnu/ld-linux-x86-64.so.2", "usr/lib/ld-linux-x86-64.so.2"]
            .iter()
            .any(|loader| executable(&env.system(root).join(loader)))
    {
        return Err(Support::MissingRoot);
    }
    let (query, expected) = match provider {
        Some(provider) => ("--gl-drivers", provider.driver),
        None => ("--supported-arches", "x86_64"),
    };
    let enabled = env.ask("flatpak", &[query]).map_err(|_| Support::MissingGraphics)?;
    if !enabled.lines().any(|line| line == expected) {
        return Err(Support::MissingGraphics);
    }
    Ok(provider.as_ref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recheck_recipes_for_another_word_size_do_not_blame_the_host_family() {
        for (host, other) in [("aarch64", "armv7h"), ("x86_64", "i686"), ("x86_64", "aarch64")] {
            let machine = Processor { arch: host.into(), apple: false, pacman: vec![host.into()], fex: Ok(None) };
            assert_eq!(machine.support(&SourceId::Aur, &[other]), Support::Unsupported);
        }
    }

    #[test]
    fn processor_support_depends_on_the_install_route() {
        for (host, apple, native) in [
            ("aarch64", true, Support::AppleSilicon),
            ("aarch64", false, Support::Arm),
            ("x86_64", false, Support::Native),
        ] {
            for fex in [true, false] {
                let machine = Processor {
                    arch: host.into(),
                    apple,
                    pacman: vec![host.into()],
                    fex: if fex { Ok(None) } else { Err(Support::MissingFex) },
                };
                for source in [SourceId::Distro, SourceId::Flatpak("hub".into()), SourceId::Aur] {
                    assert_eq!(machine.support(&source, &[]), Support::Unknown);
                    assert_eq!(machine.support(&source, &[host]), native);
                    if !matches!(source, SourceId::Flatpak(_)) {
                        assert_eq!(machine.support(&source, &["any"]), Support::Unspecified);
                    }
                    if host == "aarch64" {
                        let expected = match source {
                            SourceId::Flatpak(_) if fex => Support::Fex(Box::default()),
                            SourceId::Flatpak(_) => Support::MissingFex,
                            _ => Support::X86Only,
                        };
                        assert_eq!(machine.support(&source, &["x86_64"]), expected);
                    } else {
                        let expected = if source == SourceId::Aur { Support::Unsupported } else { Support::ArmOnly };
                        assert_eq!(machine.support(&source, &["aarch64"]), expected);
                    }
                }
            }
        }
    }
}
