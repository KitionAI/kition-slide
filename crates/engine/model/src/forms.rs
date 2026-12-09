//! JSON forms of model values whose Rust shape is a tuple (rule M28: a tuple whose members mean
//! different things is written as an object, and no `null` is written), for `#[serde(with)]`.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Customer data tag lists (`TagList`s: name/value pairs in order) as lists of
/// `{"name", "value"}`.
pub mod tag_lists {
    use super::*;
    use crate::TagList;

    #[derive(Serialize, Deserialize)]
    struct Tag {
        name: String,
        value: String,
    }

    pub fn serialize<S: Serializer>(lists: &[TagList], s: S) -> Result<S::Ok, S::Error> {
        let forms: Vec<Vec<Tag>> =
            lists.iter().map(|list| list.iter().map(|(name, value)| Tag { name: name.clone(), value: value.clone() }).collect()).collect();
        forms.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<TagList>, D::Error> {
        let forms = Vec::<Vec<Tag>>::deserialize(d)?;
        Ok(forms.into_iter().map(|list| list.into_iter().map(|t| (t.name, t.value)).collect()).collect())
    }
}

/// Embedded fonts `(family, media)` as `{"name", "media"}`.
pub mod embedded_fonts {
    use super::*;
    use crate::MediaId;

    #[derive(Serialize, Deserialize)]
    struct Font {
        name: String,
        media: MediaId,
    }

    pub fn serialize<S: Serializer>(fonts: &[(String, MediaId)], s: S) -> Result<S::Ok, S::Error> {
        let forms: Vec<Font> = fonts.iter().map(|(name, media)| Font { name: name.clone(), media: *media }).collect();
        forms.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<(String, MediaId)>, D::Error> {
        Ok(Vec::<Font>::deserialize(d)?.into_iter().map(|f| (f.name, f.media)).collect())
    }
}

/// Optional values by position (`Vec<Option<T>>`) as an object of the ones that are set, by
/// their index: `{"0": …, "2": …}`.
pub mod by_index {
    use super::*;

    pub fn is_empty<T>(items: &[Option<T>]) -> bool {
        items.iter().all(Option::is_none)
    }

    pub fn serialize<T: Serialize, S: Serializer>(items: &[Option<T>], s: S) -> Result<S::Ok, S::Error> {
        let map: BTreeMap<String, &T> = items.iter().enumerate().filter_map(|(i, v)| v.as_ref().map(|v| (i.to_string(), v))).collect();
        map.serialize(s)
    }

    pub fn deserialize<'de, T: DeserializeOwned, D: Deserializer<'de>>(d: D) -> Result<Vec<Option<T>>, D::Error> {
        let map = BTreeMap::<String, T>::deserialize(d)?;
        let mut out: Vec<Option<T>> = Vec::new();
        for (key, v) in map {
            // A paragraph index; a hostile file's huge one is dropped rather than allocated.
            let Some(i) = key.parse::<usize>().ok().filter(|i| *i < 100_000) else { continue };
            if out.len() <= i {
                out.resize_with(i + 1, || None);
            }
            if let Some(slot) = out.get_mut(i) {
                *slot = Some(v);
            }
        }
        Ok(out)
    }
}

/// A show's slide range `(first, last)`, numbered from 1, as `{"first", "last"}`.
pub mod slide_range {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Range {
        first: u32,
        last: u32,
    }

    pub fn serialize<S: Serializer>(range: &Option<(u32, u32)>, s: S) -> Result<S::Ok, S::Error> {
        range.map(|(first, last)| Range { first, last }).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(u32, u32)>, D::Error> {
        Ok(Option::<Range>::deserialize(d)?.map(|r| (r.first, r.last)))
    }
}

/// An animation's repeat count, with "until the next click" (`u32::MAX`) as the word
/// `"untilNextClick"`.
pub mod repeat {
    use super::*;

    /// The word of a repeat until the next click.
    pub const UNTIL_NEXT_CLICK: &str = "untilNextClick";

    #[derive(Serialize, Deserialize)]
    #[serde(untagged)]
    enum Repeat {
        Count(u32),
        Word(String),
    }

    pub fn serialize<S: Serializer>(repeat: &u32, s: S) -> Result<S::Ok, S::Error> {
        if *repeat == u32::MAX { UNTIL_NEXT_CLICK.serialize(s) } else { repeat.serialize(s) }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
        match Repeat::deserialize(d)? {
            Repeat::Count(n) if n != u32::MAX => Ok(n),
            Repeat::Word(word) if word == UNTIL_NEXT_CLICK => Ok(u32::MAX),
            Repeat::Count(n) => Err(serde::de::Error::custom(format!("`repeat` is {n}: a count, or \"{UNTIL_NEXT_CLICK}\""))),
            Repeat::Word(word) => Err(serde::de::Error::custom(format!("`repeat` is \"{word}\": a count, or \"{UNTIL_NEXT_CLICK}\""))),
        }
    }
}
