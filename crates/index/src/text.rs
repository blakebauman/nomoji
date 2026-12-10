//! Splitting text into words, and finding them again to show where they are.

use std::ops::Range;

use nomoji_vault::VaultPath;
use tantivy::tokenizer::{
    AsciiFoldingFilter, LowerCaser, TextAnalyzer, Token, TokenStream, Tokenizer,
};

/// How much text to show around a match, in characters on each side.
const CONTEXT: usize = 80;

/// Part of a line of text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    pub text: String,
    /// Whether this part is what matched.
    pub matched: bool,
}

pub fn analyzer() -> TextAnalyzer {
    TextAnalyzer::builder(Words::default()).filter(LowerCaser).filter(AsciiFoldingFilter).build()
}

/// The words in `text`.
pub fn words(text: &str) -> Vec<String> {
    tokens(text).into_iter().map(|token| token.text).collect()
}

pub fn tokens(text: &str) -> Vec<Token> {
    let mut found = Vec::new();
    analyzer().token_stream(text).process(&mut |token| found.push(token.clone()));
    found
}

/// Words that follow one another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phrase {
    pub words: Vec<String>,
    /// Whether the last word may be just the start of one.
    pub prefix: bool,
}

impl Phrase {
    /// Where this is in text whose words are `tokens`.
    pub fn find(&self, tokens: &[Token]) -> Vec<Range<usize>> {
        let Some((last, rest)) = self.words.split_last() else { return Vec::new() };
        let matches = |window: &[Token]| {
            let same = window.iter().zip(rest).all(|(token, word)| token.text == *word);
            let end = &window[rest.len()].text;
            same && if self.prefix { end.starts_with(last) } else { end == last }
        };
        tokens
            .windows(self.words.len())
            .filter(|window| matches(window))
            .map(|window| window[0].offset_from..window[rest.len()].offset_to)
            .collect()
    }
}

/// A line of a note, with what matched in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Excerpt {
    /// Counted from 0.
    pub line: usize,
    pub parts: Vec<Part>,
}

/// What matched in a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mentions {
    pub path: VaultPath,
    pub excerpts: Vec<Excerpt>,
}

/// The lines that `ranges` start on, at most `limit` of them.
pub fn excerpts(text: &str, mut ranges: Vec<Range<usize>>, limit: usize) -> Vec<Excerpt> {
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut found: Vec<(usize, Range<usize>, Vec<Range<usize>>)> = Vec::new();
    let (mut line, mut counted) = (0, 0);
    for range in ranges {
        line += text[counted..range.start].matches('\n').count();
        counted = range.start;
        let start = text[..range.start].rfind('\n').map_or(0, |end| end + 1);
        let end = text[range.start..].find('\n').map_or(text.len(), |end| range.start + end);
        let range = range.start..range.end.min(end);
        let full = found.len() == limit;
        match found.last_mut() {
            Some((last, _, ranges)) if *last == line => match ranges.last_mut() {
                Some(previous) if range.start < previous.end => {
                    previous.end = previous.end.max(range.end);
                }
                _ => ranges.push(range),
            },
            _ if full => break,
            _ => found.push((line, start..end, vec![range])),
        }
    }
    let excerpt = |(line, span, ranges)| Excerpt { line, parts: parts(text, span, ranges) };
    found.into_iter().map(excerpt).collect()
}

/// Cuts the line at `line` down to what surrounds `ranges`.
fn parts(text: &str, line: Range<usize>, ranges: Vec<Range<usize>>) -> Vec<Part> {
    let (Some(first), Some(last)) = (ranges.first(), ranges.last()) else { return Vec::new() };
    let before = text[line.start..first.start].char_indices().rev().nth(CONTEXT);
    let after = text[last.end..line.end].char_indices().nth(CONTEXT);
    let (start, end) = (
        before.map_or(line.start, |(at, _)| line.start + at),
        after.map_or(line.end, |(at, _)| last.end + at),
    );
    let mut parts = Vec::new();
    let mut push = |text: &str, matched| {
        if !text.is_empty() {
            parts.push(Part { text: text.to_owned(), matched });
        }
    };
    let lead = text[start..first.start].trim_start();
    let cut = if before.is_some() { "…" } else { "" };
    push(&format!("{cut}{lead}"), false);
    let mut at = first.start;
    for range in &ranges {
        push(&text[at..range.start], false);
        push(&text[range.clone()], true);
        at = range.end;
    }
    let tail = text[at..end].trim_end();
    push(&format!("{tail}{}", if after.is_some() { "…" } else { "" }), false);
    parts
}

/// Splits text at anything but letters and numbers. Scripts written without spaces are split into
/// single characters.
#[derive(Clone, Default)]
struct Words {
    token: Token,
}

struct WordStream<'a> {
    text: &'a str,
    at: usize,
    token: &'a mut Token,
}

impl Tokenizer for Words {
    type TokenStream<'a> = WordStream<'a>;

    fn token_stream<'a>(&'a mut self, text: &'a str) -> WordStream<'a> {
        self.token.reset();
        WordStream { text, at: 0, token: &mut self.token }
    }
}

impl TokenStream for WordStream<'_> {
    fn advance(&mut self) -> bool {
        self.token.text.clear();
        let rest = &self.text[self.at..];
        let Some((start, first)) = rest.char_indices().find(|(_, letter)| letter.is_alphanumeric())
        else {
            return false;
        };
        let end = if is_unspaced(first) {
            start + first.len_utf8()
        } else {
            let in_word = |letter: char| {
                (letter.is_alphanumeric() && !is_unspaced(letter)) || is_accent(letter)
            };
            rest[start..].find(|letter| !in_word(letter)).map_or(rest.len(), |end| start + end)
        };
        self.token.position = self.token.position.wrapping_add(1);
        self.token.offset_from = self.at + start;
        self.token.offset_to = self.at + end;
        self.token.text.extend(rest[start..end].chars().filter(|letter| !is_accent(*letter)));
        self.at += end;
        true
    }

    fn token(&self) -> &Token {
        self.token
    }

    fn token_mut(&mut self) -> &mut Token {
        self.token
    }
}

/// An accent written as a character of its own, as macOS does in file names.
fn is_accent(letter: char) -> bool {
    matches!(letter, '\u{300}'..='\u{36f}')
}

/// Whether the script of `letter` does not put spaces between words.
fn is_unspaced(letter: char) -> bool {
    matches!(
        u32::from(letter),
        0x0E00..=0x0EFF // Thai, Lao
        | 0x1780..=0x17FF // Khmer
        | 0x3040..=0x30FF // Japanese
        | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF // Chinese
        | 0xAC00..=0xD7AF // Korean, whose spaces separate longer units
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_words() {
        assert_eq!(words("Café e\u{301}te\u{301}, foo-bar_2"), ["cafe", "ete", "foo", "bar", "2"]);
        assert_eq!(words("日本語 text한글"), ["日", "本", "語", "text", "한", "글"]);
    }

    #[test]
    fn finds_phrases() {
        let tokens = tokens("The quick brown fox. Quick browns.");
        let find = |text, prefix| Phrase { words: words(text), prefix }.find(&tokens).len();
        assert_eq!(find("quick brown", false), 1);
        assert_eq!(find("quick brown", true), 2);
        assert_eq!(find("brown quick", true), 0);
    }

    #[test]
    fn excerpts_show_the_line_around_a_match() {
        let text = format!("one\n  {} match match é\nmatch", "x ".repeat(100));
        let ranges = text.match_indices("match").map(|(at, found)| at..at + found.len()).collect();
        let [first, second] = &excerpts(&text, ranges, 5)[..] else { panic!("expected two") };
        assert_eq!((first.line, second.line), (1, 2));
        let matched = |excerpt: &Excerpt| excerpt.parts.iter().filter(|p| p.matched).count();
        assert_eq!((matched(first), matched(second)), (2, 1));
        assert!(first.parts[0].text.starts_with('…') && first.parts[0].text.len() < 100);
        assert_eq!(first.parts.last().unwrap().text, " é");
    }
}
