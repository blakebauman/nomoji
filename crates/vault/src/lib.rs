//! Vault scanning, watching, path normalization and atomic file access.

use thiserror::Error;

/// A `/`-separated path relative to the vault root. It cannot point outside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VaultPath(String);

#[derive(Debug, Error, PartialEq, Eq)]
pub enum VaultPathError {
    #[error("path is empty")]
    Empty,
    #[error("path must be relative to the vault: {0}")]
    Absolute(String),
    #[error("path leaves the vault: {0}")]
    Escapes(String),
}

impl VaultPath {
    pub fn new(raw: &str) -> Result<Self, VaultPathError> {
        let normalized = raw.replace('\\', "/");
        let has_drive = normalized.as_bytes().get(1) == Some(&b':');
        if normalized.starts_with('/') || has_drive {
            return Err(VaultPathError::Absolute(raw.to_owned()));
        }
        let mut parts = Vec::new();
        for part in normalized.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(VaultPathError::Escapes(raw.to_owned())),
                part => parts.push(part),
            }
        }
        if parts.is_empty() {
            return Err(VaultPathError::Empty);
        }
        Ok(Self(parts.join("/")))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_separators_and_rejects_paths_outside_the_vault() {
        assert_eq!(VaultPath::new(r"Projects\.\A.md").unwrap().as_str(), "Projects/A.md");
        assert_eq!(VaultPath::new("./"), Err(VaultPathError::Empty));
        for path in ["/etc/passwd", r"C:\A.md", r"\\server\A.md"] {
            assert_eq!(VaultPath::new(path), Err(VaultPathError::Absolute(path.into())));
        }
        assert_eq!(VaultPath::new("a/../../b"), Err(VaultPathError::Escapes("a/../../b".into())));
    }
}
