use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use nomoji_agents::{Host, ToolError};
use nomoji_bindings::{IpcError, IpcErrorKind};
use nomoji_index::{Index, IndexError};
use nomoji_turn::{Edit, History, Progress, Session, SessionError, Trash};
use nomoji_vault::{Vault, VaultError, VaultPath, WatchEvent, Watcher};

use crate::indexer::Indexer;
use crate::{OpenProgress, SyncFailed, VaultChanged};

/// How long the disk must be quiet before checking it, so one save is not seen in pieces.
const SETTLE: Duration = Duration::from_millis(100);
/// How long a busy disk can put off the check.
const MAX_SETTLE: Duration = Duration::from_secs(1);
/// How often to try a move again when the notes it edits keep changing.
const MOVE_ATTEMPTS: usize = 3;
const IDLE_CHECK: Duration = Duration::from_secs(10);

/// The open vault, if any.
pub struct Workspace {
    open: Arc<Mutex<Option<Open>>>,
    /// Set while a vault is being opened. Holding true cancels it.
    opening: Mutex<Option<Arc<AtomicBool>>>,
    trash: Trash,
    large_folder: usize,
    pick: Box<dyn Fn() -> Option<PathBuf> + Send + Sync>,
    events: Arc<Events>,
}

struct Open {
    session: Session,
    indexer: Arc<Indexer>,
    history: Arc<Latch>,
    _watcher: Watcher,
}

impl Open {
    /// Runs `action`, then has the index read whatever it changed.
    fn with<T>(&mut self, events: &Events, action: impl FnOnce(&mut Session) -> T) -> T {
        self.with_changes(events, action).0
    }

    /// As `with`, for an action by or for an agent, which the UI has to be told of.
    fn with_agent<T>(&mut self, events: &Events, action: impl FnOnce(&mut Session) -> T) -> T {
        let (result, changed) = self.with_changes(events, action);
        if !changed.is_empty() {
            let paths = changed.iter().map(ToString::to_string).collect();
            (events.changed)(VaultChanged { paths });
        }
        result
    }

    fn with_changes<T>(
        &mut self,
        events: &Events,
        action: impl FnOnce(&mut Session) -> T,
    ) -> (T, BTreeSet<VaultPath>) {
        let history = self.session.history_version();
        let result = action(&mut self.session);
        if self.session.history_version() != history {
            (events.history)();
        }
        let changed = self.session.take_changed();
        self.indexer.add(changed.clone());
        (result, changed)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        self.indexer.close();
        self.history.open();
    }
}

/// Something to wait for.
#[derive(Default)]
struct Latch {
    ready: Mutex<bool>,
    changed: Condvar,
}

impl Latch {
    fn open(&self) {
        *lock(&self.ready) = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let ready = lock(&self.ready);
        drop(self.changed.wait_while(ready, |ready| !*ready));
    }
}

pub struct Events {
    pub changed: Box<dyn Fn(VaultChanged) + Send + Sync>,
    pub failed: Box<dyn Fn(SyncFailed) + Send + Sync>,
    pub progress: Box<dyn Fn(OpenProgress) + Send + Sync>,
    /// Queries may have new results.
    pub indexed: Box<dyn Fn() + Send + Sync>,
    /// Turns have begun, ended or been reviewed.
    pub history: Box<dyn Fn() + Send + Sync>,
}

impl Workspace {
    pub fn new(
        trash: Trash,
        large_folder: usize,
        pick: impl Fn() -> Option<PathBuf> + Send + Sync + 'static,
        events: Events,
    ) -> Self {
        Self {
            open: Arc::default(),
            opening: Mutex::default(),
            trash,
            large_folder,
            pick: Box::new(pick),
            events: Arc::new(events),
        }
    }

    /// Asks the user for a folder.
    pub fn pick(&self) -> Option<PathBuf> {
        (self.pick)()
    }

    /// Opens a vault, closing any other. Other commands can run meanwhile.
    pub fn open(&self, root: &Path, allow_large: bool) -> Result<(), IpcError> {
        let opening = Opening::start(&self.opening)?;
        let mut on_progress = |Progress { done, total }: Progress| {
            (self.events.progress)(OpenProgress { done: count(done), total: total.map(count) });
            !opening.cancelled()
        };
        if !allow_large && self.is_large(root, &mut on_progress)? {
            return Err(IpcError::large_folder());
        }
        self.close();
        let session = Session::open_with_progress(root, self.trash, &mut on_progress)?;
        let (send, receive) = mpsc::channel();
        // Sending fails only once the vault is closed.
        let watcher = session.vault().watch(move |event| drop(send.send(event)))?;
        if opening.cancelled() {
            return Err(IpcError::cancelled());
        }
        let events = self.events.clone();
        let indexer = Indexer::start(session.vault().clone(), move |result| match result {
            Ok(()) => (events.indexed)(),
            Err(message) => (events.failed)(SyncFailed { message }),
        });
        let vault = session.vault().clone();
        let history = Arc::new(Latch::default());
        let ready = history.clone();
        *lock(&self.open) = Some(Open { session, indexer, history, _watcher: watcher });
        let target = Arc::downgrade(&self.open);
        thread::spawn(move || read_history(&vault, &ready, &target));
        let (target, events) = (Arc::downgrade(&self.open), self.events.clone());
        thread::spawn(move || follow(&receive, &target, &events));
        Ok(())
    }

    pub fn cancel_open(&self) {
        if let Some(cancelled) = &*lock(&self.opening) {
            cancelled.store(true, Ordering::Relaxed);
        }
    }

    /// Whether a folder that has not been a vault before has a lot of files. Writes nothing to it.
    fn is_large(
        &self,
        root: &Path,
        on_progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<bool, IpcError> {
        let vault = Vault::open(root)?;
        if Session::has_opened(&vault)? {
            return Ok(false);
        }
        let mut large = false;
        let scan = vault.scan_with(&mut |found| {
            large = found > self.large_folder;
            !large && on_progress(Progress { done: found, total: None })
        });
        match scan {
            Err(VaultError::Cancelled) if large => Ok(true),
            Err(error) => Err(error.into()),
            Ok(_) => Ok(false),
        }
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
        open.with(&self.events, action).map_err(Into::into)
    }

    /// As `with`, for an action that needs the history. Other commands can run while it is read.
    pub fn with_history<T, E: Into<IpcError>>(
        &self,
        action: impl FnOnce(&mut Session) -> Result<T, E>,
    ) -> Result<T, IpcError> {
        let history = lock(&self.open).as_ref().map(|open| open.history.clone());
        history.ok_or_else(IpcError::no_vault)?.wait();
        self.with(action)
    }

    /// As `with`, for what the user decides about an agent.
    pub fn with_agent<T, E: Into<IpcError>>(
        &self,
        action: impl FnOnce(&mut Session) -> Result<T, E>,
    ) -> Result<T, IpcError> {
        let mut open = lock(&self.open);
        let open = open.as_mut().ok_or_else(IpcError::no_vault)?;
        open.with_agent(&self.events, action).map_err(Into::into)
    }

    /// The open vault, for agents.
    pub fn agent_access(&self) -> Option<AgentAccess> {
        let open = lock(&self.open);
        let found = open.as_ref()?;
        Some(AgentAccess {
            root: found.session.vault().root().to_owned(),
            open: Arc::downgrade(&self.open),
            history: found.history.clone(),
            events: self.events.clone(),
        })
    }

    /// Asks the index something. Other commands can run meanwhile.
    pub fn index<T>(
        &self,
        query: impl FnOnce(&Index) -> Result<T, IndexError>,
    ) -> Result<T, IpcError> {
        let indexer = match &*lock(&self.open) {
            Some(open) => open.indexer.clone(),
            None => return Err(IpcError::no_vault()),
        };
        indexer.with(query)
    }

    /// Moves a file or folder. Returns the notes whose links should have been updated but were
    /// not, because another program changed them.
    pub fn move_entry(
        &self,
        from: &VaultPath,
        to: &VaultPath,
        update_links: bool,
    ) -> Result<Vec<VaultPath>, IpcError> {
        let mut attempt = 1;
        loop {
            let mut edits = Vec::new();
            if update_links {
                for edit in self.index(|index| Ok(index.plan_move(from, to)))?.edits {
                    let (path, expected, content) = (edit.path, edit.expected, edit.content);
                    edits.push(Edit { path, expected, content });
                }
            }
            match self.with(|session| session.move_entry(from, to, &edits)) {
                Err(error) if error.kind == IpcErrorKind::Stale && attempt < MOVE_ATTEMPTS => {
                    attempt += 1;
                }
                result => return result,
            }
        }
    }
}

/// Lets agents use one vault, for as long as it is open.
#[derive(Clone)]
pub struct AgentAccess {
    pub root: PathBuf,
    open: Weak<Mutex<Option<Open>>>,
    /// Tells this vault from whichever is opened next.
    history: Arc<Latch>,
    events: Arc<Events>,
}

impl AgentAccess {
    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.history, &other.history)
    }

    fn with<T>(&self, action: impl FnOnce(&mut Open) -> T) -> Result<T, ToolError> {
        self.history.wait();
        let target = self.open.upgrade().ok_or(ToolError::NoVault)?;
        let mut open = lock(&target);
        match open.as_mut() {
            Some(open) if Arc::ptr_eq(&open.history, &self.history) => Ok(action(open)),
            _ => Err(ToolError::NoVault),
        }
    }
}

impl Host for AgentAccess {
    fn with_session(&self, action: &mut dyn FnMut(&mut Session)) -> Result<(), ToolError> {
        self.with(|open| open.with_agent(&self.events, action))
    }

    fn with_index(&self, query: &mut dyn FnMut(&Index)) -> Result<(), ToolError> {
        let indexer = self.with(|open| open.indexer.clone())?;
        let result = indexer.with(|index| {
            query(index);
            Ok(())
        });
        result.map_err(|error| ToolError::Index(error.message))
    }
}

/// A vault being opened. Only one can be at a time.
struct Opening<'a> {
    slot: &'a Mutex<Option<Arc<AtomicBool>>>,
    cancelled: Arc<AtomicBool>,
}

impl<'a> Opening<'a> {
    fn start(slot: &'a Mutex<Option<Arc<AtomicBool>>>) -> Result<Self, IpcError> {
        let mut current = lock(slot);
        if current.is_some() {
            return Err(IpcError::opening());
        }
        let cancelled = Arc::new(AtomicBool::new(false));
        *current = Some(cancelled.clone());
        Ok(Self { slot, cancelled })
    }

    fn cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Relaxed)
    }
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        *lock(self.slot) = None;
    }
}

fn count(files: usize) -> u32 {
    files.try_into().unwrap_or(u32::MAX)
}

fn read_history(vault: &Vault, ready: &Arc<Latch>, target: &Weak<Mutex<Option<Open>>>) {
    // If this fails, whatever needs the history tries again, and can say so.
    if let Ok(history) = History::read(vault)
        && let Some(target) = target.upgrade()
        && let Some(open) = lock(&target).as_mut()
        // Another vault may be open by now.
        && Arc::ptr_eq(&open.history, ready)
    {
        open.session.set_history(history);
    }
    ready.open();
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
            Some(open) => open.with(events, |session| check(session, changed)),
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
    session.tick()?;
    let paths = if changed { session.sync()? } else { Vec::new() };
    Ok(paths.iter().map(ToString::to_string).collect())
}

/// A panic elsewhere leaves nothing half-done here that the vault's own journal does not cover.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use nomoji_bindings::IpcErrorKind;

    use super::*;

    fn workspace(progress: impl Fn() + Send + Sync + 'static) -> Workspace {
        let events = Events {
            changed: Box::new(|_| {}),
            failed: Box::new(|_| {}),
            progress: Box::new(move |_| progress()),
            indexed: Box::new(|| {}),
            history: Box::new(|| {}),
        };
        Workspace::new(|_| Ok(()), 2, || None, events)
    }

    fn folder(files: usize) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for index in 0..files {
            fs::write(dir.path().join(format!("{index}.md")), "").unwrap();
        }
        dir
    }

    #[test]
    fn a_large_folder_needs_confirmation_only_the_first_time() {
        let (large, small) = (folder(4), folder(2));
        let workspace = workspace(|| {});
        workspace.open(small.path(), false).unwrap();

        let error = workspace.open(large.path(), false).unwrap_err();
        assert_eq!(error.kind, IpcErrorKind::LargeFolder);
        assert!(!large.path().join(".nomoji").exists());
        // The vault that was open still is.
        assert!(workspace.with(|session| session.sync()).is_ok());

        workspace.open(large.path(), true).unwrap();
        workspace.close();
        workspace.open(large.path(), false).unwrap();
    }

    #[test]
    fn opening_blocks_no_other_command_and_can_be_cancelled() {
        let dir = folder(2);
        let (reached, at_progress) = mpsc::channel();
        let (resume, paused) = mpsc::channel::<()>();
        let (reached, paused) = (Mutex::new(Some(reached)), Mutex::new(paused));
        let workspace = workspace(move || {
            // Pauses the first time only.
            if let Some(reached) = lock(&reached).take() {
                reached.send(()).unwrap();
                lock(&paused).recv().unwrap();
            }
        });
        thread::scope(|scope| {
            let opening = scope.spawn(|| workspace.open(dir.path(), true));
            at_progress.recv().unwrap();
            let other = workspace.with(|session| session.sync()).unwrap_err();
            assert_eq!(other.kind, IpcErrorKind::NoVault);
            let second = workspace.open(dir.path(), true).unwrap_err();
            assert_eq!(second, IpcError::opening());
            workspace.cancel_open();
            resume.send(()).unwrap();
            let error = opening.join().unwrap().unwrap_err();
            assert_eq!(error.kind, IpcErrorKind::Cancelled);
        });
        workspace.open(dir.path(), true).unwrap();
    }
}
