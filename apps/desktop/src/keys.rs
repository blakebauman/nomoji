//! Keys for models, kept in the system's keychain. They are never sent to the webview.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::thread;

use keyring::v1::{Entry, Error};

use crate::IDENTIFIER;
use crate::workspace::lock;

/// Each key is for one address, and nothing else ever gets it.
pub struct Keys {
    /// Tests must not use the keychain of whoever runs them.
    keychain: bool,
    /// Those that the keychain could not keep, until the app closes.
    kept: Mutex<BTreeMap<String, String>>,
}

/// Runs `action` where it can wait: on Linux it must not be on one of Tauri's threads.
fn wait<T: Send>(action: impl FnOnce() -> Result<T, Error> + Send) -> Result<T, Error> {
    thread::scope(|scope| scope.spawn(action).join()).unwrap_or(Err(Error::NoDefaultStore))
}

impl Keys {
    pub fn new(keychain: bool) -> Self {
        Self { keychain, kept: Mutex::default() }
    }

    /// Returns whether it outlives the app.
    pub fn set(&self, url: &str, key: &str) -> bool {
        let saved =
            self.keychain && wait(|| Entry::new(IDENTIFIER, url)?.set_password(key)).is_ok();
        match saved {
            true => lock(&self.kept).remove(url),
            false => lock(&self.kept).insert(url.to_owned(), key.to_owned()),
        };
        saved
    }

    pub fn get(&self, url: &str) -> Result<Option<String>, Error> {
        if let Some(key) = lock(&self.kept).get(url) {
            return Ok(Some(key.clone()));
        }
        if !self.keychain {
            return Ok(None);
        }
        match wait(|| Entry::new(IDENTIFIER, url)?.get_password()) {
            Ok(key) => Ok(Some(key)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Whether there is one only until the app closes.
    pub fn is_kept(&self, url: &str) -> bool {
        lock(&self.kept).contains_key(url)
    }

    pub fn remove(&self, url: &str) -> Result<(), Error> {
        lock(&self.kept).remove(url);
        if !self.keychain {
            return Ok(());
        }
        match wait(|| Entry::new(IDENTIFIER, url)?.delete_credential()) {
            Err(Error::NoEntry) | Ok(()) => Ok(()),
            Err(error) => Err(error),
        }
    }
}
