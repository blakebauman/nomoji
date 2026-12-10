//! Types that cross the IPC boundary. `packages/ipc` is generated from them.

use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

impl AppInfo {
    pub fn current() -> Self {
        Self { name: "NOMOJI".to_owned(), version: env!("CARGO_PKG_VERSION").to_owned() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_workspace_version() {
        let info = AppInfo::current();
        assert_eq!((info.name.as_str(), info.version.as_str()), ("NOMOJI", "0.0.0"));
    }
}
