//! The fonts the kit draws with, files its host brings (Kition platform E9c; `fonts/<group>/<file>` in
//! `resources.lock.json`), the same in a page and in the headless program. The engine knows their
//! names, their characters and their measures before it has them, picks a face as if it had them all,
//! and asks for the file of the one a text needs ([`wanted`]). Until it came the page draws the text's
//! characters with a font of its system ([`interim_text`]); one it did not draw takes the room it has, or half
//! an em for a letter.
//!
//! A text box that fits its text keeps its height in the deck, so a command's text is looked
//! through before it is measured: see `command_fonts` in the kit's bindings.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kition_fontbook::interim::InterimText;
use kition_fontbook::kition_fonts::{
    ARIMO_ITALIC_VARIABLE, ARIMO_VARIABLE, BIZUD_MINCHO_REGULAR, BIZUDP_GOTHIC_REGULAR, BRICOLAGE_GROTESQUE_VARIABLE, CALADEA_BOLD,
    CALADEA_BOLD_ITALIC, CALADEA_ITALIC, CALADEA_REGULAR, CARLITO_BOLD, CARLITO_BOLD_ITALIC, CARLITO_ITALIC, CARLITO_REGULAR, COUSINE_BOLD,
    COUSINE_BOLD_ITALIC, COUSINE_ITALIC, COUSINE_REGULAR, DROID_SANS_FALLBACK_FULL, INTER_VARIABLE, JET_BRAINS_MONO_VARIABLE, LORA_VARIABLE,
    MA_SHAN_ZHENG_REGULAR, NANUM_GOTHIC_REGULAR, NOTO_COL_RV1, NOTO_SANS_ARABIC_VARIABLE, NOTO_SANS_DEVANAGARI_VARIABLE, NOTO_SANS_MATH_REGULAR,
    NOTO_SANS_SYMBOLS_VARIABLE, NOTO_SANS_SYMBOLS2_REGULAR, NOTO_SANS_THAI_VARIABLE, SCREEN_SANS_SC_BOLD, SCREEN_SANS_SC_REGULAR,
    SHIPPORI_MINCHO_REGULAR, SMILEY_SANS_OBLIQUE, TINOS_BOLD, TINOS_BOLD_ITALIC, TINOS_ITALIC, TINOS_REGULAR,
};
use kition_fontbook::{Package, PackagedFont};

use crate::{FontDb, FontFace};

/// An axis of a variable font: its tag, its name, the values it goes from and to with its default
/// between them, and the value every style the font names has; none for the weight, which each of
/// them has its own.
pub(crate) type Axis = ([u8; 4], &'static str, [f32; 3], Option<f32>);

/// A font of the kit with the measures its file has, so the lines of a text set in its family do
/// not move when it comes. In font units, up and down both positive.
pub(crate) struct Shipped {
    pub(crate) font: &'static PackagedFont,
    pub(crate) upem: f64,
    pub(crate) ascent: f64,
    pub(crate) descent: f64,
    pub(crate) cap_height: f64,
    x_height: f64,
    /// The x-height of each weight a hundred apart from the lightest on, of a variable font whose
    /// letters grow with it.
    x_heights: &'static [f64],
    /// The axes of a font that has others than its weight.
    axes: &'static [Axis],
}

impl Shipped {
    const fn with_axes(mut self, axes: &'static [Axis]) -> Self {
        self.axes = axes;
        self
    }

    const fn with_x_heights(mut self, heights: &'static [f64]) -> Self {
        self.x_heights = heights;
        self
    }

    /// The x-height of its letters at `weight`.
    pub(crate) fn x_height(&self, weight: u16) -> f64 {
        let lightest = self.font.weights.map_or(weight, |(lightest, _)| lightest);
        self.x_heights.get(usize::from(weight.saturating_sub(lightest) / 100)).copied().unwrap_or(self.x_height)
    }

    /// The axes, as the file lists them.
    pub(crate) fn axes(&self) -> Vec<Axis> {
        let weight = |(lightest, heaviest): (u16, u16)| (*b"wght", "Weight", [lightest, self.font.weight, heaviest].map(f32::from), None);
        if self.axes.is_empty() { self.font.weights.map(weight).into_iter().collect() } else { self.axes.to_vec() }
    }
}

const fn shipped(font: &'static PackagedFont, upem: f64, [ascent, descent]: [f64; 2], [cap_height, x_height]: [f64; 2]) -> Shipped {
    Shipped { font, upem, ascent, descent, cap_height, x_height, x_heights: &[], axes: &[] }
}

const INTER_AXES: &[Axis] = &[(*b"opsz", "Optical size", [14.0, 14.0, 32.0], Some(14.0)), (*b"wght", "Weight", [100.0, 400.0, 900.0], None)];
const BRICOLAGE_AXES: &[Axis] = &[
    (*b"opsz", "Optical size", [12.0, 96.0, 96.0], Some(14.0)),
    (*b"wght", "Weight", [200.0, 800.0, 800.0], None),
    (*b"wdth", "Width", [75.0, 100.0, 100.0], Some(100.0)),
];
const BRICOLAGE_X_HEIGHTS: &[f64] = &[512.0, 515.0, 517.0, 520.0, 523.0, 525.0, 528.0];
/// Of Noto Sans Arabic and Noto Sans Symbols.
const NOTO_X_HEIGHTS: &[f64] = &[528.0, 530.0, 532.0, 536.0, 539.0, 542.0, 546.0, 549.0, 553.0];
/// Of Noto Sans Arabic, Noto Sans Thai and Noto Sans Devanagari.
const NOTO_AXES: &[Axis] = &[(*b"wght", "Weight", [100.0, 400.0, 900.0], None), (*b"wdth", "Width", [62.5, 100.0, 100.0], Some(100.0))];

/// The files of the groups `kit.json` names. A character that the text's own face lacks is drawn in
/// the first regular face that has it, Inter before the others: Chinese text is all in Droid Sans
/// Fallback. The faces for signs come after the others, that for mathematics before the two for symbols (a
/// formula written as text needs one file then), and the one with emoji is the last; what they
/// draw of their characters says [`FontFace::stands_in_for`].
pub(crate) static PACKAGE: [Shipped; 38] = [
    shipped(&DROID_SANS_FALLBACK_FULL, 256.0, [267.0, 68.0], [183.0, 137.0]),
    shipped(&INTER_VARIABLE, 2048.0, [1984.0, 494.0], [1490.0, 1118.0]).with_axes(INTER_AXES),
    shipped(&LORA_VARIABLE, 1000.0, [1006.0, 274.0], [700.0, 500.0]),
    shipped(&JET_BRAINS_MONO_VARIABLE, 1000.0, [1020.0, 300.0], [730.0, 550.0]),
    shipped(&BRICOLAGE_GROTESQUE_VARIABLE, 1000.0, [930.0, 270.0], [660.0, 528.0]).with_axes(BRICOLAGE_AXES).with_x_heights(BRICOLAGE_X_HEIGHTS),
    shipped(&CARLITO_REGULAR, 2048.0, [1950.0, 550.0], [1314.0, 978.0]),
    shipped(&CARLITO_BOLD, 2048.0, [1950.0, 550.0], [1328.0, 993.0]),
    shipped(&CARLITO_ITALIC, 2048.0, [1950.0, 550.0], [1314.0, 983.0]),
    shipped(&CARLITO_BOLD_ITALIC, 2048.0, [1950.0, 550.0], [1328.0, 993.0]),
    shipped(&CALADEA_REGULAR, 1000.0, [900.0, 250.0], [667.0, 467.0]),
    shipped(&CALADEA_BOLD, 1000.0, [900.0, 250.0], [667.0, 484.0]),
    shipped(&CALADEA_ITALIC, 1000.0, [900.0, 250.0], [667.0, 467.0]),
    shipped(&CALADEA_BOLD_ITALIC, 1000.0, [900.0, 250.0], [667.0, 484.0]),
    shipped(&TINOS_REGULAR, 2048.0, [1825.0, 443.0], [1341.0, 940.0]),
    shipped(&TINOS_BOLD, 2048.0, [1825.0, 443.0], [1341.0, 940.0]),
    shipped(&TINOS_ITALIC, 2048.0, [1825.0, 443.0], [1341.0, 940.0]),
    shipped(&TINOS_BOLD_ITALIC, 2048.0, [1825.0, 443.0], [1341.0, 941.0]),
    shipped(&COUSINE_REGULAR, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&COUSINE_BOLD, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&COUSINE_ITALIC, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&COUSINE_BOLD_ITALIC, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&ARIMO_VARIABLE, 2048.0, [1854.0, 434.0], [1409.0, 1082.0]),
    shipped(&ARIMO_ITALIC_VARIABLE, 2048.0, [1854.0, 434.0], [1409.0, 1082.0]),
    shipped(&MA_SHAN_ZHENG_REGULAR, 1000.0, [880.0, 120.0], [760.0, 506.0]),
    shipped(&BIZUDP_GOTHIC_REGULAR, 2048.0, [1802.0, 246.0], [1567.0, 1108.0]),
    shipped(&BIZUD_MINCHO_REGULAR, 2048.0, [1802.0, 246.0], [1567.0, 1108.0]),
    shipped(&NOTO_SANS_ARABIC_VARIABLE, 1000.0, [1374.0, 738.0], [714.0, 536.0]).with_axes(NOTO_AXES).with_x_heights(NOTO_X_HEIGHTS),
    shipped(&NOTO_SANS_THAI_VARIABLE, 1000.0, [1061.0, 450.0], [714.0, 556.0]).with_axes(NOTO_AXES),
    shipped(&NOTO_SANS_DEVANAGARI_VARIABLE, 1000.0, [896.0, 408.0], [622.0, 536.0]).with_axes(NOTO_AXES),
    shipped(&SHIPPORI_MINCHO_REGULAR, 1000.0, [1160.0, 288.0], [726.0, 480.0]),
    shipped(&NANUM_GOTHIC_REGULAR, 1000.0, [856.0, 144.0], [743.0, 542.0]),
    shipped(&SMILEY_SANS_OBLIQUE, 1000.0, [970.0, 230.0], [778.0, 580.0]),
    shipped(&SCREEN_SANS_SC_BOLD, 1000.0, [880.0, 120.0], [733.0, 550.0]),
    shipped(&SCREEN_SANS_SC_REGULAR, 1000.0, [880.0, 120.0], [733.0, 541.0]),
    shipped(&NOTO_SANS_MATH_REGULAR, 1000.0, [1069.0, 423.0], [714.0, 536.0]),
    shipped(&NOTO_SANS_SYMBOLS2_REGULAR, 1000.0, [1069.0, 630.0], [945.0, 536.0]),
    shipped(&NOTO_SANS_SYMBOLS_VARIABLE, 1000.0, [1480.0, 570.0], [714.0, 536.0]).with_x_heights(NOTO_X_HEIGHTS),
    shipped(&NOTO_COL_RV1, 1024.0, [950.0, 250.0], [717.0, 512.0]),
];

static FONTS: [&PackagedFont; PACKAGE.len()] = {
    let mut fonts = [&DROID_SANS_FALLBACK_FULL; PACKAGE.len()];
    let mut at = 0;
    while at < PACKAGE.len() {
        fonts[at] = PACKAGE[at].font;
        at += 1;
    }
    fonts
};
static FILES: Mutex<Package> = Mutex::new(Package::new(&FONTS));
/// Whether the fonts are the files the host brings: in a page and in the headless program.
static IN_USE: AtomicBool = AtomicBool::new(cfg!(target_arch = "wasm32"));

fn files() -> MutexGuard<'static, Package> {
    FILES.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn in_use() -> bool {
    IN_USE.load(Ordering::Relaxed)
}

/// A text is measured or drawn with the font at `at`, whose file is still to come.
pub(crate) fn want(at: usize) {
    files().want(at);
}

/// `text` is laid out with the font at `at` at `weight`, whose file is still to come: that is asked for, and
/// the page draws the characters until it came ([`interim_text`]).
pub(crate) fn want_text(at: usize, weight: f32, text: impl IntoIterator<Item = char>) {
    files().want_text(at, weight.round() as u16, text);
}

/// The characters laid out with fonts still to come that the page did not draw yet (engine contract E9c).
pub fn interim_text() -> Vec<InterimText> {
    files().interim_text()
}

/// Takes characters the page drew for `file` at `weight` with a font of its system: text is laid out and drawn
/// with them until the file came. Answers whether it took any.
pub fn add_interim_glyphs(file: &str, weight: u16, glyphs: &[i32]) -> bool {
    files().add_interim(file, weight, glyphs).is_some()
}

/// What the page drew for the font at `at` at `weight`, as a font file.
pub(crate) fn interim(at: usize, weight: f32) -> Option<Arc<Vec<u8>>> {
    files().interim(at, weight.round() as u16)
}

/// The width a character gets until its font came, in ems: none for a mark on another character
/// or a joiner, the font's own for the scripts whose characters fill a square, half a one for the others.
pub(crate) fn guessed_width(font: &PackagedFont, c: char) -> f64 {
    let code = u32::from(c);
    if unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::NSM || matches!(code, 0x200B..=0x200F | 0x2060..=0x2064 | 0xFEFF) {
        0.0
    } else if (0x1100..0x1200).contains(&code) || (code >= 0x2E80 && !(0xFF61..=0xFFDC).contains(&code)) {
        f64::from(font.full_width.unwrap_or(1000)) / 1000.0
    } else {
        0.5
    }
}

/// The files that text needs and that have not come, each `<group>/<file>`.
pub fn wanted() -> Vec<String> {
    files().wanted().into_iter().map(str::to_owned).collect()
}

/// What `run` answers, and the families of the files that have not come and that a text it measured
/// needs, also when another text asked for them before.
pub fn needed_by<T>(run: impl FnOnce() -> T) -> (T, Vec<&'static str>) {
    let places = || -> Vec<usize> {
        let files = files();
        let wanted = files.wanted();
        files.fonts().filter(|(_, font, _)| wanted.contains(&font.file)).map(|(at, _, _)| at).collect()
    };
    let before = places();
    files().forget_wanted();
    let answer = run();
    let needed = places();
    before.into_iter().for_each(want);
    let mut families: Vec<&'static str> = needed.into_iter().filter_map(|at| Some(FONTS.get(at)?.family)).collect();
    families.dedup();
    (answer, families)
}

/// The faces changed (a host lent some, a file could not be read): what text needs is found out
/// again.
pub fn forget_wanted() {
    files().forget_wanted();
}

/// Whether a file is still to come; false in a process that does not take the files ([`fonts_from_package`]).
pub fn awaits() -> bool {
    in_use() && files().fonts().any(|(_, _, to_come)| to_come)
}

/// Adds a file the host brought; `bytes` is empty when it could not be read, and the engine does
/// without it then. Answers how many faces it added.
pub fn add(file: &str, bytes: Vec<u8>) -> usize {
    let Some(at) = files().settle(file) else { return 0 };
    FontDb::global().settle_package(at, bytes)
}

/// Has this process draw with the files its host brings, as a page does: call it before anything is
/// laid out. Beside them there is only the last-resort face.
pub fn fonts_from_package() {
    IN_USE.store(true, Ordering::Relaxed);
    crate::no_system_fonts();
    *files() = Package::new(&FONTS);
    let mut faces = to_come();
    faces.extend(crate::fontdb::last_resort());
    FontDb::global().keep_and_add(|_| false, faces);
}

/// The families of the kit for a script (ISO 15924) whose text is not left to the first face that has it.
pub(crate) fn families_for(script: crate::ScriptTag) -> &'static [&'static str] {
    match &script {
        b"Arab" => &["Noto Sans Arabic"],
        b"Thai" => &["Noto Sans Thai"],
        b"Deva" => &["Noto Sans Devanagari"],
        _ => &[],
    }
}

/// Whether `family` is one of the kit's.
pub(crate) fn has(family: &str) -> bool {
    FONTS.iter().any(|font| font.family == family)
}

/// The kit's files in a process that takes none from a host: what the tests of the crates that draw
/// text draw it with (feature `testing`), from the kition-resources checkout `KITION_RESOURCES_DIR` names or the
/// one beside the repository. Each with its font, in the order of the kit's; none without a checkout.
#[cfg(any(test, feature = "testing"))]
pub fn checkout() -> &'static [(&'static PackagedFont, &'static [u8])] {
    static FILES: std::sync::OnceLock<Vec<(&'static PackagedFont, &'static [u8])>> = std::sync::OnceLock::new();
    FILES.get_or_init(|| {
        let named = std::env::var_os("KITION_RESOURCES_DIR").filter(|dir| !dir.is_empty()).map(std::path::PathBuf::from);
        let fonts = named.unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../../../../kition-resources").into()).join("fonts");
        FONTS.iter().filter_map(|font| Some((*font, &*std::fs::read(fonts.join(font.file)).ok()?.leak()))).collect()
    })
}

/// The faces of the kit's fonts, their files still to come: one for each named style of a
/// variable font, as its file gives them.
pub(crate) fn to_come() -> Vec<Arc<FontFace>> {
    PACKAGE.iter().enumerate().flat_map(|(at, shipped)| FontFace::to_come(at, shipped)).map(Arc::new).collect()
}

#[cfg(test)]
#[path = "package_tests.rs"]
mod tests;
