//! What the user chose for the store: `~/.config/dwerg/store.toml`, a file that is the store's own.

use std::{
    ffi::OsString,
    fmt::Display,
    fs, io,
    path::{Path, PathBuf},
};

use toml_edit::{DocumentMut, Item, Value};

use crate::{Error, environment};

/// What the user chose for the store. A key that is not in the file, or has no value that it can have, is as usual.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    /// `engine`: what installs and removes apps. FormalSpec writes them into the spec of the machine as well, where there is
    /// one.
    pub engine: StoreEngine,
    /// `spec-file`: the file of the spec that lists the apps, from the folder of the spec on, like `hosts/laptop/apps.star`.
    pub spec_file: Option<String>,
    /// `spec-list`: whose list an app goes in.
    pub spec_list: StoreList,
}

/// What installs the apps of the store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoreEngine {
    /// `automatic`: FormalSpec where the machine has a spec.
    #[default]
    Automatic,
    /// `formalspec`: FormalSpec.
    FormalSpec,
    /// `direct`: the package managers.
    Direct,
}

/// The list of a spec that has the apps of the store.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StoreList {
    /// `automatic`: the user's where the spec gives them one, else the machine's.
    #[default]
    Automatic,
    /// `machine`: the machine's.
    Machine,
    /// `user`: the user's.
    User,
}

const ENGINES: [(&str, StoreEngine); 3] =
    [("automatic", StoreEngine::Automatic), ("formalspec", StoreEngine::FormalSpec), ("direct", StoreEngine::Direct)];
const LISTS: [(&str, StoreList); 3] =
    [("automatic", StoreList::Automatic), ("machine", StoreList::Machine), ("user", StoreList::User)];

/// The value that a key has by this name, or the usual one.
fn named<T: Copy + Default>(names: &[(&str, T)], key: &str, name: Option<&str>) -> T {
    let Some(name) = name else { return T::default() };
    let known = names.iter().find(|(own, _)| *own == name).map(|(_, value)| *value);
    known.unwrap_or_else(|| {
        tracing::warn!("{name:?} is nothing that {key} can be");
        T::default()
    })
}

fn name_of<T: PartialEq>(names: &[(&'static str, T)], value: &T) -> Option<String> {
    names.iter().find(|(_, own)| own == value).map(|(name, _)| (*name).to_owned())
}

impl Preferences {
    /// The user's file, whether it is there or not. `variable` is the environment.
    pub(crate) fn file(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
        let set = |name| variable(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
        let folder = set("XDG_CONFIG_HOME").or_else(|| Some(set("HOME")?.join(".config")))?;
        Some(folder.join("dwerg/store.toml"))
    }

    /// What the file says. One that can not be read says nothing, which is told in the log.
    pub(crate) fn read(file: &Path) -> Self {
        let document = parsed(file).unwrap_or_else(|error| {
            tracing::warn!("{}: {error}", file.display());
            DocumentMut::new()
        });
        let said = |key: &str| document.get(key).and_then(Item::as_str);
        Self {
            engine: named(&ENGINES, "engine", said("engine")),
            spec_file: said("spec-file").map(str::to_owned),
            spec_list: named(&LISTS, "spec-list", said("spec-list")),
        }
    }

    /// Has the file say this, all of it at once, and leaves everything else in it as it is. What is there already is not
    /// written.
    pub(crate) fn write(&self, file: &Path) -> Result<(), Error> {
        let before = Self::read(file);
        let mut document = parsed(file).map_err(failed)?;
        let changes = [
            ("engine", before.engine != self.engine, name_of(&ENGINES, &self.engine)),
            ("spec-file", before.spec_file != self.spec_file, self.spec_file.clone()),
            ("spec-list", before.spec_list != self.spec_list, name_of(&LISTS, &self.spec_list)),
        ];
        let changes: Vec<_> = changes.into_iter().filter(|(_, is_other, _)| *is_other).collect();
        if changes.is_empty() {
            return Ok(());
        }
        for (key, _, value) in changes {
            match value {
                Some(value) => set(&mut document, key, value.into()),
                None => drop(document.remove(key)),
            }
        }
        // It can be a link into a folder of dotfiles, which stays one.
        let file = match file.canonicalize() {
            Err(error) if error.kind() == io::ErrorKind::NotFound && !file.is_symlink() => file.to_owned(),
            found => found.map_err(failed)?,
        };
        if file.metadata().is_ok_and(|about| about.permissions().readonly()) {
            return Err(failed(format!("{} is read-only, so another program may make it", file.display())));
        }
        environment::write(&file, document.to_string().as_bytes()).map_err(failed)
    }
}

/// Changes a value, and keeps the comment that is behind it.
fn set(document: &mut DocumentMut, key: &str, mut value: Value) {
    match document.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            *value.decor_mut() = old.decor().clone();
            *old = value;
        }
        None => document[key] = Item::Value(value),
    }
}

fn parsed(file: &Path) -> Result<DocumentMut, String> {
    // Opening a pipe would wait for somebody to write into it.
    match file.metadata() {
        Err(error) if error.kind() == io::ErrorKind::NotFound && !file.is_symlink() => return Ok(DocumentMut::new()),
        Err(error) => return Err(error.to_string()),
        Ok(about) if !about.is_file() => return Err("it is no file".into()),
        Ok(_) => {}
    }
    let text = fs::read_to_string(file).map_err(|error| error.to_string())?;
    text.parse::<DocumentMut>().map_err(|error| error.to_string())
}

fn failed(error: impl Display) -> Error {
    Error::failed("Settings", error)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test ends at the first thing that is wrong")]

    use std::{
        os::unix::fs::{PermissionsExt, symlink},
        sync::atomic::{AtomicBool, Ordering},
    };

    use super::*;

    #[test]
    fn a_choice_is_saved_whole_and_nobody_ever_reads_a_half_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("store.toml");
        let old = "# mine\nengine = \"direct\" # by hand\nother = 1\n";
        fs::write(&file, old).unwrap();
        let now = Preferences {
            engine: StoreEngine::FormalSpec,
            spec_file: Some("hosts/desk/apps.star".into()),
            spec_list: StoreList::User,
        };
        let is_over = AtomicBool::new(false);
        let seen = std::thread::scope(|scope| {
            let reader = scope.spawn(|| {
                let mut seen = Vec::new();
                while !is_over.load(Ordering::Acquire) {
                    let text = fs::read_to_string(&file).unwrap();
                    if seen.last() != Some(&text) {
                        seen.push(text);
                    }
                }
                seen
            });
            let saved = now.write(&file);
            is_over.store(true, Ordering::Release);
            saved.unwrap();
            reader.join().unwrap()
        });
        let new = fs::read_to_string(&file).unwrap();
        assert!(seen.iter().all(|text| *text == old || *text == new), "{seen:?}");
        assert_eq!(Preferences::read(&file), now);
        assert!(new.starts_with("# mine\nengine = \"formalspec\" # by hand\nother = 1\n"), "{new}");

        let now = Preferences { spec_file: None, ..now };
        now.write(&file).unwrap();
        assert_eq!(Preferences::read(&file), now);
        assert!(!fs::read_to_string(&file).unwrap().contains("spec-file"));
    }

    #[test]
    fn a_first_choice_makes_the_file_with_nothing_but_that() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("dwerg/store.toml");
        Preferences::default().write(&file).unwrap();
        assert!(!file.exists(), "nothing was chosen");
        Preferences { engine: StoreEngine::Direct, ..Preferences::default() }.write(&file).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "engine = \"direct\"\n");
    }

    #[test]
    fn a_wrong_value_costs_its_own_key_only_and_a_wrong_file_is_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("store.toml");
        fs::write(&file, "engine = \"magic\"\nspec-file = 3\nspec-list = \"user\"\n").unwrap();
        assert_eq!(Preferences::read(&file), Preferences { spec_list: StoreList::User, ..Preferences::default() });
        fs::write(&file, "engine = ").unwrap();
        assert_eq!(Preferences::read(&file), Preferences::default());
        let direct = Preferences { engine: StoreEngine::Direct, ..Preferences::default() };
        direct.write(&file).unwrap_err();
        assert_eq!(fs::read_to_string(&file).unwrap(), "engine = ");
    }

    #[test]
    fn a_file_of_dotfiles_is_changed_where_it_is_and_one_that_is_made_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let [file, own] = ["store.toml", "dotfiles.toml"].map(|name| dir.path().join(name));
        fs::write(&own, "").unwrap();
        symlink(&own, &file).unwrap();
        let direct = Preferences { engine: StoreEngine::Direct, ..Preferences::default() };
        direct.write(&file).unwrap();
        assert!(file.is_symlink());
        assert_eq!(fs::read_to_string(&own).unwrap(), "engine = \"direct\"\n");

        fs::set_permissions(&own, fs::Permissions::from_mode(0o444)).unwrap();
        let error = Preferences::default().write(&file).unwrap_err();
        assert!(error.to_string().contains("read-only"), "{error}");
        assert_eq!(Preferences::read(&file), direct);
    }
}
