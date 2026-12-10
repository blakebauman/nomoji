//! Changes to the text of a note.

use nomoji_index::split_frontmatter;
use serde_json::Value;

use crate::ToolError;

/// Replaces `find`, which must be there once. If it is empty, adds to the end.
pub fn replace(text: &str, find: &str, with: &str) -> Result<String, ToolError> {
    if find.is_empty() {
        return Ok(append(text, with));
    }
    let Some(start) = text.find(find) else {
        return Err(ToolError::TextNotFound(short(find)));
    };
    // The next can overlap this one.
    let next = start + find.chars().next().map_or(1, char::len_utf8);
    if text[next..].contains(find) {
        return Err(ToolError::TextNotUnique(short(find)));
    }
    Ok([&text[..start], with, &text[start + find.len()..]].concat())
}

/// Adds lines to the end.
pub fn append(text: &str, lines: &str) -> String {
    let gap = if text.is_empty() || text.ends_with('\n') { "" } else { newline(text) };
    [text, gap, lines].concat()
}

fn short(text: &str) -> String {
    match text.char_indices().nth(80) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// Sets a key in the frontmatter, or removes it if `value` is null.
pub fn set_frontmatter(text: &str, key: &str, value: &Value) -> Result<String, ToolError> {
    let allowed = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | ' ');
    if key.trim() != key || key.is_empty() || key.starts_with('-') || !key.chars().all(allowed) {
        return Err(ToolError::BadArguments(format!("not a key for frontmatter: {key:?}")));
    }
    let end = newline(text);
    // JSON is YAML too.
    let line = if value.is_null() { String::new() } else { format!("{key}: {value}{end}") };
    let (frontmatter, body) = split_frontmatter(text);
    let Some(yaml) = frontmatter else {
        return Ok(match line.is_empty() {
            true => text.to_owned(),
            false => [&format!("---{end}{line}---{end}"), text].concat(),
        });
    };
    let mut lines = Vec::new();
    let (mut replaced, mut inside) = (false, false);
    for old in yaml.split_inclusive('\n') {
        // What belongs to a key is indented, or is a list.
        let belongs = old.starts_with([' ', '\t', '-']) && !old.trim().is_empty();
        if belongs && inside {
            continue;
        }
        let name = old.split_once(':').map(|(name, _)| name.trim().trim_matches(['"', '\'']));
        inside = !belongs && name == Some(key);
        if !inside {
            lines.push(old);
        } else if !replaced {
            replaced = true;
            lines.push(&line);
        }
    }
    if !replaced {
        lines.push(&line);
    }
    // The yaml starts after the first line, and the body after the closing one.
    let open = text.find('\n').map_or(0, |at| at + 1);
    let close = &text[open + yaml.len()..text.len() - body.len()];
    Ok([&text[..open], &lines.concat(), close, body].concat())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn replaces_text_that_is_there_once() {
        assert_eq!(replace("one two", "two", "2").unwrap(), "one 2");
        assert_eq!(replace("one", "", "two").unwrap(), "one\ntwo");
        assert_eq!(replace("one\r\nx", "", "two").unwrap(), "one\r\nx\r\ntwo");
        assert_eq!(replace("", "", "two").unwrap(), "two");
        assert!(matches!(replace("one", "x", ""), Err(ToolError::TextNotFound(_))));
        for (text, find) in [("a a", "a"), ("aaa", "aa"), ("ééé", "éé")] {
            assert!(matches!(replace(text, find, ""), Err(ToolError::TextNotUnique(_))), "{text}");
        }
    }

    #[test]
    fn sets_frontmatter_and_leaves_the_rest() {
        let set = |text: &str, key: &str, value| set_frontmatter(text, key, &value).unwrap();
        assert_eq!(set("Body", "a", json!("x: y")), "---\na: \"x: y\"\n---\nBody");
        assert_eq!(set("Body", "a", json!(null)), "Body");
        let note = "---\n# Why\na: 1\ntags:\n  - x\n- y\n\nb: 2\n---\nBody a: 3\n";
        assert_eq!(
            set(note, "tags", json!(["p", "q"])),
            "---\n# Why\na: 1\ntags: [\"p\",\"q\"]\n\nb: 2\n---\nBody a: 3\n"
        );
        assert_eq!(set(note, "tags", json!(null)), "---\n# Why\na: 1\n\nb: 2\n---\nBody a: 3\n");
        assert_eq!(
            set("---\r\na: 1\r\n---\r\nB", "b", json!(2)),
            "---\r\na: 1\r\nb: 2\r\n---\r\nB"
        );
        for key in ["", "a:", "a\nb", "---", " a", "#a"] {
            assert!(set_frontmatter("Body", key, &json!(1)).is_err(), "{key:?}");
        }
    }
}
