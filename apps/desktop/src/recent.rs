use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

const LIMIT: usize = 8;

/// The vaults opened most recently, kept in a file that other programs do not need to understand.
pub struct Recent {
    /// `None` if the system has nowhere to keep it.
    file: Mutex<Option<PathBuf>>,
}

impl Recent {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self { file: Mutex::new(folder.map(|folder| folder.join("recent-vaults.json"))) }
    }

    /// The vaults that still exist, newest first.
    pub fn list(&self) -> Vec<PathBuf> {
        let file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let mut vaults = file.as_deref().map(read).unwrap_or_default();
        vaults.retain(|vault| vault.is_dir());
        vaults
    }

    /// Puts `vault` first. Failing only leaves it off the list, so nothing reports that.
    pub fn add(&self, vault: &Path) {
        let file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(file) = file.as_deref() else { return };
        // Keeps vaults that are missing, since a disk may only be unplugged.
        let mut vaults = read(file);
        vaults.retain(|other| other != vault);
        vaults.insert(0, vault.to_owned());
        vaults.truncate(LIMIT);
        let _ = write(file, &vaults);
    }
}

fn read(file: &Path) -> Vec<PathBuf> {
    let json = fs::read(file).unwrap_or_default();
    serde_json::from_slice(&json).unwrap_or_default()
}

fn write(file: &Path, vaults: &[PathBuf]) -> std::io::Result<()> {
    let temp = file.with_extension("tmp");
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(&temp, serde_json::to_vec(vaults)?)?;
    fs::rename(temp, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_existing_vaults_once_and_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("not/made/yet");
        let [a, b] = ["a", "b"].map(|name| dir.path().join(name));
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let recent = Recent::new(Some(config.clone()));
        assert!(recent.list().is_empty());
        for vault in [&a, &b, &a] {
            recent.add(vault);
        }
        assert_eq!(Recent::new(Some(config.clone())).list(), [a.clone(), b.clone()]);
        fs::remove_dir(&a).unwrap();
        assert_eq!(recent.list(), [b]);

        fs::write(config.join("recent-vaults.json"), "damaged").unwrap();
        assert!(recent.list().is_empty());
    }

    #[test]
    fn forgets_the_oldest() {
        let dir = tempfile::tempdir().unwrap();
        let recent = Recent::new(Some(dir.path().join("config")));
        for index in 0..=LIMIT {
            let vault = dir.path().join(index.to_string());
            fs::create_dir(&vault).unwrap();
            recent.add(&vault);
        }
        let vaults = recent.list();
        assert_eq!(vaults.len(), LIMIT);
        assert!(!vaults.contains(&dir.path().join("0")));
    }
}
