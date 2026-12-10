use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::thread;
use std::time::Duration;

use nomoji_bindings::IpcError;
use nomoji_index::{Index, IndexError};
use nomoji_vault::{Vault, VaultPath};

use crate::workspace::lock;

/// How long to wait for more changes before reading them.
const SETTLE: Duration = Duration::from_millis(100);

/// The index of an open vault, kept in step with it by a thread.
pub struct Indexer {
    state: Mutex<State>,
    built: Condvar,
    /// Changes the index has yet to read.
    pending: Mutex<BTreeSet<VaultPath>>,
    wake: Sender<()>,
    closed: AtomicBool,
}

enum State {
    Building,
    Ready(Box<Index>),
    Failed(String),
}

impl Indexer {
    /// Starts reading a vault. `on_change` is called whenever queries may have new results, or
    /// with why indexing failed.
    pub fn start(
        vault: Vault,
        on_change: impl Fn(Result<(), String>) + Send + 'static,
    ) -> Arc<Self> {
        let (wake, woken) = mpsc::channel();
        let indexer = Arc::new(Self {
            state: Mutex::new(State::Building),
            built: Condvar::new(),
            pending: Mutex::default(),
            wake,
            closed: AtomicBool::new(false),
        });
        let (builder, target) = (indexer.clone(), Arc::downgrade(&indexer));
        thread::spawn(move || {
            let result = Index::build(&vault, &|| !builder.closed.load(Ordering::Relaxed));
            let result = builder.finish(result);
            if builder.closed.load(Ordering::Relaxed) {
                return;
            }
            drop(builder);
            on_change(result);
            follow(&woken, &target, &on_change);
        });
        indexer
    }

    fn finish(&self, result: Result<Index, IndexError>) -> Result<(), String> {
        let mut state = lock(&self.state);
        let result = match result {
            Ok(index) => {
                *state = State::Ready(Box::new(index));
                Ok(())
            }
            Err(error) => {
                *state = State::Failed(error.to_string());
                Err(error.to_string())
            }
        };
        self.built.notify_all();
        result
    }

    /// Stops any reading that is still going on.
    pub fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
    }

    /// Has the index read files again.
    pub fn add(&self, changed: BTreeSet<VaultPath>) {
        if !changed.is_empty() {
            lock(&self.pending).extend(changed);
            // The thread ends only if indexing does.
            let _ = self.wake.send(());
        }
    }

    /// Runs `query` once the index is up to date.
    pub fn with<T>(
        &self,
        query: impl FnOnce(&Index) -> Result<T, IndexError>,
    ) -> Result<T, IpcError> {
        let mut state = lock(&self.state);
        loop {
            match &mut *state {
                State::Ready(index) => {
                    let pending = std::mem::take(&mut *lock(&self.pending));
                    if !pending.is_empty() {
                        index.update(&pending)?;
                    }
                    return Ok(query(index)?);
                }
                State::Failed(message) => return Err(IpcError::other(message)),
                State::Building => {
                    state = self.built.wait(state).unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }
}

/// Reads changes as they come, until the vault is closed.
fn follow(woken: &Receiver<()>, target: &Weak<Indexer>, on_change: &impl Fn(Result<(), String>)) {
    while woken.recv().is_ok() {
        while woken.recv_timeout(SETTLE).is_ok() {}
        let Some(indexer) = target.upgrade() else { return };
        let result = indexer.with(|_| Ok(()));
        drop(indexer);
        on_change(result.map_err(|error| error.message));
    }
}
