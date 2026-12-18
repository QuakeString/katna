// SPDX-License-Identifier: GPL-3.0-or-later

//! Highlighted snippets that also mark other forms of the searched words.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use levenshtein_automata::{DFA, Distance};
use tantivy::schema::Field;
use tantivy::snippet::{Snippet, SnippetGenerator};
use tantivy::tokenizer::TokenStream;

use crate::compile::max_typos;
use crate::query::{Query, TextField};
use crate::schema;
use crate::suggest::builder;

/// Stems share their first letters with the word (`contracted` →
/// `contract`), so only words starting like a searched stem are stemmed.
/// Snowball's few irregular words (`dying` → `die`) are not highlighted.
const PREFIX_CHARS: usize = 3;

/// Finds the words of a text whose stems were searched, then highlights
/// them with tantivy's snippet generator. Stemming only candidate words
/// keeps this nearly as fast as highlighting the words as written.
pub struct Highlighter {
    /// Searched stems and their weights (rarer words weigh more).
    stems: BTreeMap<String, f32>,
    /// The first letters of the stems (all of a short one).
    prefixes: Vec<String>,
    field: Field,
    max_chars: usize,
}

impl Highlighter {
    pub fn new(stems: BTreeMap<String, f32>, field: Field, max_chars: usize) -> Self {
        let mut prefixes: Vec<String> = stems.keys().map(|stem| prefix(stem).to_owned()).collect();
        prefixes.dedup();
        Self {
            stems,
            prefixes,
            field,
            max_chars,
        }
    }

    /// The best fragment of `text`, or `None` if no searched word is in it.
    pub fn snippet(&self, text: &str) -> Option<Snippet> {
        if self.stems.is_empty() {
            return None;
        }
        let words = self.matching_words(text);
        if words.is_empty() {
            return None;
        }
        let generator =
            SnippetGenerator::new(words, schema::analyzer(), self.field, self.max_chars);
        let snippet = generator.snippet(text);
        (!snippet.fragment().is_empty()).then_some(snippet)
    }

    /// The words of `text`, as written, whose stems were searched, with
    /// their stems' weights.
    fn matching_words(&self, text: &str) -> BTreeMap<String, f32> {
        let mut words = BTreeMap::new();
        let mut checked = HashSet::new();
        let mut stemmer = schema::stem_analyzer();
        let mut analyzer = schema::analyzer();
        let mut stream = analyzer.token_stream(text);
        while stream.advance() {
            let word = &stream.token().text;
            if !self.prefixes.iter().any(|p| word.starts_with(p.as_str()))
                || !checked.insert(word.clone())
            {
                continue;
            }
            let mut stems = stemmer.token_stream(word);
            if stems.advance()
                && let Some(weight) = self.stems.get(&stems.token().text)
            {
                words.insert(word.clone(), *weight);
            }
        }
        words
    }
}

/// Finds the words of a short text that a search matched, to mark them
/// where results show it: a subject, an attachment name, a snippet. A
/// word matches as written (`01` is `1`), in another form (`contracts`
/// for `contract`), as the start of the word still being typed, or with
/// the typos the search forgives. Words the search excludes (`-word`) or
/// looks for only in people (`from:`) are not marked.
pub struct Marker {
    words: HashSet<String>,
    stems: HashSet<String>,
    /// The unfinished last word, two letters or more.
    prefix: Option<String>,
    near: Vec<DFA>,
}

impl Marker {
    pub fn new(query: &Query) -> Self {
        let mut marker = Self {
            words: HashSet::new(),
            stems: HashSet::new(),
            prefix: None,
            near: Vec::new(),
        };
        marker.add(query);
        marker
    }

    /// Whether nothing would be marked.
    pub fn is_empty(&self) -> bool {
        self.words.is_empty() && self.prefix.is_none()
    }

    fn add(&mut self, query: &Query) {
        match query {
            Query::Text { field, text } | Query::Prefix { field, text }
                if matches!(
                    field,
                    TextField::Any | TextField::Subject | TextField::Filename
                ) =>
            {
                let mut words = schema::tokens(text);
                if matches!(query, Query::Prefix { .. })
                    && let Some(last) = words.pop()
                    && last.chars().count() >= 2
                {
                    self.prefix = Some(last);
                }
                for word in words {
                    self.stems.extend(schema::stems(&word));
                    let typos = max_typos(&word);
                    if typos > 0 {
                        self.near.push(builder(typos).build_dfa(&word));
                    }
                    self.words.insert(word);
                }
            }
            Query::And(items) | Query::Or(items) => {
                for item in items {
                    self.add(item);
                }
            }
            _ => {}
        }
    }

    /// The byte ranges of `text` to mark, in order. Neighbouring words
    /// joined by a space, `_` or `-` (`scope of work`, `01_scope_of_work`)
    /// make one range.
    pub fn marks(&self, text: &str) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        if self.is_empty() {
            return out;
        }
        let mut analyzer = schema::analyzer();
        let mut stemmer = schema::stem_analyzer();
        let mut stream = analyzer.token_stream(text);
        while stream.advance() {
            let token = stream.token();
            if !self.matches(&token.text, &mut stemmer) {
                continue;
            }
            let range = token.offset_from..token.offset_to;
            match out.last_mut() {
                Some(last)
                    if range.start - last.end <= 2
                        && text[last.end..range.start]
                            .chars()
                            .all(|c| matches!(c, ' ' | '_' | '-')) =>
                {
                    last.end = range.end;
                }
                _ => out.push(range),
            }
        }
        out
    }

    fn matches(&self, word: &str, stemmer: &mut tantivy::tokenizer::TextAnalyzer) -> bool {
        if self.words.contains(word)
            || self
                .prefix
                .as_ref()
                .is_some_and(|p| word.starts_with(p.as_str()))
        {
            return true;
        }
        if !self.stems.is_empty() {
            let mut stems = stemmer.token_stream(word);
            if stems.advance() && self.stems.contains(&stems.token().text) {
                return true;
            }
        }
        word.chars().count() >= 4
            && self
                .near
                .iter()
                .any(|dfa| matches!(dfa.eval(word), Distance::Exact(_)))
    }
}

fn prefix(word: &str) -> &str {
    match word.char_indices().nth(PREFIX_CHARS) {
        Some((end, _)) => &word[..end],
        None => word,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn marked(stems: &[&str], text: &str) -> Vec<String> {
        let stems = stems.iter().map(|s| (s.to_string(), 1.0)).collect();
        let field = schema::Fields::from_schema(&schema::build_schema())
            .unwrap()
            .body;
        let Some(snippet) = Highlighter::new(stems, field, 200).snippet(text) else {
            return Vec::new();
        };
        snippet
            .highlighted()
            .iter()
            .map(|range| snippet.fragment()[range.clone()].to_owned())
            .collect()
    }

    #[test]
    fn highlights_other_forms() {
        assert_eq!(
            marked(
                &["contract"],
                "Contracts were contracted by the contractor."
            ),
            ["Contracts", "contracted"]
        );
        assert_eq!(marked(&["go"], "go gone going"), ["go", "going"]);
        assert!(marked(&["price"], "nothing here").is_empty());
        assert!(marked(&[], "anything").is_empty());
    }

    fn marked_by(query: &str, text: &str) -> Vec<String> {
        let query = Query::parse_as_you_type(query, 0).unwrap();
        Marker::new(&query)
            .marks(text)
            .into_iter()
            .map(|range| text[range].to_owned())
            .collect()
    }

    #[test]
    fn marks_what_a_search_matched() {
        assert_eq!(
            marked_by("1 scope of work ", "01_Scope_of_Work.pdf"),
            ["01_Scope_of_Work"]
        );
        assert_eq!(
            marked_by("scope of work ", "Revised scope of work, with the scope."),
            ["scope of work", "scope"]
        );
        // Other forms, typos and the word being typed.
        assert_eq!(
            marked_by("contract socpe bud", "Contracts: scope and budget"),
            ["Contracts", "scope", "budget"]
        );
        // Excluded words and people are not marked.
        assert!(marked_by("-budget from:ada ", "budget for Ada").is_empty());
        assert!(marked_by("", "anything").is_empty());
    }
}
