use std::path::Path;

use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher as _};

use crate::{Vault, VaultError, VaultPath};

/// A hint that the disk may have changed. Systems merge and drop events, so compare content
/// before acting on one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WatchEvent {
    Changed(VaultPath),
    /// Anything may have changed.
    Rescan,
}

/// Watches a vault until dropped.
#[derive(Debug)]
pub struct Watcher {
    _inner: RecommendedWatcher,
}

impl Vault {
    /// Calls `on_event` from another thread, including for this process's own writes.
    pub fn watch(
        &self,
        on_event: impl Fn(WatchEvent) + Send + 'static,
    ) -> Result<Watcher, VaultError> {
        let root = self.root().to_owned();
        let mut inner = notify::recommended_watcher(move |event: notify::Result<Event>| {
            translate(&root, event).into_iter().for_each(&on_event);
        })?;
        inner.watch(self.root(), RecursiveMode::Recursive)?;
        Ok(Watcher { _inner: inner })
    }
}

fn translate(root: &Path, event: notify::Result<Event>) -> Vec<WatchEvent> {
    let Ok(event) = event else { return vec![WatchEvent::Rescan] };
    if event.need_rescan() {
        return vec![WatchEvent::Rescan];
    }
    if matches!(event.kind, EventKind::Access(_)) {
        return Vec::new();
    }
    event
        .paths
        .iter()
        .filter_map(|path| VaultPath::from_fs(root, path))
        .filter(|path| !path.is_hidden())
        .map(WatchEvent::Changed)
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    use super::*;

    #[test]
    fn reports_visible_changes_only() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let (send, receive) = mpsc::channel();
        let _watcher = vault.watch(move |event| send.send(event).unwrap_or(())).unwrap();

        std::fs::create_dir(dir.path().join(".git")).unwrap();
        std::fs::write(dir.path().join(".git/HEAD"), "x").unwrap();
        std::fs::write(dir.path().join("note.md"), "text").unwrap();

        let expected = WatchEvent::Changed(VaultPath::new("note.md").unwrap());
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let event = receive.recv_timeout(deadline.saturating_duration_since(Instant::now()));
            match event.unwrap() {
                event if event == expected => break,
                WatchEvent::Changed(path) => panic!("unexpected change to {path}"),
                WatchEvent::Rescan => {}
            }
        }
    }

    #[test]
    fn errors_ask_for_a_rescan() {
        let error = Err(notify::Error::generic("queue overflow"));
        assert_eq!(translate(Path::new("/vault"), error), [WatchEvent::Rescan]);
    }
}
