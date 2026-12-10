use std::ops::Range;

use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag};

use crate::{Note, split_frontmatter};

/// The part of a note that an embed shows: what `anchor` names, or all but the frontmatter.
pub fn section<'a>(source: &'a str, anchor: Option<&str>) -> Option<&'a str> {
    let Some(anchor) = anchor else { return Some(split_frontmatter(source).1) };
    let start = Note::parse(source).find_anchor(anchor)?;
    let offset = source.len() - split_frontmatter(source).1.len();
    let body = &source[offset..];
    let start = start.checked_sub(offset)?;
    let part = match anchor.strip_prefix('^') {
        Some(id) => block(body, start, id)?,
        None => heading(body, start),
    };
    Some(body[part].trim_end())
}

fn blocks(body: &str) -> impl Iterator<Item = (Tag<'_>, Range<usize>)> {
    let options = Options::ENABLE_WIKILINKS | Options::ENABLE_TABLES | Options::ENABLE_TASKLISTS;
    Parser::new_ext(body, options).into_offset_iter().filter_map(|(event, range)| match event {
        Event::Start(tag) => Some((tag, range)),
        _ => None,
    })
}

/// From a heading up to the next one that is not below it.
fn heading(body: &str, start: usize) -> Range<usize> {
    let mut level: Option<HeadingLevel> = None;
    for (tag, range) in blocks(body) {
        let Tag::Heading { level: found, .. } = tag else { continue };
        match level {
            None if range.start == start => level = Some(found),
            Some(level) if found <= level => return start..range.start,
            _ => {}
        }
    }
    start..body.len()
}

/// The block that has `^id` on the line at `start`, without the id.
fn block(body: &str, start: usize, id: &str) -> Option<Range<usize>> {
    let line = start..body[start..].find('\n').map_or(body.len(), |end| start + end);
    let mark = line.start + body[line.clone()].rfind(&format!("^{id}"))?;
    let alone = body[line.start..mark].trim().is_empty();
    let mut last: Option<Range<usize>> = None;
    let mut found: Option<Range<usize>> = None;
    for (tag, range) in blocks(body) {
        let shown = matches!(
            tag,
            Tag::Paragraph
                | Tag::Heading { .. }
                | Tag::Item
                | Tag::BlockQuote(_)
                | Tag::CodeBlock(_)
                | Tag::Table(_)
                | Tag::List(_)
        );
        if !shown {
            continue;
        }
        // An id on a line of its own names what comes before it.
        if range.end <= line.start && last.as_ref().is_none_or(|last| range.start >= last.end) {
            last = Some(range.clone());
        }
        if range.contains(&mark) && !matches!(tag, Tag::List(_)) {
            found = Some(range);
        }
    }
    let found = found.filter(|found| !alone || found.start < line.start).or(last)?;
    Some(found.start..found.end.min(mark).max(found.start))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_headings() {
        let source = "---\na: 1\n---\nTop\n# One\nx\n## Two\ny\n# Three\nz\n";
        assert_eq!(section(source, None), Some("Top\n# One\nx\n## Two\ny\n# Three\nz\n"));
        assert_eq!(section(source, Some("One")), Some("# One\nx\n## Two\ny"));
        assert_eq!(section(source, Some("One#Two")), Some("## Two\ny"));
        assert_eq!(section(source, Some("three")), Some("# Three\nz"));
        assert_eq!(section(source, Some("Four")), None);
    }

    #[test]
    fn finds_blocks() {
        let source = "One\ntwo ^a\n\n- x\n- y ^b\n\n| t |\n| - |\n| 1 |\n\n^c\n\nEnd";
        assert_eq!(section(source, Some("^a")), Some("One\ntwo"));
        assert_eq!(section(source, Some("^b")), Some("- y"));
        assert_eq!(section(source, Some("^c")), Some("| t |\n| - |\n| 1 |"));
        assert_eq!(section(source, Some("^d")), None);
    }

    proptest::proptest! {
        #[test]
        fn any_text_can_be_searched(source in r"([#^a\r\n é>|-]|- |\^a\n|# a\n|---\n){0,30}") {
            for anchor in ["a", "^a"] {
                let _ = section(&source, Some(anchor));
            }
        }
    }
}
