//! The files the kit brings that a deck needs (engine contract E9c): what the engine asks for once
//! the deck opened, after each change, and before a command measures text. The faces are
//! `kition_slide_fonts::package`'s; here is what of a deck uses them.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use kition_kit::KitDocument;
use kition_kit::fonts::FontUse;
use kition_slide_engine::cmd;
use kition_slide_fonts::{FontDb, east_asian_substitutes, package, substitutes};
use kition_slide_model::{HeaderFooter, Master, Slide, SlideFile, SlideId};
use serde_json::Value;

use crate::{SlideDocument, lent_fonts};

/// Counts the changes of which face draws a text: a host lent some, a file could not be read. Every
/// slide is looked through again then. A file that came changes none: it was picked before.
static FACES_CHANGED: AtomicU64 = AtomicU64::new(0);

/// Which face draws a text may have changed.
pub(crate) fn faces_changed() {
    FACES_CHANGED.fetch_add(1, Ordering::Relaxed);
    package::forget_wanted();
}

/// The slides whose text was looked through, with what else their text comes from. They are held,
/// not only their addresses, so a freed slide's address taken by another is never taken for it.
#[derive(Default)]
pub(crate) struct LookedThrough {
    faces: u64,
    masters: Vec<Arc<Master>>,
    footers: HeaderFooter,
    slides: HashMap<SlideId, Arc<Slide>>,
}

impl LookedThrough {
    /// Lays out the text of every slide that is new or changed since the last call, so the fonts it
    /// is drawn with are asked for before the slide is.
    pub(crate) fn update(&mut self, pres: &SlideFile) {
        if !package::awaits() {
            return;
        }
        let faces = FACES_CHANGED.load(Ordering::Relaxed);
        let same_masters = self.masters.len() == pres.masters.len() && self.masters.iter().zip(&pres.masters).all(|(a, b)| Arc::ptr_eq(a, b));
        if self.faces != faces || !same_masters || self.footers != pres.header_footer {
            *self = Self { faces, masters: pres.masters.clone(), footers: pres.header_footer.clone(), slides: HashMap::new() };
        }
        self.slides.retain(|id, _| pres.slides.iter().any(|slide| slide.id == *id));
        for (index, slide) in pres.slides.iter().enumerate() {
            if self.slides.get(&slide.id).is_none_or(|seen| !Arc::ptr_eq(seen, slide)) {
                kition_slide_render::lay_out_text(pres, index);
                self.slides.insert(slide.id, Arc::clone(slide));
            }
        }
    }
}

/// Commands that change the deck and none of its text, by the first part of their ids.
const LEAVE_TEXT: &[&str] = &["animation", "arrange", "comment", "image", "ink", "media", "section", "transition"];

/// The families whose fonts `command` needs while it runs and the engine has not got: those a host
/// can lend that its parameters name, those of the files the kit brings, and those a host
/// can lend, that the deck needs once it ran (a text box that fits its text keeps the height it is
/// given). The command runs on a copy for that; one that cannot run by itself (a step on what a
/// step before it makes) needs what its parameters may be drawn with.
pub(crate) fn of_command(doc: &SlideDocument, command: &str, params: &Value) -> Vec<FontUse> {
    let mut families: Vec<String> = Vec::new();
    let mut add = |family: &str| {
        if !families.iter().any(|known| known.eq_ignore_ascii_case(family)) {
            families.push(family.to_owned());
        }
    };
    let said = Said::of(params);
    let lent = |family: &str| FontDb::global().can_lend(family);
    said.texts.iter().filter(|text| lent(text)).for_each(|family| add(family));
    let edits = cmd::command_specs().iter().find(|spec| spec.id == command).is_none_or(|spec| spec.undoable);
    let leaves_text = command.split_once('.').is_some_and(|(group, _)| LEAVE_TEXT.contains(&group));
    // A notes page has the notes in it, which no slide shows.
    if package::awaits() && matches!(command, "file.export" | "file.print") && params.get("layout").and_then(Value::as_str) == Some("notes") {
        let notes = |pres: &SlideFile| {
            (0..pres.slides.len())
                .for_each(|at| drop(kition_slide_render::lay_out_notes(pres, at, 468.0, 12.0, &kition_slide_render::RenderOpts::default())))
        };
        package::needed_by(|| doc.pres().map(notes)).1.into_iter().for_each(&mut add);
    }
    if package::awaits() && edits && !leaves_text {
        let (ran, needed) = package::needed_by(|| {
            let mut copy = doc.planning().ok()?;
            KitDocument::execute(&mut copy, command, params.clone()).ok()?;
            Some(copy)
        });
        needed.into_iter().for_each(&mut add);
        match ran {
            Some(copy) => {
                let names = |doc: &SlideDocument| doc.pres().map(lent_fonts::families).unwrap_or_default();
                let before = names(doc);
                names(&copy).iter().filter(|font| !before.contains(font) && lent(&font.font_family)).for_each(|font| add(&font.font_family));
            }
            None => package::needed_by(|| said.look_up(doc.pres())).1.into_iter().for_each(&mut add),
        }
    }
    families.into_iter().map(FontUse::family).collect()
}

/// What a command's parameters say, at any depth: its texts, and whether some of them are bold or
/// italic.
#[derive(Default)]
struct Said<'a> {
    texts: Vec<&'a str>,
    bold: bool,
    italic: bool,
}

impl<'a> Said<'a> {
    fn of(params: &'a Value) -> Self {
        let mut said = Self::default();
        let mut left = vec![params];
        while let Some(value) = left.pop() {
            match value {
                Value::String(text) => said.texts.push(text),
                Value::Array(values) => left.extend(values),
                Value::Object(values) => {
                    said.bold |= values.get("bold") == Some(&Value::Bool(true));
                    said.italic |= values.get("italic") == Some(&Value::Bool(true));
                    left.extend(values.values());
                }
                _ => {}
            }
        }
        said
    }

    /// Asks for the faces the texts may be drawn with: those of the families they name and of the
    /// themes, and the ones for the characters those lack.
    fn look_up(&self, pres: Option<&SlideFile>) {
        let db = FontDb::global();
        let themes = pres.iter().flat_map(|pres| &pres.masters).map(|master| &master.theme.fonts);
        let of_themes = themes.flat_map(|fonts| [fonts.major.latin.as_str(), fonts.minor.latin.as_str()]);
        let known = |name: &&str| db.has_family(name) || !substitutes(name).is_empty() || !east_asian_substitutes(name).is_empty();
        let families: BTreeSet<&str> = self.texts.iter().copied().filter(known).chain(of_themes).collect();
        let mut styles = vec!["Regular"];
        styles.extend([(self.bold, "Bold"), (self.italic, "Italic"), (self.bold && self.italic, "Bold Italic")].iter().filter(|s| s.0).map(|s| s.1));
        let faces: Vec<_> = families.iter().flat_map(|family| styles.iter().map(|style| db.face(family, style))).collect();
        for face in faces {
            face.glyph_for(' ');
        }
        // The character after a sign may ask for its emoji or for its text form, which are other faces'.
        let form = |next: &char| matches!(next, '\u{FE0E}' | '\u{FE0F}');
        let characters = |text: &'a str| text.chars().zip(text.chars().skip(1).map(Some).chain([None])).map(move |(c, next)| (c, next.filter(form)));
        let characters: BTreeSet<_> =
            self.texts.iter().flat_map(|text| characters(text)).filter(|(c, form)| !c.is_ascii() || form.is_some()).collect();
        for (c, form) in characters {
            let cluster: Vec<char> = [Some(c), form].into_iter().flatten().collect();
            db.cascade(&cluster, &[], "Regular").glyph_for(c);
        }
    }
}
