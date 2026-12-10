//! Parsing for NOMOJI's markdown dialect.

mod note;
mod section;

pub use note::{Anchor, AnchorKind, Link, LinkKind, Note};
pub use section::section;

/// Splits a note into its YAML frontmatter, if it has any, and its body.
pub fn split_frontmatter(source: &str) -> (Option<&str>, &str) {
    let mut lines = source.split_inclusive('\n');
    let Some(first) = lines.next().filter(|line| line.trim_end() == "---") else {
        return (None, source);
    };
    let start = first.len();
    let mut end = start;
    for line in lines {
        if line.trim_end() == "---" {
            return (Some(&source[start..end]), &source[end + line.len()..]);
        }
        end += line.len();
    }
    (None, source)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_frontmatter_only_when_it_is_closed() {
        assert_eq!(split_frontmatter("---\na: 1\n---\nBody"), (Some("a: 1\n"), "Body"));
        assert_eq!(split_frontmatter("---\r\na: 1\r\n---\r\nBody"), (Some("a: 1\r\n"), "Body"));
        assert_eq!(split_frontmatter("---\n---\n"), (Some(""), ""));
        assert_eq!(split_frontmatter("---\na: 1\n"), (None, "---\na: 1\n"));
        assert_eq!(split_frontmatter("Body"), (None, "Body"));
    }
}
