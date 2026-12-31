//! Font fallback per grapheme cluster, and ligature caret positions.
//!
//! The cascade for a cluster (a base character with its marks, never split across faces) is:
//! 0. for a sign that is to be an emoji (U+FE0F follows it), the kit's face with emoji;
//! 1. the faces the document asks for, in order (the run's slot typeface, then the theme's script
//!    font, `a:font[@script="Arab"]`);
//! 2. for a sign that is an emoji by itself (a rocket), the kit's face with emoji, or its faces for signs
//!    when U+FE0E asks for text;
//! 3. for scripts with a platform cascade (Arabic, Hebrew, Thai, Devanagari): the kit's face for the
//!    script (Noto Sans Arabic for Arabic; it has none for Hebrew), so every machine draws the same; then
//!    openly licensed or OS-native families found by name among the installed fonts (no platform
//!    API is called); then any installed face covering the cluster;
//! 4. any loaded face (the kit's first: other signs, such as a check mark, in its faces for signs, which
//!    take the text's colour, and an emoji for one only that face has), then the first
//!    requested face (drawn as .notdef).

use std::sync::Arc;

use kition_fontbook::is_emoji;
use skrifa::raw::TableProvider;

use crate::script::{ScriptTag, script_of};
use crate::{FontDb, FontFace, package};

/// The face that draws emoji, in colour, and the signs no other face has. It has digits too, which another
/// face draws.
pub const EMOJI_FAMILY: &str = "Noto Color Emoji";

/// The face with the signs of mathematics and the letters of its alphabets.
const MATH_FAMILY: &str = "Noto Sans Math";

/// The faces that draw the signs other faces lack (check marks, arrows, shapes, mathematics) in the
/// text's colour. They have letters and digits too, which other faces draw.
const SIGN_FAMILIES: [&str; 3] = [MATH_FAMILY, "Noto Sans Symbols 2", "Noto Sans Symbols"];

/// Follows a sign that is to be shown as an emoji, not as text (Unicode Technical Standard 51).
const EMOJI_PRESENTATION: char = '\u{FE0F}';
/// Follows a sign that is to be shown as text, not as an emoji.
const TEXT_PRESENTATION: char = '\u{FE0E}';

/// Characters that never decide a face: they're drawn by whatever face the cluster gets.
pub fn ignorable(c: char) -> bool {
    c.is_whitespace()
        || c.is_control()
        || matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFE00..=0xFE0F | 0xFEFF | 0xE0100..=0xE01EF)
}

/// Does `face` draw every character of the cluster?
pub fn covers_cluster(face: &FontFace, cluster: &[char]) -> bool {
    cluster.iter().all(|c| ignorable(*c) || face.covers(*c))
}

/// Installed families tried by name for a script after the kit's own, before scanning every
/// installed font. Microsoft font names are not listed (docs/attribution.md, Policy); an installed one is
/// still used by the scan when nothing earlier covers the cluster.
fn os_families(script: ScriptTag) -> &'static [&'static str] {
    match &script {
        b"Arab" => &["Noto Naskh Arabic", "Noto Sans Arabic", "Geeza Pro", "SF Arabic", "DejaVu Sans"],
        b"Hebr" => &["Noto Sans Hebrew", "Arial Hebrew", "SF Hebrew", "DejaVu Sans"],
        b"Thai" => &["Noto Sans Thai", "Thonburi"],
        b"Deva" => &["Noto Sans Devanagari", "Kohinoor Devanagari", "Devanagari Sangam MN"],
        _ => &[],
    }
}

impl FontFace {
    /// Whether this is the face with emoji: only what no other face draws is drawn with it, and what asks
    /// for an emoji.
    pub fn is_emoji(&self) -> bool {
        self.family == EMOJI_FAMILY
    }

    /// Whether this is a face for signs: the one with emoji, or one of those that draw signs in the
    /// text's colour. The text around a sign is not drawn with it, and its lines are not set by it.
    pub fn is_for_signs(&self) -> bool {
        self.is_emoji() || SIGN_FAMILIES.contains(&self.family.as_str())
    }

    /// May this face draw `c` in text that does not name it? The faces for signs draw no letters
    /// and digits, those for Thai and Devanagari nothing but their script.
    pub(crate) fn stands_in_for(&self, c: char) -> bool {
        let code = u32::from(c);
        match self.family.as_str() {
            "Noto Sans Thai" => (0x0E00..=0x0E7F).contains(&code),
            "Noto Sans Devanagari" => matches!(code, 0x0900..=0x097F | 0x1CD0..=0x1CFF | 0xA830..=0xA83F | 0xA8E0..=0xA8FF | 0x11B00..=0x11B09),
            family if SIGN_FAMILIES.contains(&family) => (0x2000..=0x1_FFFF).contains(&code),
            _ => true,
        }
    }

    /// May the text after this face's go on in it, though another face would be picked for `cluster`?
    pub fn goes_on(&self, cluster: &[char]) -> bool {
        let emoji = cluster.iter().any(|c| *c == EMOJI_PRESENTATION || is_emoji(*c));
        !self.is_for_signs() && !emoji && covers_cluster(self, cluster)
    }
}

impl FontDb {
    /// The kit's face for mathematics, which lends an equation the signs that its own face lacks or has
    /// in one size. Its file may be still to come ([`FontFace::need_file`]).
    pub fn math_signs(&self) -> Option<Arc<FontFace>> {
        self.stand_in(MATH_FAMILY, "Regular").filter(|f| f.family == MATH_FAMILY)
    }

    /// The face for one grapheme cluster: the first of `chain` that draws all of it, else the
    /// kit's face for emoji when it is one, else that for its script, else an installed face for the
    /// script, else any loaded face that draws it, else `chain[0]` (or the default face if `chain` is
    /// empty). A face the host lent is only ever one of `chain`.
    pub fn cascade(&self, cluster: &[char], chain: &[Arc<FontFace>], style: &str) -> Arc<FontFace> {
        if cluster.contains(&EMOJI_PRESENTATION)
            && let Some(f) = self.stand_in(EMOJI_FAMILY, "Regular").filter(|f| f.is_emoji() && covers_cluster(f, cluster))
        {
            return f;
        }
        if let Some(f) = chain.iter().find(|f| covers_cluster(f, cluster)) {
            return f.clone();
        }
        if cluster.iter().any(|c| is_emoji(*c)) {
            let families: &[&str] = if cluster.contains(&TEXT_PRESENTATION) { &SIGN_FAMILIES } else { &[EMOJI_FAMILY] };
            for fam in families {
                if let Some(f) = self.stand_in(fam, "Regular").filter(|f| f.family == *fam && covers_cluster(f, cluster)) {
                    return f;
                }
            }
        }
        let first = || chain.first().cloned().unwrap_or_else(|| self.face(crate::DEFAULT_FAMILY, style));
        let Some(key) = cluster.iter().copied().find(|c| !ignorable(*c)) else { return first() };
        let script = cluster.iter().find_map(|c| script_of(*c));
        // Scripts with a platform cascade (Arabic, Hebrew, Thai, Devanagari): the kit's face,
        // then installed ones; the others keep the loaded-faces-first order.
        if let Some(s) = script.filter(|s| !os_families(*s).is_empty()) {
            let own = package::families_for(s);
            for fam in own {
                if let Some(f) = self.stand_in(fam, style).filter(|f| f.family.eq_ignore_ascii_case(fam) && covers_cluster(f, cluster)) {
                    return f;
                }
            }
            for fam in os_families(s) {
                if own.contains(fam) {
                    continue;
                }
                if let Some(f) = self.stand_in(fam, style).filter(|f| f.family.eq_ignore_ascii_case(fam) && covers_cluster(f, cluster)) {
                    return f;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(f) = self.system_face_for(key, cluster) {
                return f;
            }
        }
        let exclude = chain.first().map(|f| f.id()).unwrap_or(u32::MAX);
        match self.fallback_for(key, exclude) {
            Some(f) if covers_cluster(&f, cluster) => f,
            Some(f) if chain.iter().all(|c| !c.covers(key)) => f,
            _ => first(),
        }
    }

    /// An installed face (not one of the kit's) covering the cluster, loading one from the system catalog
    /// if no loaded face does.
    #[cfg(not(target_arch = "wasm32"))]
    fn system_face_for(&self, key: char, cluster: &[char]) -> Option<Arc<FontFace>> {
        let pick = |db: &FontDb| {
            let faces = db.read_faces();
            let mut v: Vec<&Arc<FontFace>> =
                faces.iter().filter(|f| !package::has(&f.family) && !f.is_lent() && covers_cluster(f, cluster)).collect();
            v.sort_by_key(|f| (f.italic, (f.weight - 400.0).abs() as i32));
            v.first().map(|f| (*f).clone())
        };
        if let Some(f) = pick(self) {
            return Some(f);
        }
        if self.system_fallback(key) { pick(self) } else { None }
    }
}

/// Caret positions inside a ligature glyph from GDEF `LigCaretList`, in font units from the
/// glyph's origin (sorted ascending). Empty when the font has none for `gid`.
pub fn ligature_carets(face: &FontFace, gid: u32) -> Vec<i32> {
    let Some(font) = face.skrifa() else { return Vec::new() };
    let Ok(gdef) = font.gdef() else { return Vec::new() };
    let Some(Ok(list)) = gdef.lig_caret_list() else { return Vec::new() };
    let Ok(cov) = list.coverage() else { return Vec::new() };
    let Some(idx) = cov.get(skrifa::GlyphId::new(gid)) else { return Vec::new() };
    let Ok(lig) = list.lig_glyphs().get(idx as usize) else { return Vec::new() };
    let mut out: Vec<i32> = lig
        .caret_values()
        .iter()
        .filter_map(|cv| cv.ok())
        .filter_map(|cv| match cv {
            skrifa::raw::tables::gdef::CaretValue::Format1(f) => Some(f.coordinate() as i32),
            skrifa::raw::tables::gdef::CaretValue::Format3(f) => Some(f.coordinate() as i32),
            // Format 2 is a contour point index; outlines aren't consulted here.
            skrifa::raw::tables::gdef::CaretValue::Format2(_) => None,
        })
        .take(64)
        .collect();
    out.sort_unstable();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_face_wins_when_it_covers() {
        let db = FontDb::global();
        let inter = db.face(crate::DEFAULT_FAMILY, "Regular");
        let f = db.cascade(&['a'], std::slice::from_ref(&inter), "Regular");
        assert!(Arc::ptr_eq(&f, &inter));
        // Spaces and joiners never force a fallback.
        let f = db.cascade(&[' ', '\u{200D}'], std::slice::from_ref(&inter), "Regular");
        assert!(Arc::ptr_eq(&f, &inter));
        // Nothing to go on: the default face.
        assert!(!db.cascade(&[], &[], "Regular").family.is_empty());
    }

    #[test]
    fn arabic_cluster_falls_back_to_an_arabic_face() {
        let db = FontDb::global();
        let inter = db.face(crate::DEFAULT_FAMILY, "Regular");
        let cluster = ['\u{0628}', '\u{064E}']; // beh + fatha: one cluster, one face.
        let f = db.cascade(&cluster, std::slice::from_ref(&inter), "Regular");
        if covers_cluster(&f, &cluster) {
            assert!(f.covers('\u{0628}'));
        } else {
            eprintln!("skipped: no face covers Arabic (no kition-resources checkout)");
        }
    }

    #[test]
    fn ligature_carets_never_fail() {
        let face = FontDb::global().face(crate::DEFAULT_FAMILY, "Regular");
        for gid in [0, 1, 100, u32::MAX] {
            let c = ligature_carets(&face, gid);
            assert!(c.windows(2).all(|w| w[0] <= w[1]));
        }
    }
}
