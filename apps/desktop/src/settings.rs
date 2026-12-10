//! What this computer keeps for agents, outside the vaults: those get synced and shared.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::workspace::lock;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// By the vault's path.
    pub vaults: BTreeMap<String, Connections>,
    /// The addresses that the keychain has a key for. Asking it could interrupt the user.
    pub keys: BTreeSet<String>,
}

/// How other programs connect to a vault.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Connections {
    pub port: u16,
    /// By agent.
    pub tokens: BTreeMap<String, String>,
}

pub struct SettingsFile {
    /// `None` if the system has nowhere to keep it.
    path: Option<PathBuf>,
    settings: Mutex<Settings>,
}

pub fn path(folder: &Path) -> PathBuf {
    folder.join("agents.json")
}

pub fn key(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

/// What is in the file. Nothing, if it is missing or damaged.
pub fn read(path: &Path) -> Settings {
    serde_json::from_slice(&fs::read(path).unwrap_or_default()).unwrap_or_default()
}

impl SettingsFile {
    pub fn new(folder: Option<PathBuf>) -> Self {
        let path = folder.as_deref().map(path);
        let settings = Mutex::new(path.as_deref().map(read).unwrap_or_default());
        Self { path, settings }
    }

    pub fn get(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        let mut settings = lock(&self.settings);
        let mut new = settings.clone();
        change(&mut new);
        if let Some(path) = &self.path
            && *settings != new
        {
            write(path, &serde_json::to_vec_pretty(&new)?)?;
        }
        *settings = new;
        Ok(())
    }
}

/// Only the user can read the file.
pub fn write(path: &Path, json: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let temp = path.with_extension("tmp");
    // One that is there could have other permissions.
    let _ = fs::remove_file(&temp);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&temp)?;
    file.write_all(json)?;
    file.sync_all()?;
    drop(file);
    fs::rename(temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_kept_where_only_the_user_can_read_them() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("config");
        let file = SettingsFile::new(Some(folder.clone()));
        let tokens = [("a".to_owned(), "secret".to_owned())].into();
        let connections = Connections { port: 7, tokens };
        file.update(|settings| drop(settings.vaults.insert("/v".into(), connections.clone())))
            .unwrap();
        assert_eq!(read(&path(&folder)).vaults["/v"], connections);
        assert_eq!(SettingsFile::new(Some(folder.clone())).get(), file.get());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(path(&folder)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        fs::write(path(&folder), "damaged").unwrap();
        assert_eq!(read(&path(&folder)), Settings::default());
    }
}
