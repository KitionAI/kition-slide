//! The fonts that are files of the kit's package in a page, not compiled in (Kition platform E9c):
//! Droid Sans Fallback for Chinese and Japanese, the stand-ins for the Office fonts, BIZ UDPGothic for
//! text set in a Japanese font and Nanum Gothic for Korean, 16 MB together. The engine knows their names, their characters and their measures before it has
//! them, picks a face as if it had them all, and asks for the file of the one a text needs
//! ([`wanted`]). Until it came the text takes a guessed room and is not drawn.
//!
//! A text box that fits its text keeps its height in the deck, so a command's text is looked
//! through before it is measured: see `command_fonts` in the kit's bindings.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kition_fontbook::kition_fonts::{
    ARIMO_ITALIC_VARIABLE, ARIMO_VARIABLE, BIZUDP_GOTHIC_REGULAR, CALADEA_BOLD, CALADEA_REGULAR, CARLITO_BOLD, CARLITO_BOLD_ITALIC, CARLITO_ITALIC,
    CARLITO_REGULAR, COUSINE_BOLD, COUSINE_REGULAR, DROID_SANS_FALLBACK_FULL, NANUM_GOTHIC_REGULAR, TINOS_BOLD, TINOS_REGULAR,
};
use kition_fontbook::{Package, PackagedFont};

use crate::{FontDb, FontFace};

/// A font of the package with the measures its file has, so the lines of a text set in its family
/// do not move when it comes. In font units, up and down both positive.
pub(crate) struct Shipped {
    pub(crate) font: &'static PackagedFont,
    pub(crate) upem: f64,
    pub(crate) ascent: f64,
    pub(crate) descent: f64,
    pub(crate) cap_height: f64,
    pub(crate) x_height: f64,
}

const fn shipped(font: &'static PackagedFont, upem: f64, [ascent, descent]: [f64; 2], [cap_height, x_height]: [f64; 2]) -> Shipped {
    Shipped { font, upem, ascent, descent, cap_height, x_height }
}

/// In the order the database holds them: a character several of them have, and no other face, is
/// drawn with the first, as in a native build, whose fonts are in this order too
/// (`fonts/manifest.txt` of kition-fonts): Chinese text is all in Droid Sans Fallback.
pub(crate) static PACKAGE: [Shipped; 15] = [
    shipped(&DROID_SANS_FALLBACK_FULL, 256.0, [267.0, 68.0], [183.0, 137.0]),
    shipped(&CARLITO_REGULAR, 2048.0, [1950.0, 550.0], [1314.0, 978.0]),
    shipped(&CARLITO_BOLD, 2048.0, [1950.0, 550.0], [1328.0, 993.0]),
    shipped(&CARLITO_ITALIC, 2048.0, [1950.0, 550.0], [1314.0, 983.0]),
    shipped(&CARLITO_BOLD_ITALIC, 2048.0, [1950.0, 550.0], [1328.0, 993.0]),
    shipped(&CALADEA_REGULAR, 1000.0, [900.0, 250.0], [667.0, 467.0]),
    shipped(&CALADEA_BOLD, 1000.0, [900.0, 250.0], [667.0, 484.0]),
    shipped(&ARIMO_VARIABLE, 2048.0, [1854.0, 434.0], [1409.0, 1082.0]),
    shipped(&ARIMO_ITALIC_VARIABLE, 2048.0, [1854.0, 434.0], [1409.0, 1082.0]),
    shipped(&TINOS_REGULAR, 2048.0, [1825.0, 443.0], [1341.0, 940.0]),
    shipped(&TINOS_BOLD, 2048.0, [1825.0, 443.0], [1341.0, 940.0]),
    shipped(&COUSINE_REGULAR, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&COUSINE_BOLD, 2048.0, [1705.0, 615.0], [1349.0, 1082.0]),
    shipped(&BIZUDP_GOTHIC_REGULAR, 2048.0, [1802.0, 246.0], [1567.0, 1108.0]),
    shipped(&NANUM_GOTHIC_REGULAR, 1000.0, [856.0, 144.0], [743.0, 542.0]),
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
/// Whether the database has the package's fonts: in a page.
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

/// The width a character gets until its font came, in ems: none for a mark on another character
/// or a joiner, a full one for the scripts whose characters fill a square, half a one for the others.
pub(crate) fn guessed_width(c: char) -> f64 {
    let code = u32::from(c);
    if unicode_bidi::bidi_class(c) == unicode_bidi::BidiClass::NSM || matches!(code, 0x200B..=0x200F | 0x2060..=0x2064 | 0xFEFF) {
        0.0
    } else if (0x1100..0x1200).contains(&code) || (code >= 0x2E80 && !(0xFF61..=0xFFDC).contains(&code)) {
        1.0
    } else {
        0.5
    }
}

/// The files of the package that text needs and that have not come, by name.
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

/// Whether a file of the package is still to come; false in a build with every font compiled in.
pub fn awaits() -> bool {
    in_use() && files().fonts().any(|(_, _, to_come)| to_come)
}

/// Adds a file of the package; `bytes` is empty when it could not be read, and the engine does
/// without it then. Answers how many faces it added.
pub fn add(file: &str, bytes: Vec<u8>) -> usize {
    let Some(at) = files().settle(file) else { return 0 };
    FontDb::global().settle_package(at, bytes)
}

/// Has this process use the fonts a page has: those compiled into the web build, and the package's
/// as files still to come. For the tests, before anything is laid out.
#[doc(hidden)]
pub fn as_in_a_page() {
    crate::no_system_fonts();
    let web = |face: &FontFace| ["Inter", crate::LAST_RESORT_FAMILY].contains(&face.family.as_str());
    IN_USE.store(true, Ordering::Relaxed);
    *files() = Package::new(&FONTS);
    FontDb::global().keep_and_add(web, to_come());
}

/// The faces of the package's fonts, their files still to come: one for each named style of a
/// variable font, as its file gives them.
pub(crate) fn to_come() -> Vec<Arc<FontFace>> {
    PACKAGE.iter().enumerate().flat_map(|(at, shipped)| FontFace::to_come(at, shipped)).map(Arc::new).collect()
}

#[cfg(test)]
#[path = "package_tests.rs"]
mod tests;
