use std::fmt;
use std::path::Path;

use thiserror::Error;

/// A `/`-separated path relative to the vault root. It cannot point outside the vault or into
/// `.nomoji/`.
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
    #[error("path is inside NOMOJI's own folder: {0}")]
    Reserved(String),
    #[error("path is not valid on this system: {0}")]
    Invalid(String),
}

impl VaultPath {
    pub fn new(raw: &str) -> Result<Self, VaultPathError> {
        // A backslash is a separator on Windows and an ordinary character elsewhere.
        let normalized = if cfg!(windows) { raw.replace('\\', "/") } else { raw.to_owned() };
        if normalized.starts_with('/') {
            return Err(VaultPathError::Absolute(raw.to_owned()));
        }
        let mut parts = Vec::new();
        for part in normalized.split('/') {
            match part {
                "" | "." => {}
                ".." => return Err(VaultPathError::Escapes(raw.to_owned())),
                // A colon selects a drive or an alternate stream, and Windows drops trailing dots
                // and spaces, so `.nomoji.` would reach `.nomoji`.
                part if cfg!(windows) && (part.contains(':') || part.ends_with(['.', ' '])) => {
                    return Err(VaultPathError::Invalid(raw.to_owned()));
                }
                part if part.contains('\0') => {
                    return Err(VaultPathError::Invalid(raw.to_owned()));
                }
                part => parts.push(part),
            }
        }
        match parts.first() {
            None => Err(VaultPathError::Empty),
            Some(first) if first.eq_ignore_ascii_case(".nomoji") => {
                Err(VaultPathError::Reserved(raw.to_owned()))
            }
            Some(_) => Ok(Self(parts.join("/"))),
        }
    }

    /// Converts a filesystem path under `root`. `None` if it has no vault equivalent.
    pub(crate) fn from_fs(root: &Path, path: &Path) -> Option<Self> {
        let parts: Option<Vec<&str>> =
            path.strip_prefix(root).ok()?.iter().map(|part| part.to_str()).collect();
        Self::new(&parts?.join("/")).ok()
    }

    /// Whether any part starts with a dot, as in `.git/config`.
    pub(crate) fn is_hidden(&self) -> bool {
        self.0.split('/').any(|part| part.starts_with('.'))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The file or folder's own name.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or(&self.0)
    }

    /// The folder this is in, or `""` at the top of the vault.
    pub fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }

    /// Whether this is a Markdown note.
    pub fn is_note(&self) -> bool {
        self.0.len() > 3
            && self.0.is_char_boundary(self.0.len() - 3)
            && self.0[self.0.len() - 3..].eq_ignore_ascii_case(".md")
    }

    /// The name people see: notes hide their extension.
    pub fn title(&self) -> &str {
        let name = self.name();
        if self.is_note() { &name[..name.len() - 3] } else { name }
    }
}

impl fmt::Display for VaultPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_rejects_paths_outside_the_vault() {
        assert_eq!(VaultPath::new("Projects//./A.md").unwrap().as_str(), "Projects/A.md");
        assert_eq!(VaultPath::new("./"), Err(VaultPathError::Empty));
        assert_eq!(VaultPath::new("/etc"), Err(VaultPathError::Absolute("/etc".into())));
        assert_eq!(VaultPath::new("a/../../b"), Err(VaultPathError::Escapes("a/../../b".into())));
        assert!(matches!(VaultPath::new(".NoMoji/x"), Err(VaultPathError::Reserved(_))));
        assert!(VaultPath::new("notes/.nomoji").is_ok());
    }

    #[cfg(not(windows))]
    #[test]
    fn keeps_characters_that_are_only_special_on_windows() {
        assert_eq!(VaultPath::new(r"a\b: c.md").unwrap().as_str(), r"a\b: c.md");
    }

    #[cfg(windows)]
    #[test]
    fn handles_windows_separators_drives_and_trailing_dots() {
        assert_eq!(VaultPath::new(r"a\b.md").unwrap().as_str(), "a/b.md");
        for path in [r"C:\a.md", "a.md:stream", ".nomoji./x", "a "] {
            assert!(matches!(VaultPath::new(path), Err(VaultPathError::Invalid(_))), "{path}");
        }
    }
}
