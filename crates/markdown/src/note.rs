use std::collections::HashSet;
use std::ops::Range;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

use crate::split_frontmatter;

/// What the index needs to know about a note. Positions are bytes in its source.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Note {
    pub links: Vec<Link>,
    /// Without the `#`. Each once, as first written.
    pub tags: Vec<String>,
    pub anchors: Vec<Anchor>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkKind {
    /// `[[target]]`
    Wiki,
    /// `[text](target)`
    Markdown,
}

/// A link or embed that leads to a file in the vault, or would if it existed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Link {
    pub kind: LinkKind,
    /// The file part of the destination. Empty for a link within the note.
    pub target: String,
    /// What follows the `#`, if anything.
    pub anchor: Option<String>,
    /// The whole link.
    pub range: Range<usize>,
    /// The file part, where it is written. For a reference link, that is in its definition.
    pub target_range: Range<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    Heading,
    /// `^id` at the end of a block
    Block,
}

/// A place in a note that links can lead to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub kind: AnchorKind,
    pub name: String,
    pub start: usize,
}

impl Note {
    pub fn parse(source: &str) -> Self {
        let mut note = Self::default();
        let (frontmatter, body) = split_frontmatter(source);
        if let Some(frontmatter) = frontmatter {
            let offset = source.find('\n').map_or(0, |end| end + 1);
            note.read_frontmatter(frontmatter, offset);
        }
        note.read_body(source, source.len() - body.len());
        let mut seen = HashSet::new();
        note.tags.retain(|tag| seen.insert(tag.to_lowercase()));
        note
    }

    /// Where the part of the note that `anchor` names starts: `Heading`, `Heading#Subheading` or
    /// `^block`.
    pub fn find_anchor(&self, anchor: &str) -> Option<usize> {
        let (kind, name) = match anchor.strip_prefix('^') {
            Some(id) => (AnchorKind::Block, id),
            None => (AnchorKind::Heading, anchor.rsplit('#').next().unwrap_or(anchor)),
        };
        let name = plain_heading(name);
        let mut anchors = self.anchors.iter().filter(|anchor| anchor.kind == kind);
        Some(anchors.find(|anchor| plain_heading(&anchor.name) == name)?.start)
    }

    fn read_frontmatter(&mut self, yaml: &str, offset: usize) {
        self.tags.extend(yaml_tags(yaml));
        let mut at = 0;
        while let Some(open) = yaml[at..].find("[[") {
            let start = at + open;
            let Some(close) = yaml[start..].find("]]") else { break };
            let end = start + close + 2;
            if !yaml[start..end].contains('\n') {
                self.links.push(wiki_link(yaml, start..end, offset));
            }
            at = end;
        }
    }

    fn read_body(&mut self, source: &str, offset: usize) {
        let body = &source[offset..];
        let options = Options::ENABLE_WIKILINKS
            | Options::ENABLE_TABLES
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_FOOTNOTES;
        let parser = Parser::new_ext(body, options);
        let definitions: Vec<_> = parser
            .reference_definitions()
            .iter()
            .map(|(_, def)| (def.dest.to_string(), def.span.clone()))
            .collect();

        let mut heading: Option<Anchor> = None;
        // Plain text that may be in several events.
        let mut run = 0..0;
        // The links being read, with the end of the text in each so far.
        let mut open: Vec<(LinkType, String, Range<usize>, usize)> = Vec::new();
        let mut code = false;
        for (event, range) in parser.into_offset_iter() {
            let is_text = matches!(event, Event::Text(_)) && !code && open.is_empty();
            if is_text && range.start == run.end {
                run.end = range.end;
            } else {
                self.read_text(body, &run, offset);
                run = if is_text { range.clone() } else { 0..0 };
            }
            let ends_link = matches!(event, Event::End(TagEnd::Link | TagEnd::Image));
            if !ends_link && let Some((.., end)) = open.last_mut() {
                *end = range.end;
            }
            match event {
                Event::Start(Tag::CodeBlock(_)) => code = true,
                Event::End(TagEnd::CodeBlock) => code = false,
                Event::Start(Tag::Heading { .. }) => {
                    let (kind, start) = (AnchorKind::Heading, offset + range.start);
                    heading = Some(Anchor { kind, name: String::new(), start });
                }
                Event::End(TagEnd::Heading(_)) => self.anchors.extend(heading.take()),
                Event::Text(text) | Event::Code(text) => {
                    if let Some(heading) = &mut heading {
                        heading.name.push_str(&text);
                    }
                }
                Event::Start(
                    Tag::Link { link_type, dest_url, .. } | Tag::Image { link_type, dest_url, .. },
                ) => {
                    let after_mark = if body[range.start..].starts_with('!') { 2 } else { 1 };
                    let text = range.start + after_mark;
                    open.push((link_type, dest_url.into_string(), range, text));
                }
                Event::End(TagEnd::Link | TagEnd::Image) => {
                    let Some((link_type, dest, range, text)) = open.pop() else { continue };
                    // An image can be inside a link.
                    if let Some((.., end)) = open.last_mut() {
                        *end = range.end;
                    }
                    let text = text.min(range.end);
                    self.read_link(body, link_type, &dest, range, text, &definitions, offset);
                }
                _ => {}
            }
        }
        self.read_text(body, &run, offset);
    }

    #[expect(clippy::too_many_arguments)]
    fn read_link(
        &mut self,
        body: &str,
        link_type: LinkType,
        dest: &str,
        range: Range<usize>,
        text_end: usize,
        definitions: &[(String, Range<usize>)],
        offset: usize,
    ) {
        let written = match link_type {
            LinkType::WikiLink { .. } => {
                self.links.push(wiki_link(body, range, offset));
                return;
            }
            LinkType::Inline => {
                // `text_end` may fall short of the text, but never goes past it.
                let Some(gap) = body[text_end..range.end].find("](") else { return };
                destination(body, text_end + gap + 2)
            }
            LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut => {
                let Some((_, span)) = definitions.iter().find(|(other, _)| other == dest) else {
                    return;
                };
                let Some(colon) = body[span.clone()].find("]:") else { return };
                destination(body, span.start + colon + 2)
            }
            _ => return,
        };
        if is_url(dest) {
            return;
        }
        let file_end = body[written.clone()].find('#').map_or(written.end, |at| written.start + at);
        let (target, anchor) = match dest.split_once('#') {
            Some((target, anchor)) => (target, Some(percent_decode(anchor))),
            None => (dest, None),
        };
        self.links.push(Link {
            kind: LinkKind::Markdown,
            target: percent_decode(target),
            anchor,
            range: range.start + offset..range.end + offset,
            target_range: written.start + offset..file_end + offset,
        });
    }

    /// Finds tags and block ids in plain text.
    fn read_text(&mut self, body: &str, run: &Range<usize>, offset: usize) {
        let text = &body[run.clone()];
        for (at, _) in text.match_indices('#') {
            let before = body[..run.start + at].chars().next_back();
            if before.is_some_and(|before| !before.is_whitespace()) {
                continue;
            }
            let rest = &text[at + 1..];
            let end = rest.find(|letter| !is_tag_char(letter)).unwrap_or(rest.len());
            self.tags.extend(tag(&rest[..end]));
        }
        let at_line_end = body[run.end..].is_empty() || body[run.end..].starts_with(['\n', '\r']);
        if let Some(at) = text.rfind('^').filter(|_| at_line_end) {
            let id = text[at + 1..].trim_end();
            let before = body[..run.start + at].chars().next_back();
            let valid = |letter: char| letter.is_ascii_alphanumeric() || letter == '-';
            if !id.is_empty() && id.chars().all(valid) && before.is_none_or(char::is_whitespace) {
                let start = body[..run.start + at].rfind('\n').map_or(0, |end| end + 1) + offset;
                self.anchors.push(Anchor { kind: AnchorKind::Block, name: id.to_owned(), start });
            }
        }
    }
}

/// Reads a wikilink that is at `range` in `text`, which itself starts at `offset` in the note.
fn wiki_link(text: &str, range: Range<usize>, offset: usize) -> Link {
    let whole = &text[range.clone()];
    let start = whole.find("[[").map_or(0, |at| at + 2);
    let inner = &whole[start..whole.len().saturating_sub(2).max(start)];
    // Tables need the bar escaped.
    let link = inner.split('|').next().unwrap_or(inner).trim_end_matches('\\');
    let (target, anchor) = match link.split_once('#') {
        Some((target, anchor)) => (target, Some(anchor.trim().to_owned())),
        None => (link, None),
    };
    let trimmed = target.trim();
    let at = offset + range.start + start + (target.len() - target.trim_start().len());
    Link {
        kind: LinkKind::Wiki,
        target: trimmed.to_owned(),
        anchor,
        range: range.start + offset..range.end + offset,
        target_range: at..at + trimmed.len(),
    }
}

/// Where the destination that starts after any spaces at `from` is written.
fn destination(text: &str, from: usize) -> Range<usize> {
    let rest = &text[from..];
    let start = from + (rest.len() - rest.trim_start().len());
    let rest = &text[start..];
    if rest.starts_with('<') {
        let end = rest.find('>').unwrap_or(rest.len());
        return start + 1..(start + end).max(start + 1);
    }
    let mut depth = 0;
    let mut escaped = false;
    for (at, letter) in rest.char_indices() {
        match letter {
            _ if escaped => escaped = false,
            '\\' => escaped = true,
            '(' => depth += 1,
            ')' if depth == 0 => return start..start + at,
            ')' => depth -= 1,
            _ if letter.is_whitespace() => return start..start + at,
            _ => {}
        }
    }
    start..text.len()
}

/// Whether a destination is not a file: `https://…`, `mailto:…`, `//host/…`.
fn is_url(dest: &str) -> bool {
    let scheme = dest.split_once(':').is_some_and(|(scheme, _)| {
        // A single letter is a Windows drive, which is not in the vault either.
        scheme.starts_with(|letter: char| letter.is_ascii_alphabetic())
            && scheme.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    });
    scheme || dest.starts_with("//")
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(&byte) = bytes.get(at) {
        let pair = bytes.get(at + 1..at + 3).and_then(|pair| std::str::from_utf8(pair).ok());
        match pair.and_then(|pair| u8::from_str_radix(pair, 16).ok()) {
            Some(value) if byte == b'%' => {
                decoded.push(value);
                at += 3;
            }
            _ => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| text.to_owned())
}

fn is_tag_char(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '-' | '/')
}

/// The tag `text` names, if it is valid. A number alone is not.
fn tag(text: &str) -> Option<String> {
    let name = text.trim_matches('/');
    let valid =
        name.chars().all(is_tag_char) && name.chars().any(|c| is_tag_char(c) && !c.is_numeric());
    valid.then(|| name.to_owned())
}

/// The `tags` property. Reads the forms people write: a list in brackets, a list with dashes, or
/// words with commas.
fn yaml_tags(yaml: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut lines = yaml.lines().peekable();
    while let Some(line) = lines.next() {
        let Some((key, value)) = line.split_once(':') else { continue };
        if !key.eq_ignore_ascii_case("tags") && !key.eq_ignore_ascii_case("tag") {
            continue;
        }
        let value = value.split(" #").next().unwrap_or(value).trim();
        let list = value.trim_start_matches('[').trim_end_matches(']');
        let mut items: Vec<_> = list.split([',', ' ']).collect();
        if value.is_empty() {
            while let Some(item) = lines.peek().and_then(|line| line.trim().strip_prefix("- ")) {
                items.push(item);
                lines.next();
            }
        }
        for item in items {
            let name = item.trim().trim_matches(['"', '\'']).trim_start_matches('#');
            found.extend(tag(name));
        }
    }
    found
}

/// Headings match ignoring case and punctuation, which links cannot all contain.
fn plain_heading(text: &str) -> String {
    text.chars().filter(|letter| letter.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each link as (target, anchor, the text of its target in the source).
    fn links(source: &str) -> Vec<(String, Option<String>, &str)> {
        let links = Note::parse(source).links.into_iter();
        links.map(|link| (link.target, link.anchor, &source[link.target_range])).collect()
    }

    fn targets(source: &str) -> Vec<String> {
        Note::parse(source).links.into_iter().map(|link| link.target).collect()
    }

    fn tags(source: &str) -> Vec<String> {
        Note::parse(source).tags
    }

    #[test]
    fn finds_wikilinks() {
        let heading = || Some("Head".to_owned());
        assert_eq!(links("See [[A b]]."), [("A b".into(), None, "A b")]);
        assert_eq!(links("[[ a/B#Head|shown]]"), [("a/B".into(), heading(), "a/B")]);
        assert_eq!(links("![[pic.png|200]]"), [("pic.png".into(), None, "pic.png")]);
        assert_eq!(links("[[#Head]]"), [(String::new(), heading(), "")]);
        assert_eq!(links("[[a#^id]]"), [("a".into(), Some("^id".into()), "a")]);
        assert_eq!(links("# é [[ü]]\r\n"), [("ü".into(), None, "ü")]);
        let table = "| a |\n| - |\n| [[x\\|y]] |\n";
        assert_eq!(links(table), [("x".into(), None, "x")]);
    }

    #[test]
    fn finds_markdown_links_to_files() {
        assert_eq!(links("[t](a%20b.md)"), [("a b.md".into(), None, "a%20b.md")]);
        assert_eq!(links("[t](<a b.md>)"), [("a b.md".into(), None, "a b.md")]);
        assert_eq!(links("[a](b)](x.md \"t\")").len(), 1);
        assert_eq!(links("![alt](i.png \"title\")"), [("i.png".into(), None, "i.png")]);
        assert_eq!(links("[**b** `]` c](d(1).md)"), [("d(1).md".into(), None, "d(1).md")]);
        assert_eq!(links("[](e.md)"), [("e.md".into(), None, "e.md")]);
        assert_eq!(links("[t](f.md#H%20i)"), [("f.md".into(), Some("H i".into()), "f.md")]);
        assert_eq!(links("[t][r]\n\n[r]: g.md\n"), [("g.md".into(), None, "g.md")]);
        assert!(links("[t](https://a.b/c.md) <http://x.y> [m](mailto:a@b) [p](//h/x)").is_empty());
    }

    #[test]
    fn ignores_code_and_escapes() {
        assert!(targets("`[[a]]`\n\n```\n[[b]] #t\n```\n\n    [[c]]\n\n\\[[d]]").is_empty());
        assert!(tags("`#a`\n\n```\n#b\n```\n\\#c").is_empty());
    }

    #[test]
    fn finds_tags() {
        assert_eq!(
            tags("#one and #two/sub, #three-3. (#no) a#no #123 ##no"),
            ["one", "two/sub", "three-3"]
        );
        assert_eq!(tags("#snake_case_tag\n- #日本\n# Heading #h"), ["snake_case_tag", "日本", "h"]);
        assert_eq!(tags("#Same #same"), ["Same"]);
        assert!(tags("[[a#b]] [x #y](z.md)").is_empty());
    }

    #[test]
    fn reads_frontmatter() {
        assert_eq!(tags("---\ntags: [a, \"b/c\", '#d']\n---\n#e"), ["a", "b/c", "d", "e"]);
        assert_eq!(tags("---\ntags:\n  - a\n  - b\nother: c\n---\n"), ["a", "b"]);
        assert_eq!(tags("---\nTags: a, b\n---\n"), ["a", "b"]);
        let source = "---\nup: \"[[Parent|p]]\"\n---\n[[x]]";
        assert_eq!(links(source), [("Parent".into(), None, "Parent"), ("x".into(), None, "x")]);
    }

    #[test]
    fn finds_anchors() {
        let source = "# One\n\ntext ^ref-1\n\n## Two: `code` *x*!\n";
        let note = Note::parse(source);
        assert_eq!(note.find_anchor("one"), Some(0));
        assert_eq!(note.find_anchor("^ref-1"), source.find("text"));
        assert_eq!(note.find_anchor("One#Two code x"), source.find("##"));
        assert_eq!(note.find_anchor("three"), None);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(5000))]
        #[test]
        fn any_text_can_be_parsed(source in r"([\[\]()<>!|#^:%\\`\r\n é2a.-]|\[\[|\]\]|\]\(|---\n|tags:){0,40}") {
            for link in Note::parse(&source).links {
                assert!(source.get(link.range.clone()).is_some());
                assert!(source.get(link.target_range).is_some());
            }
        }
    }
}
