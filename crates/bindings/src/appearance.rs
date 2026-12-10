use serde::{Deserialize, Serialize};
use specta::Type;

/// How NOMOJI looks in a vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub theme: Theme,
    /// In pixels.
    #[serde(default = "text_size")]
    pub text_size: u32,
    #[serde(default = "line_width")]
    pub line_width: u32,
    #[serde(default = "spell_check")]
    pub spell_check: bool,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// As the computer is set.
    #[default]
    System,
    Light,
    Dark,
    CadmiumLight,
    Graphite,
    Ulysses,
    CadmiumDark,
    MaterialDark,
    OneDark,
}

fn text_size() -> u32 {
    15
}

fn line_width() -> u32 {
    720
}

fn spell_check() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: Theme::default(),
            text_size: text_size(),
            line_width: line_width(),
            spell_check: spell_check(),
        }
    }
}

impl Settings {
    /// Keeps the sizes usable, whatever someone has put in the file.
    pub fn limited(self) -> Self {
        Self {
            text_size: self.text_size.clamp(10, 32),
            line_width: self.line_width.clamp(400, 2000),
            ..self
        }
    }
}

/// A CSS file of the user's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SnippetInfo {
    pub name: String,
    pub css: String,
}

/// How the window is arranged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LayoutInfo {
    pub root: LayoutNode,
    /// Which pane is in use, counting from 0.
    pub active: u32,
    pub sidebar: bool,
    /// What is shown beside the note, if anything.
    pub details: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LayoutNode {
    Pane {
        tabs: Vec<String>,
        active: Option<String>,
    },
    Split {
        /// Whether one is above the other.
        vertical: bool,
        children: Vec<LayoutNode>,
        /// How much each gets, relative to the others.
        sizes: Vec<u32>,
    },
}

/// What an embed shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum EmbedInfo {
    Note {
        path: String,
        text: String,
    },
    Image {
        path: String,
        /// Such as `image/png`.
        media: String,
        /// In base64.
        data: String,
    },
    /// Something that cannot be shown.
    File {
        path: String,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_can_be_incomplete_or_absurd() {
        let read = |json| serde_json::from_str::<Settings>(json).map(Settings::limited);
        assert_eq!(read("{}").unwrap(), Settings::default());
        let absurd = read(r#"{"textSize": 4000000, "theme": "dark", "other": 1}"#).unwrap();
        assert_eq!((absurd.text_size, absurd.theme), (32, Theme::Dark));
    }
}
