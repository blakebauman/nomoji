use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use nomoji_bindings::IpcError;
use nomoji_turn::{Session, SessionError, Trash};
use nomoji_vault::{WatchEvent, Watcher};

use crate::{SyncFailed, VaultChanged};

/// How long the disk must be quiet before checking it, so one save is not seen in pieces.
const SETTLE: Duration = Duration::from_millis(100);
/// How long a busy disk can put off the check.
const MAX_SETTLE: Duration = Duration::from_secs(1);
const IDLE_CHECK: Duration = Duration::from_secs(10);

/// The open vault, if any.
pub struct Workspace {
    open: Arc<Mutex<Option<Open>>>,
    trash: Trash,
    pick: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    events: Arc<Events>,
}

struct Open {
    session: Session,
    _watcher: Watcher,
}

struct Events {
    changed: Box<dyn Fn(VaultChanged) + Send + Sync>,
    failed: Box<dyn Fn(SyncFailed) + Send + Sync>,
}

impl Workspace {
    pub fn new(
        trash: Trash,
        pick: impl Fn() -> Option<PathBuf> + Send + Sync + 'static,
        changed: impl Fn(VaultChanged) + Send + Sync + 'static,
        failed: impl Fn(SyncFailed) + Send + Sync + 'static,
    ) -> Self {
        let events = Arc::new(Events { changed: Box::new(changed), failed: Box::new(failed) });
        Self { open: Arc::default(), trash, pick: Box::new(pick), events }
    }

    /// Asks the user for a folder.
    pub fn pick(&self) -> Option<PathBuf> {
        (self.pick)()
    }

    /// Opens a vault, closing any other.
    pub fn open(&self, root: &Path) -> Result<(), IpcError> {
        self.close();
        let mut open = lock(&self.open);
        let session = Session::open_with_trash(root, self.trash)?;
        let (send, receive) = mpsc::channel();
        // Sending fails only once the vault is closed.
        let watcher = session.vault().watch(move |event| drop(send.send(event)))?;
        *open = Some(Open { session, _watcher: watcher });
        let (target, events) = (Arc::downgrade(&self.open), self.events.clone());
        thread::spawn(move || follow(&receive, &target, &events));
        Ok(())
    }

    pub fn close(&self) {
        if let Some(mut open) = lock(&self.open).take()
            && let Err(error) = open.session.end_turn()
        {
            // The journal lets the next open finish the turn.
            (self.events.failed)(SyncFailed { message: error.to_string() });
        }
    }

    /// Runs `action` on the open vault.
    pub fn with<T, E: Into<IpcError>>(
        &self,
        action: impl FnOnce(&mut Session) -> Result<T, E>,
    ) -> Result<T, IpcError> {
        let mut open = lock(&self.open);
        let open = open.as_mut().ok_or_else(IpcError::no_vault)?;
        action(&mut open.session).map_err(Into::into)
    }
}

/// Keeps a vault in step with the disk until it is closed.
fn follow(receive: &Receiver<WatchEvent>, target: &Weak<Mutex<Option<Open>>>, events: &Events) {
    loop {
        let changed = match receive.recv_timeout(IDLE_CHECK) {
            Ok(_) => {
                let started = Instant::now();
                while started.elapsed() < MAX_SETTLE && receive.recv_timeout(SETTLE).is_ok() {}
                true
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        let Some(target) = target.upgrade() else { return };
        let result = match lock(&target).as_mut() {
            Some(open) => check(&mut open.session, changed),
            None => return,
        };
        match result {
            Ok(paths) if paths.is_empty() => {}
            Ok(paths) => (events.changed)(VaultChanged { paths }),
            Err(error) => (events.failed)(SyncFailed { message: error.to_string() }),
        }
    }
}

fn check(session: &mut Session, changed: bool) -> Result<Vec<String>, SessionError> {
    session.end_idle_turn()?;
    let paths = if changed { session.sync()? } else { Vec::new() };
    Ok(paths.iter().map(ToString::to_string).collect())
}

/// A panic elsewhere leaves nothing half-done here that the vault's own journal does not cover.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
