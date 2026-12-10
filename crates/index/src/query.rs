use nomoji_vault::VaultPath;
use tantivy::collector::TopDocs;
use tantivy::query::{
    AllQuery, BooleanQuery, BoostQuery, FuzzyTermQuery, Occur, PhrasePrefixQuery, PhraseQuery,
    Query, TermQuery,
};
use tantivy::schema::{
    FAST, Field, INDEXED, IndexRecordOption, Schema, TextFieldIndexing, TextOptions,
};
use tantivy::{IndexReader, IndexWriter, ReloadPolicy, TantivyError, Term, doc};

use crate::index::{Index, IndexError, Indexed};
use crate::text::{Mentions, Phrase, analyzer, excerpts, tokens, words};

/// The memory for new notes, in bytes, shared by the writer's threads.
const WRITER_MEMORY: usize = 64_000_000;
const WRITER_THREADS: usize = 2;
const MAX_LINES: usize = 3;
/// How many notes to look in for mentions of a name.
const MAX_MENTIONS: usize = 300;
/// How much more a match in the title counts.
const TITLE: f32 = 4.0;
/// How much more a whole word counts than the start of one.
const WHOLE: f32 = 3.0;

/// The full text of every note.
pub struct Search {
    writer: IndexWriter,
    reader: IndexReader,
    id: Field,
    title: Field,
    body: Field,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SearchResults {
    /// How many notes match. `notes` may hold fewer.
    pub total: usize,
    /// Best first.
    pub notes: Vec<Mentions>,
}

impl Search {
    pub fn new() -> Result<Self, TantivyError> {
        let indexing = TextFieldIndexing::default()
            .set_tokenizer("words")
            .set_index_option(IndexRecordOption::WithFreqsAndPositions);
        let options = TextOptions::default().set_indexing_options(indexing);
        let mut schema = Schema::builder();
        let id = schema.add_u64_field(ID, INDEXED | FAST);
        let title = schema.add_text_field("title", options.clone());
        let body = schema.add_text_field("body", options);
        let index = tantivy::Index::create_in_ram(schema.build());
        index.tokenizers().register("words", analyzer());
        let writer = index.writer_with_num_threads(WRITER_THREADS, WRITER_MEMORY)?;
        let reader = index.reader_builder().reload_policy(ReloadPolicy::Manual).try_into()?;
        Ok(Self { writer, reader, id, title, body })
    }

    /// Adds a note. It is found after the next [`Self::commit`].
    pub fn add(&self, id: u64, title: &str, body: &str) -> Result<(), TantivyError> {
        self.writer.add_document(doc!(self.id => id, self.title => title, self.body => body))?;
        Ok(())
    }

    pub fn remove(&self, id: u64) {
        self.writer.delete_term(Term::from_field_u64(self.id, id));
    }

    pub fn commit(&mut self) -> Result<(), TantivyError> {
        self.writer.commit()?;
        self.reader.reload()
    }

    /// The ids of notes whose text has `phrase`.
    pub fn mentions(&self, phrase: &Phrase) -> Result<Vec<u64>, TantivyError> {
        if phrase.words.is_empty() {
            return Ok(Vec::new());
        }
        self.run(&*self.field_query(self.body, phrase), MAX_MENTIONS)
    }

    /// The ids of the notes that match, best first.
    fn run(&self, query: &dyn Query, limit: usize) -> Result<Vec<u64>, TantivyError> {
        if limit == 0 {
            return Ok(Vec::new());
        }
        let searcher = self.reader.searcher();
        let ids: Vec<_> = searcher
            .segment_readers()
            .iter()
            .map(|segment| segment.fast_fields().u64(ID))
            .collect::<Result<_, _>>()?;
        let found = searcher.search(query, &TopDocs::with_limit(limit).order_by_score())?;
        let id = |address: tantivy::DocAddress| {
            ids.get(address.segment_ord as usize)?.first(address.doc_id)
        };
        Ok(found.into_iter().filter_map(|(_, address)| id(address)).collect())
    }

    /// Finds `phrase` in the title or the text.
    fn query(&self, phrase: &Phrase) -> Box<dyn Query> {
        let title = Box::new(BoostQuery::new(self.field_query(self.title, phrase), TITLE));
        Box::new(BooleanQuery::union(vec![title, self.field_query(self.body, phrase)]))
    }

    fn field_query(&self, field: Field, Phrase { words, prefix }: &Phrase) -> Box<dyn Query> {
        let terms: Vec<_> = words.iter().map(|word| Term::from_field_text(field, word)).collect();
        match (&terms[..], prefix) {
            ([term], false) => Box::new(TermQuery::new(term.clone(), IndexRecordOption::WithFreqs)),
            ([term], true) => {
                let whole = TermQuery::new(term.clone(), IndexRecordOption::WithFreqs);
                let start = FuzzyTermQuery::new_prefix(term.clone(), 0, true);
                let whole = Box::new(BoostQuery::new(Box::new(whole), WHOLE));
                Box::new(BooleanQuery::union(vec![whole, Box::new(start)]))
            }
            (_, false) => Box::new(PhraseQuery::new(terms)),
            (_, true) => Box::new(PhrasePrefixQuery::new(terms)),
        }
    }
}

const ID: &str = "id";

impl Index {
    /// Finds notes. See [`parse`] for what `query` can hold.
    pub fn search(&self, query: &str, limit: usize) -> Result<SearchResults, IndexError> {
        self.search_within(query, limit, &|_| true)
    }

    /// Finds notes among those that `include` picks.
    pub fn search_within(
        &self,
        query: &str,
        limit: usize,
        include: &dyn Fn(&VaultPath) -> bool,
    ) -> Result<SearchResults, IndexError> {
        let clauses = parse(query);
        if clauses.is_empty() {
            return Ok(SearchResults::default());
        }
        let mut text: Vec<(Occur, Box<dyn Query>)> = Vec::new();
        let mut phrases = Vec::new();
        for Clause { exclude, condition } in &clauses {
            if let Condition::Text(phrase) = condition {
                let occur = if *exclude { Occur::MustNot } else { Occur::Must };
                text.push((occur, self.search.query(phrase)));
                if !exclude {
                    phrases.push(phrase);
                }
            }
        }
        if phrases.is_empty() {
            text.push((Occur::Must, Box::new(AllQuery)));
        }
        let ids = self.search.run(&BooleanQuery::new(text), self.notes.len())?;

        let matches = |path: &&VaultPath| {
            let note = self.notes.get(*path);
            note.is_some_and(|note| clauses.iter().all(|clause| clause.allows(path, note)))
        };
        let found = ids.iter().filter_map(|id| self.by_id.get(id));
        let mut paths: Vec<_> = found.filter(matches).filter(|path| include(path)).collect();
        if phrases.is_empty() {
            // They all match equally.
            paths.sort();
        }
        let excerpts = |path: &VaultPath| {
            let text = if phrases.is_empty() { None } else { self.read(path) };
            let text = text.unwrap_or_default();
            let tokens = tokens(&text);
            let ranges = phrases.iter().flat_map(|phrase| phrase.find(&tokens)).collect();
            excerpts(&text, ranges, MAX_LINES)
        };
        let notes = paths.iter().take(limit);
        let notes =
            notes.map(|&path| Mentions { path: path.clone(), excerpts: excerpts(path) }).collect();
        Ok(SearchResults { total: paths.len(), notes })
    }
}

/// Part of a search. A note must satisfy them all.
#[derive(Debug, PartialEq, Eq)]
struct Clause {
    exclude: bool,
    condition: Condition,
}

#[derive(Debug, PartialEq, Eq)]
enum Condition {
    Text(Phrase),
    // These are lowercase.
    Tag(String),
    Path(String),
    File(String),
}

impl Clause {
    /// Whether a note satisfies this. Text is left to the search index.
    fn allows(&self, path: &VaultPath, note: &Indexed) -> bool {
        let found = match &self.condition {
            Condition::Text(_) => return true,
            Condition::Tag(tag) => note.tags.iter().any(|other| {
                let other = other.to_lowercase();
                other
                    .strip_prefix(tag.as_str())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
            }),
            Condition::Path(part) => path.as_str().to_lowercase().contains(part),
            Condition::File(part) => path.name().to_lowercase().contains(part),
        };
        found != self.exclude
    }
}

/// Reads a search:
///
/// - `word` finds words that start with it, and `"some words"` finds exactly those.
/// - `tag:name`, `path:part` and `file:part` look elsewhere. The value can be in quotes.
/// - `-` before any of these excludes it.
fn parse(query: &str) -> Vec<Clause> {
    let mut clauses = Vec::new();
    let mut rest = query.trim_start();
    while !rest.is_empty() {
        let unsigned = rest.strip_prefix('-');
        let body = unsigned.unwrap_or(rest);
        let key = ["tag:", "path:", "file:"]
            .into_iter()
            .find(|key| body.get(..key.len()).is_some_and(|start| start.eq_ignore_ascii_case(key)));
        let value = &body[key.map_or(0, str::len)..];
        let (value, quoted, after) = match value.strip_prefix('"') {
            // While a quote is being typed, it has no end.
            Some(inner) => match inner.split_once('"') {
                Some((value, after)) => (value, true, after),
                None => (inner, false, ""),
            },
            None => {
                let end = value.find(char::is_whitespace).unwrap_or(value.len());
                (&value[..end], false, &value[end..])
            }
        };
        rest = after.trim_start();

        let lower = value.trim().to_lowercase();
        let condition = match key {
            Some(_) if lower.is_empty() => None,
            Some("tag:") => {
                let tag = lower.trim_start_matches('#').trim_matches('/').to_owned();
                (!tag.is_empty()).then_some(Condition::Tag(tag))
            }
            Some("path:") => Some(Condition::Path(lower)),
            Some(_) => Some(Condition::File(lower)),
            None => {
                let words = words(value);
                (!words.is_empty()).then_some(Condition::Text(Phrase { words, prefix: !quoted }))
            }
        };
        clauses
            .extend(condition.map(|condition| Clause { exclude: unsigned.is_some(), condition }));
    }
    clauses
}

#[cfg(test)]
mod tests {
    use std::fs;

    use nomoji_vault::Vault;

    use super::*;

    fn find(query: &str) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Work")).unwrap();
        for (name, text) in [
            ("Apple.md", "A fruit. #food/fresh"),
            ("Work/Plan.md", "Buy apples and a crème brûlée, quick-fire. #Food"),
            ("Work/Other.md", "The quick brown fox. 日本語のメモ\n#foodie"),
        ] {
            fs::write(dir.path().join(name), text).unwrap();
        }
        let index = Index::build(&Vault::open(dir.path()).unwrap(), &|| true).unwrap();
        let found = index.search(query, 10).unwrap();
        assert_eq!(found.total, found.notes.len());
        found.notes.iter().map(|note| note.path.title().to_owned()).collect()
    }

    #[test]
    fn finds_words_by_their_start_with_titles_first() {
        assert_eq!(find("appl"), ["Apple", "Plan"]);
        assert_eq!(find("CREME brulee"), ["Plan"]);
        assert_eq!(find("apple fox"), [""; 0]);
        assert_eq!(find("pple"), [""; 0]);
        assert_eq!(find("quick-f"), ["Plan"]);
        assert_eq!(find("日本"), ["Other"]);
        assert_eq!(find("本日"), [""; 0]);
    }

    #[test]
    fn finds_phrases_and_excludes() {
        assert_eq!(find("\"quick brown\""), ["Other"]);
        assert_eq!(find("\"brown quick\""), [""; 0]);
        assert_eq!(find("\"appl\""), [""; 0]);
        assert_eq!(find("quick -fox"), ["Plan"]);
        assert_eq!(find("-quick"), ["Apple"]);
        assert_eq!(find("\"quick bro"), ["Other"]);
    }

    #[test]
    fn filters() {
        assert_eq!(find("tag:food"), ["Apple", "Plan"]);
        assert_eq!(find("TAG:#food/fresh"), ["Apple"]);
        assert_eq!(find("-tag:food"), ["Other"]);
        assert_eq!(find("path:work quick"), find("quick"));
        assert_eq!(find("path:\"work/p\""), ["Plan"]);
        assert_eq!(find("file:work"), [""; 0]);
        assert_eq!(find("file:pl tag:food apple"), ["Apple", "Plan"]);
        for unfinished in ["", " ", "tag:", "-", "\"", "!?"] {
            assert_eq!(find(unfinished), [""; 0], "{unfinished}");
        }
    }
}
