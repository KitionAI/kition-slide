//! Preferences among legal line breaks in paragraphs containing East Asian text.
use super::{Cell, FontSlot, script};
use icu_provider::prelude::*;
use icu_segmenter::WordSegmenter;
use icu_segmenter::provider::{Baked, SegmenterDictionaryAutoV1, SegmenterDictionaryExtendedV1};
use std::sync::LazyLock;

// ICU stores Chinese and Japanese together. The extended marker selects the
// four Southeast Asian tries, which component word wrapping does not need.
struct CjkDictionary;

impl DataProvider<SegmenterDictionaryAutoV1> for CjkDictionary {
    fn load(&self, req: DataRequest) -> Result<DataResponse<SegmenterDictionaryAutoV1>, DataError> {
        Baked.load(req)
    }
}

impl DataProvider<SegmenterDictionaryExtendedV1> for CjkDictionary {
    fn load(&self, req: DataRequest) -> Result<DataResponse<SegmenterDictionaryExtendedV1>, DataError> {
        Err(DataErrorKind::IdentifierNotFound.with_req(SegmenterDictionaryExtendedV1::INFO, req))
    }
}

static WORDS: LazyLock<WordSegmenter> = LazyLock::new(|| {
    let mut words = WordSegmenter::new_for_non_complex_scripts(Default::default()).static_to_owned();
    // On missing data ICU retains its rule-based boundaries.
    let _ = words.load_dictionary_unstable(&CjkDictionary);
    words
});

#[derive(Clone, Copy, Default)]
pub(super) struct Boundary {
    word: bool,
    phrase: bool,
    tail_width: f64,
    tail_letters: usize,
    tail_has_cjk: bool,
}

fn cjk_letter(c: char) -> bool {
    c.is_alphanumeric() && script::slot_of(c) == Some(FontSlot::EastAsian)
}

/// UTF-8 offsets for word boundaries used by wrapping and component sizing.
pub fn word_boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    let mut words = WORDS.as_borrowed().segment_str(text).peekable();
    let mut previous = 0;
    std::iter::from_fn(move || {
        while let Some(byte) = words.next() {
            // Join the two singleton tokens for "audience", preserving longer dictionary matches.
            let left = &text[previous..byte];
            previous = byte;
            if left == "\u{53d7}" && words.peek().is_some_and(|&end| matches!(&text[byte..end], "\u{4f17}" | "\u{773e}")) {
                continue;
            }
            return Some(byte);
        }
        None
    })
}

pub(super) fn boundaries(text: &str, cells: &[Cell]) -> Option<Vec<Boundary>> {
    if !cells.iter().any(|c| cjk_letter(c.ch)) {
        return None;
    }
    let mut out = vec![Boundary::default(); cells.len() + 1];
    let mut words = word_boundaries(text).peekable();
    for (i, (byte, _)) in text.char_indices().enumerate() {
        out[i].word = words.next_if_eq(&byte).is_some();
        if i > 0 {
            let prev = cells[i - 1].ch;
            out[i].phrase = prev.is_whitespace()
                || (!prev.is_alphanumeric() && script::slot_of(prev) == Some(FontSlot::EastAsian))
                || (out[i].word && script::slot_of(prev) == Some(FontSlot::Latin));
        }
    }
    for (i, cell) in cells.iter().enumerate().rev() {
        if !matches!(cell.ch, '\n' | '\u{b}') {
            let next = out[i + 1];
            out[i].tail_width = cell.adv + next.tail_width;
            out[i].tail_letters = usize::from(cell.ch.is_alphanumeric()) + next.tail_letters;
            out[i].tail_has_cjk = cjk_letter(cell.ch) || next.tail_has_cjk;
        }
    }
    Some(out)
}

impl Boundary {
    /// Lower scores win. Compare measured widths only among equivalent boundaries.
    pub(super) fn score(self, used: f64, next_width: f64, balance: bool) -> (bool, bool, usize, bool, u64) {
        let orphan = self.tail_has_cjk && self.tail_letters <= 2;
        let lines_left = ((self.tail_width - 0.01) / next_width).ceil().max(1.) as usize;
        let distance = if balance { (used - self.tail_width / lines_left as f64).abs() } else { 1. / (1. + used.max(0.)) };
        (orphan, !self.word && !self.phrase, lines_left, !self.phrase, distance.to_bits())
    }
}
