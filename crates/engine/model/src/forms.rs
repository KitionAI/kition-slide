//! JSON forms of model values whose Rust shape is a tuple (rule M28: a tuple whose members mean
//! different things is written as an object, and no `null` is written), for `#[serde(with)]`.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Per-point values `(point index, value)` as an object by point index: `{"0": …, "3": …}`.
pub mod by_point {
    use super::*;

    pub fn serialize<T: Serialize, S: Serializer>(items: &[(usize, T)], s: S) -> Result<S::Ok, S::Error> {
        let map: BTreeMap<String, &T> = items.iter().map(|(i, v)| (i.to_string(), v)).collect();
        map.serialize(s)
    }

    pub fn deserialize<'de, T: DeserializeOwned, D: Deserializer<'de>>(d: D) -> Result<Vec<(usize, T)>, D::Error> {
        let map = BTreeMap::<String, T>::deserialize(d)?;
        let mut out: Vec<(usize, T)> = map.into_iter().filter_map(|(k, v)| k.parse::<usize>().ok().map(|i| (i, v))).collect();
        out.sort_by_key(|(i, _)| *i);
        Ok(out)
    }
}

macro_rules! pair_form {
    ($name:ident, $first:literal, $second:literal) => {
        /// A pair of optional values as an object of the ones that are set.
        pub mod $name {
            use super::*;

            #[derive(Default, Serialize, Deserialize)]
            #[serde(default)]
            struct Form<T> {
                #[serde(rename = $first, skip_serializing_if = "Option::is_none")]
                first: Option<T>,
                #[serde(rename = $second, skip_serializing_if = "Option::is_none")]
                second: Option<T>,
            }

            pub fn is_empty<T>(pair: &(Option<T>, Option<T>)) -> bool {
                pair.0.is_none() && pair.1.is_none()
            }

            pub fn serialize<T: Serialize, S: Serializer>(pair: &(Option<T>, Option<T>), s: S) -> Result<S::Ok, S::Error> {
                Form { first: pair.0.as_ref(), second: pair.1.as_ref() }.serialize(s)
            }

            pub fn deserialize<'de, T: DeserializeOwned + Default, D: Deserializer<'de>>(d: D) -> Result<(Option<T>, Option<T>), D::Error> {
                let f = Form::<T>::deserialize(d)?;
                Ok((f.first, f.second))
            }
        }
    };
}

pair_form!(up_down, "up", "down");
pair_form!(axis_titles, "x", "y");

/// A stock chart's up and down bars `(gap width, up fill, down fill)` as
/// `{"gapWidth", "up"?, "down"?}`.
pub mod up_down_bars {
    use super::*;
    use crate::style::Fill;

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Form {
        #[serde(default)]
        gap_width: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        up: Option<Fill>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        down: Option<Fill>,
    }

    pub fn serialize<S: Serializer>(v: &Option<(f64, Option<Fill>, Option<Fill>)>, s: S) -> Result<S::Ok, S::Error> {
        v.as_ref().map(|(gap_width, up, down)| Form { gap_width: *gap_width, up: up.clone(), down: down.clone() }).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(f64, Option<Fill>, Option<Fill>)>, D::Error> {
        Ok(Option::<Form>::deserialize(d)?.map(|f| (f.gap_width, f.up, f.down)))
    }
}

/// A chart's 3-D view `(rotation about x, rotation about y, depth percent)` as
/// `{"rotX", "rotY", "depth"}`.
pub mod view3d {
    use super::*;

    #[derive(Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Form {
        #[serde(default)]
        rot_x: f64,
        #[serde(default)]
        rot_y: f64,
        #[serde(default)]
        depth: f64,
    }

    pub fn serialize<S: Serializer>(v: &Option<(f64, f64, f64)>, s: S) -> Result<S::Ok, S::Error> {
        v.map(|(rot_x, rot_y, depth)| Form { rot_x, rot_y, depth }).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<(f64, f64, f64)>, D::Error> {
        Ok(Option::<Form>::deserialize(d)?.map(|f| (f.rot_x, f.rot_y, f.depth)))
    }
}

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
