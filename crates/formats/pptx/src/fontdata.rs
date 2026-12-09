//! Font files as a presentation embeds them: what a TrueType or OpenType font (or collection)
//! says about itself (its family names, style, weight and embedding licence, read from its
//! `name`, `OS/2` and `head` tables), one face of a collection as a font file of its own, and the
//! Embedded OpenType (EOT) wrapping of a `.fntdata` part (ppt/fonts/fontN.fntdata), written from
//! the public EOT specification (W3C Member Submission, 2008).
//!
//! The writer wraps a font uncompressed (EOT version 0x00020001, no MicroType Express compression,
//! no XOR obfuscation); the reader unwraps uncompressed EOT parts and leaves compressed ones as
//! they are (they are kept byte for byte).

/// The `OS/2` fsType bits that forbid embedding a font in a document: the restricted licence
/// (0x0002, when no less restrictive usage bit is set with it) and bitmap embedding only (0x0200).
const FS_RESTRICTED: u16 = 0x0002;
const FS_USAGE: u16 = 0x000E;
const FS_BITMAP_ONLY: u16 = 0x0200;

/// EOT flags: the font data is MicroType Express compressed, or XORed with 0x50.
const EOT_COMPRESSED: u32 = 0x0000_0004;
const EOT_XOR: u32 = 0x1000_0000;
const EOT_MAGIC: u16 = 0x504C;
/// The EOT version the writer writes (with a root string, empty).
const EOT_VERSION: u32 = 0x0002_0001;

/// The most faces read from a collection, and the most tables of one face.
const MAX_FACES: usize = 256;
const MAX_TABLES: usize = 512;

/// What one face of a font file says about itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    /// Its family names (`name` ID 1, the names documents use), US English first, then the
    /// others in the order the file gives them, each once.
    pub families: Vec<String>,
    /// Every family name (`name` ID 1) and typographic family name (ID 16), with its `name` ID and
    /// Windows language id (0 for another platform's), in the file's order.
    pub names: Vec<(u16, u16, String)>,
    /// Its style (`name` ID 2: Regular, Bold, Italic, Bold Italic).
    pub style: String,
    /// Its full name (`name` ID 4) and version string (`name` ID 5).
    pub full_name: String,
    pub version: String,
    pub bold: bool,
    pub italic: bool,
    /// `OS/2` usWeightClass (400 when the table is missing).
    pub weight: u16,
    /// `OS/2` fsType: the embedding licence.
    pub fs_type: u16,
    pub panose: [u8; 10],
    pub unicode_range: [u32; 4],
    pub code_page_range: [u32; 2],
    /// `head` checkSumAdjustment.
    pub checksum_adjustment: u32,
}

impl Face {
    /// Whether the font's licence lets a document carry it (`OS/2` fsType: not the restricted
    /// licence alone, and not bitmap embedding only).
    pub fn embeddable(&self) -> bool {
        self.fs_type & FS_USAGE != FS_RESTRICTED && self.fs_type & FS_BITMAP_ONLY == 0
    }
}

fn be16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn le16(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// Whether `tag` starts a single font (TrueType or CFF outlines).
fn is_sfnt_tag(tag: u32) -> bool {
    matches!(tag, 0x0001_0000 | 0x4F54_544F /* OTTO */ | 0x7472_7565 /* true */)
}

/// Where each face's table directory starts: one for a font, one per face for a collection;
/// `None` when the bytes are no TrueType or OpenType font.
fn face_starts(bytes: &[u8]) -> Option<Vec<usize>> {
    let tag = be32(bytes, 0)?;
    if is_sfnt_tag(tag) {
        return Some(vec![0]);
    }
    if tag != 0x7474_6366 {
        // Not `ttcf`.
        return None;
    }
    let count = usize::try_from(be32(bytes, 8)?).ok()?;
    if count == 0 || count > MAX_FACES {
        return None;
    }
    let mut starts = Vec::with_capacity(count);
    for i in 0..count {
        let start = usize::try_from(be32(bytes, 12 + 4 * i)?).ok()?;
        if !is_sfnt_tag(be32(bytes, start)?) {
            return None;
        }
        starts.push(start);
    }
    Some(starts)
}

/// The tables of the face whose directory starts at `start`: (tag, offset, length), each within
/// the bytes.
fn tables(bytes: &[u8], start: usize) -> Option<Vec<([u8; 4], usize, usize)>> {
    let count = usize::from(be16(bytes, start.checked_add(4)?)?);
    if count == 0 || count > MAX_TABLES {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let record = start + 12 + 16 * i;
        let tag: [u8; 4] = bytes.get(record..record + 4)?.try_into().ok()?;
        let offset = usize::try_from(be32(bytes, record + 8)?).ok()?;
        let length = usize::try_from(be32(bytes, record + 12)?).ok()?;
        bytes.get(offset..offset.checked_add(length)?)?;
        out.push((tag, offset, length));
    }
    Some(out)
}

fn table<'a>(bytes: &'a [u8], tables: &[([u8; 4], usize, usize)], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let (_, offset, length) = tables.iter().find(|(t, ..)| t == tag)?;
    bytes.get(*offset..offset + length)
}

/// One `name` record's string, decoded: UTF-16BE for the Unicode and Windows platforms, and
/// ASCII for the Macintosh Roman encoding (other Macintosh encodings are skipped).
fn decoded(platform: u16, encoding: u16, raw: &[u8]) -> Option<String> {
    let text = match platform {
        0 | 3 => {
            let units: Vec<u16> = raw.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect();
            String::from_utf16(&units).ok()?
        }
        1 if encoding == 0 && raw.is_ascii() => String::from_utf8(raw.to_vec()).ok()?,
        _ => return None,
    };
    let text = text.trim_end_matches('\0').trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Every string of `name` ID `id` with its Windows language id (0 for another platform's), in the
/// file's order, each (language, string) once.
fn names_with_language(name: &[u8], id: u16) -> Vec<(u16, String)> {
    let (Some(count), Some(strings)) = (be16(name, 2), be16(name, 4)) else { return vec![] };
    let mut out: Vec<(u16, String)> = Vec::new();
    for i in 0..usize::from(count) {
        let record = 6 + 12 * i;
        let (Some(platform), Some(encoding), Some(language), Some(name_id), Some(length), Some(offset)) = (
            be16(name, record),
            be16(name, record + 2),
            be16(name, record + 4),
            be16(name, record + 6),
            be16(name, record + 8),
            be16(name, record + 10),
        ) else {
            break;
        };
        if name_id != id {
            continue;
        }
        let at = usize::from(strings) + usize::from(offset);
        let Some(raw) = name.get(at..at + usize::from(length)) else { continue };
        let Some(text) = decoded(platform, encoding, raw) else { continue };
        let language = if platform == 3 { language } else { 0 };
        if !out.contains(&(language, text.clone())) {
            out.push((language, text));
        }
    }
    out
}

/// Every string of `name` ID `id`, US English (Windows 0x0409) first, then the Windows ones,
/// then the others, each once.
fn names(name: &[u8], id: u16) -> Vec<String> {
    let (Some(count), Some(strings)) = (be16(name, 2), be16(name, 4)) else { return vec![] };
    let mut found: Vec<(u8, String)> = Vec::new();
    for i in 0..usize::from(count) {
        let record = 6 + 12 * i;
        let (Some(platform), Some(encoding), Some(language), Some(name_id), Some(length), Some(offset)) = (
            be16(name, record),
            be16(name, record + 2),
            be16(name, record + 4),
            be16(name, record + 6),
            be16(name, record + 8),
            be16(name, record + 10),
        ) else {
            break;
        };
        if name_id != id {
            continue;
        }
        let at = usize::from(strings) + usize::from(offset);
        let Some(raw) = name.get(at..at + usize::from(length)) else { continue };
        let Some(text) = decoded(platform, encoding, raw) else { continue };
        let rank = match (platform, language) {
            (3, 0x0409) => 0,
            (3, _) => 1,
            _ => 2,
        };
        found.push((rank, text));
    }
    found.sort_by_key(|(rank, _)| *rank);
    let mut out: Vec<String> = Vec::new();
    for (_, text) in found {
        if !out.contains(&text) {
            out.push(text);
        }
    }
    out
}

fn face_at(bytes: &[u8], start: usize) -> Option<Face> {
    let tables = tables(bytes, start)?;
    let name = table(bytes, &tables, b"name")?;
    let families = names(name, 1);
    if families.is_empty() {
        return None;
    }
    let first = |id: u16| names(name, id).into_iter().next().unwrap_or_default();
    let mut face = Face {
        style: Some(first(2)).filter(|s| !s.is_empty()).unwrap_or_else(|| "Regular".into()),
        full_name: first(4),
        version: first(5),
        families,
        names: [1u16, 16]
            .iter()
            .flat_map(|id| names_with_language(name, *id).into_iter().map(move |(language, text)| (*id, language, text)))
            .collect(),
        weight: 400,
        ..Face::default()
    };
    let head = table(bytes, &tables, b"head")?;
    face.checksum_adjustment = be32(head, 8)?;
    let mac_style = be16(head, 44).unwrap_or(0);
    face.bold = mac_style & 1 != 0;
    face.italic = mac_style & 2 != 0;
    if let Some(os2) = table(bytes, &tables, b"OS/2") {
        face.weight = be16(os2, 4).unwrap_or(400);
        face.fs_type = be16(os2, 8).unwrap_or(0);
        if let Some(panose) = os2.get(32..42) {
            face.panose.copy_from_slice(panose);
        }
        for (i, range) in face.unicode_range.iter_mut().enumerate() {
            *range = be32(os2, 42 + 4 * i).unwrap_or(0);
        }
        if let Some(selection) = be16(os2, 62) {
            face.italic = selection & 0x0001 != 0;
            face.bold = selection & 0x0020 != 0;
        }
        if be16(os2, 0).unwrap_or(0) >= 1 {
            for (i, range) in face.code_page_range.iter_mut().enumerate() {
                *range = be32(os2, 78 + 4 * i).unwrap_or(0);
            }
        }
    }
    Some(face)
}

/// What each face of a font file says about itself, in the file's order; `None` when the bytes
/// are no TrueType or OpenType font or collection, or a face cannot be read.
pub fn faces(bytes: &[u8]) -> Option<Vec<Face>> {
    face_starts(bytes)?.into_iter().map(|start| face_at(bytes, start)).collect()
}

/// Face `index` of a font file as a font file of its own: the file itself for a single font, the
/// face's tables copied out for a collection.
pub fn single_face(bytes: &[u8], index: usize) -> Option<Vec<u8>> {
    let starts = face_starts(bytes)?;
    let start = *starts.get(index)?;
    if starts.len() == 1 && start == 0 {
        return Some(bytes.to_vec());
    }
    let tables = tables(bytes, start)?;
    let count = u16::try_from(tables.len()).ok()?;
    let mut out = Vec::new();
    out.extend_from_slice(bytes.get(start..start + 4)?);
    // searchRange, entrySelector and rangeShift for `count` tables.
    let selector = 15 - count.leading_zeros() as u16;
    let range = (1u16 << selector).saturating_mul(16);
    for v in [count, range, selector, count.saturating_mul(16).saturating_sub(range)] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut offset = 12 + 16 * tables.len();
    let mut data = Vec::new();
    for (tag, at, length) in &tables {
        let checksum = bytes.get(start + 12..)?.as_chunks::<16>().0.iter().find(|r| r.starts_with(tag)).and_then(|r| be32(r, 4)).unwrap_or(0);
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum.to_be_bytes());
        out.extend_from_slice(&u32::try_from(offset).ok()?.to_be_bytes());
        out.extend_from_slice(&u32::try_from(*length).ok()?.to_be_bytes());
        data.extend_from_slice(bytes.get(*at..at + length)?);
        while !data.len().is_multiple_of(4) {
            data.push(0);
        }
        offset = 12 + 16 * tables.len() + data.len();
    }
    out.extend_from_slice(&data);
    Some(out)
}

fn push_name(out: &mut Vec<u8>, text: &str) {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    // Padding, then the size in bytes and the UTF-16LE string (no terminator).
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&u16::try_from(units.len()).unwrap_or(0).to_le_bytes());
    if units.len() <= usize::from(u16::MAX) {
        out.extend_from_slice(&units);
    }
}

/// A single font (`font`, not a collection) as an uncompressed Embedded OpenType part named
/// `family`: EOT version 0x00020001, flags 0 (no subsetting, compression or XOR), the header's
/// PANOSE, charset, italic, weight, fsType, Unicode and code page ranges and checksum adjustment
/// taken from the font's tables, then the font's bytes unchanged.
pub fn eot(font: &[u8], family: &str) -> Option<Vec<u8>> {
    let starts = face_starts(font)?;
    if starts != [0] {
        return None;
    }
    let face = face_at(font, 0)?;
    let mut header = Vec::new();
    // EOTSize and FontDataSize are filled in below.
    header.extend_from_slice(&[0; 8]);
    header.extend_from_slice(&EOT_VERSION.to_le_bytes());
    header.extend_from_slice(&0u32.to_le_bytes());
    header.extend_from_slice(&face.panose);
    // DEFAULT_CHARSET.
    header.push(1);
    header.push(u8::from(face.italic));
    header.extend_from_slice(&u32::from(face.weight).to_le_bytes());
    header.extend_from_slice(&face.fs_type.to_le_bytes());
    header.extend_from_slice(&EOT_MAGIC.to_le_bytes());
    for range in face.unicode_range {
        header.extend_from_slice(&range.to_le_bytes());
    }
    for range in face.code_page_range {
        header.extend_from_slice(&range.to_le_bytes());
    }
    header.extend_from_slice(&face.checksum_adjustment.to_le_bytes());
    // Reserved1..4.
    header.extend_from_slice(&[0; 16]);
    push_name(&mut header, family);
    push_name(&mut header, &face.style);
    push_name(&mut header, &face.version);
    push_name(&mut header, &face.full_name);
    // The root string (version 0x00020001): none.
    push_name(&mut header, "");
    let total = u32::try_from(header.len().checked_add(font.len())?).ok()?;
    header[0..4].copy_from_slice(&total.to_le_bytes());
    header[4..8].copy_from_slice(&u32::try_from(font.len()).ok()?.to_le_bytes());
    header.extend_from_slice(font);
    Some(header)
}

/// The font an Embedded OpenType part holds, when it holds it uncompressed (XORed with 0x50 or
/// not); `None` for a compressed part, a damaged one, or bytes that are no EOT.
pub fn from_eot(bytes: &[u8]) -> Option<Vec<u8>> {
    let size = usize::try_from(le32(bytes, 0)?).ok()?;
    let data_size = usize::try_from(le32(bytes, 4)?).ok()?;
    let version = le32(bytes, 8)?;
    let flags = le32(bytes, 12)?;
    if !matches!(version, 0x0001_0000 | 0x0002_0001 | 0x0002_0002) || le16(bytes, 34)? != EOT_MAGIC {
        return None;
    }
    if flags & EOT_COMPRESSED != 0 || size > bytes.len() || data_size == 0 || data_size > size {
        return None;
    }
    let mut font = bytes.get(size - data_size..size)?.to_vec();
    if flags & EOT_XOR != 0 {
        for b in &mut font {
            *b ^= 0x50;
        }
    }
    faces(&font).filter(|faces| faces.len() == 1).map(|_| font)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    const HACK: &[u8] = include_bytes!("../../../../assets/fonts/Hack-Regular.ttf");
    const UBUNTU: &[u8] = include_bytes!("../../../../assets/fonts/Ubuntu-Light.ttf");

    #[test]
    fn a_font_says_its_names_and_licence() {
        let hack = faces(HACK).unwrap();
        assert_eq!(hack.len(), 1);
        assert_eq!(hack[0].families, ["Hack"]);
        assert_eq!(hack[0].style, "Regular");
        assert_eq!(hack[0].weight, 400);
        assert!(hack[0].embeddable() && !hack[0].bold && !hack[0].italic);
        let ubuntu = faces(UBUNTU).unwrap();
        assert_eq!(ubuntu[0].families, ["Ubuntu Light"]);
        assert_eq!(ubuntu[0].weight, 300);
        assert!(faces(b"not a font at all").is_none());
    }

    #[test]
    fn eot_wraps_the_font_unchanged() {
        let part = eot(HACK, "Hack").unwrap();
        assert_eq!(le32(&part, 0).unwrap() as usize, part.len());
        assert_eq!(le32(&part, 4).unwrap() as usize, HACK.len());
        assert_eq!(le32(&part, 8).unwrap(), 0x0002_0001);
        assert_eq!(le32(&part, 12).unwrap(), 0);
        assert_eq!(le16(&part, 34).unwrap(), 0x504C);
        assert_eq!(from_eot(&part).unwrap(), HACK);
        // XORed font data reads the same.
        let mut xored = part.clone();
        let start = part.len() - HACK.len();
        xored[12..16].copy_from_slice(&EOT_XOR.to_le_bytes());
        for b in &mut xored[start..] {
            *b ^= 0x50;
        }
        assert_eq!(from_eot(&xored).unwrap(), HACK);
        // A compressed part is left alone.
        let mut compressed = part;
        compressed[12..16].copy_from_slice(&5u32.to_le_bytes());
        assert!(from_eot(&compressed).is_none());
    }

    #[test]
    fn a_collection_face_is_a_font_of_its_own() {
        // A collection of the two fonts, each face's tables where the font had them, moved.
        let mut ttc = Vec::new();
        ttc.extend_from_slice(b"ttcf");
        ttc.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        ttc.extend_from_slice(&2u32.to_be_bytes());
        let first = 20u32;
        let second = first + u32::try_from(HACK.len()).unwrap();
        ttc.extend_from_slice(&first.to_be_bytes());
        ttc.extend_from_slice(&second.to_be_bytes());
        for (font, at) in [(HACK, first), (UBUNTU, second)] {
            let mut moved = font.to_vec();
            let count = usize::from(be16(font, 4).unwrap());
            for i in 0..count {
                let record = 12 + 16 * i;
                let offset = be32(font, record + 8).unwrap() + at;
                moved[record + 8..record + 12].copy_from_slice(&offset.to_be_bytes());
            }
            ttc.extend_from_slice(&moved);
        }
        let read = faces(&ttc).unwrap();
        assert_eq!(read.iter().map(|f| f.families[0].as_str()).collect::<Vec<_>>(), ["Hack", "Ubuntu Light"]);
        let alone = single_face(&ttc, 1).unwrap();
        assert_eq!(faces(&alone).unwrap()[0].families, ["Ubuntu Light"]);
        assert_eq!(single_face(HACK, 0).unwrap(), HACK);
    }
}
