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
