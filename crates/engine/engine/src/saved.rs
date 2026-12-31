//! Whether a presentation has changes its file does not (engine contract E4). The rules are those of
//! kition-kit's `SavedState`, which compares KDM states: a presentation here has one only once it is
//! edited, so the presentations are compared ([`DocState::still_saved`]).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use kition_office_core::encryption::Password;
use kition_slide_model::SlideFile;

use crate::DocState;

/// The entries a `.kslide` has beside its presentation ([`DocState::kslide_extra`]).
pub(crate) type Entries = Arc<Vec<(String, Vec<u8>)>>;

/// What a save gave the bytes of: the presentation, and the entries written beside it.
#[derive(Clone, Debug)]
struct Given {
    doc: Arc<SlideFile>,
    entries: Entries,
    /// The password the bytes were encrypted with.
    password: Option<Password>,
}

/// What is known of the saves of a presentation beside [`DocState::saved_doc`], what its file holds.
#[derive(Clone, Debug, Default)]
pub(crate) struct Saves {
    /// What a save gave, until the host says whether it reached the file. It says neither when the
    /// presentation changed while it was written: the file may then hold either.
    given: RefCell<Option<Given>>,
    /// The same, given before the file was read again: the presentation is what was read, and the host
    /// may yet say that this reached the file after all.
    given_before: RefCell<Option<Given>>,
    /// A save before the last one was never answered: the file may hold it until a save is marked.
    superseded: Cell<bool>,
    /// The same of a save of what the file holds already: it says nothing while the file is that, and may
    /// yet be written over another one read in its place.
    repeated: Cell<bool>,
    /// A step was taken back from under another's later one, or a save marked after the presentation
    /// went on: the history's copies no longer tell when it is again what the file holds.
    parted: bool,
    /// The entries the file has, where they are not the presentation's ([`DocState::kslide_extra`]): a
    /// save given before the file was read again reached it.
    entries: Option<Entries>,
    /// The file opens with another password than the presentation's ([`DocState::password`]): a save given
    /// before the file was read again reached it.
    other_password: bool,
    /// No file holds what [`DocState::saved_doc`] is (a recovered presentation).
    no_file: bool,
}

impl DocState {
    /// Whether the presentation has changes its file does not, or may not have.
    pub fn is_dirty(&self) -> bool {
        self.saves.no_file || self.saves.entries.is_some() || self.saves.other_password || !Arc::ptr_eq(&self.doc, &self.saved_doc) || !self.known()
    }

    /// Whether a file holds [`DocState::saved_doc`]: none holds a recovered presentation until it is saved.
    pub fn has_file(&self) -> bool {
        !self.saves.no_file
    }

    /// Whether the file holds [`DocState::saved_doc`] whatever becomes of the saves the host said nothing of:
    /// they gave what it holds, or there are none.
    fn known(&self) -> bool {
        let same = |given: &RefCell<Option<Given>>| given.borrow().as_ref().is_none_or(|given| self.filed(given));
        !self.saves.superseded.get() && same(&self.saves.given) && same(&self.saves.given_before)
    }

    /// Whether what a save gave is what the file holds.
    fn filed(&self, given: &Given) -> bool {
        self.saves.entries.is_none()
            && given.password == self.password
            && Arc::ptr_eq(&given.doc, &self.saved_doc)
            && Arc::ptr_eq(&given.entries, &self.kslide_extra)
    }

    /// A save gave the host the bytes of the presentation as it is now.
    pub fn gave(&self) {
        let now = Given { doc: self.doc.clone(), entries: self.kslide_extra.clone(), password: self.password.clone() };
        if let Some(earlier) = self.saves.given.replace(Some(now)).or_else(|| self.saves.given_before.take()) {
            let kind = if self.filed(&earlier) { &self.saves.repeated } else { &self.saves.superseded };
            kind.set(true);
        }
    }

    /// The bytes given last are in the file. The presentation may have changed since.
    pub fn mark_saved(&mut self) {
        let given = self.saves.given.take().or_else(|| self.saves.given_before.take());
        let entries = given.as_ref().map(|given| given.entries.clone()).filter(|entries| *entries != self.kslide_extra);
        let other_password = given.as_ref().is_some_and(|given| given.password != self.password);
        let changed_since = given.map(|given| given.doc).filter(|given| !self.holds(given));
        self.saves = Saves { parted: self.saves.parted || changed_since.is_some(), entries, other_password, ..Saves::default() };
        self.saved_doc = changed_since.unwrap_or_else(|| self.doc.clone());
        self.opened.saved();
    }

    /// The presentation goes back to what its file holds.
    pub(crate) fn back_to_file(&mut self) {
        self.doc = self.saved_doc.clone();
        if let Some(entries) = self.saves.entries.take() {
            self.kslide_extra = entries;
        }
    }

    /// The bytes given last did not reach the file, which holds what it held before them.
    pub fn save_dropped(&mut self) {
        if self.saves.given.take().is_none() {
            self.saves.given_before.take();
        }
    }

    /// The file, read again, opens with `password` now, or without one: so does the next save. The bytes
    /// given before are of another file, and may yet be written over this one.
    pub(crate) fn opens_with(&mut self, password: Option<Password>) {
        if self.password != password {
            self.saves.superseded.set(self.saves.superseded.get() || self.saves.repeated.take());
            self.password = password;
        }
    }

    /// The file was read again, and the presentation is what it holds, `entries` those beside it. The
    /// answer to a save under way is still about the bytes that gave: until it comes, they may yet be
    /// written over what was read, and so may those of a save another one followed.
    pub(crate) fn took_in(&mut self, entries: Entries) {
        let other_entries = entries != self.kslide_extra;
        if other_entries {
            self.kslide_extra = entries;
        }
        let given = self.saves.given.take().or_else(|| self.saves.given_before.take());
        let given = given.map(|given| {
            let same = given.password == self.password && given.entries == self.kslide_extra && self.holds(&given.doc);
            if same { Given { doc: self.doc.clone(), entries: self.kslide_extra.clone(), ..given } } else { given }
        });
        let repeated = self.saves.repeated.get();
        let another = repeated && (other_entries || !self.holds(&self.saved_doc));
        self.saves = Saves {
            given_before: RefCell::new(given),
            superseded: Cell::new(self.saves.superseded.get() || another),
            repeated: Cell::new(repeated && !another),
            parted: self.saves.parted,
            ..Saves::default()
        };
        self.saved_doc = self.doc.clone();
    }

    /// The presentation is recovered: no file holds it.
    pub(crate) fn recovered(&mut self) {
        self.saves.no_file = true;
    }

    /// A step was taken back that was not the last one of all ([`Saves::parted`]).
    pub(crate) fn part_steps(&mut self) {
        self.saves.parted = true;
    }

    /// After a step taken back or made again: a presentation that is again what the file holds is that,
    /// for the KDM state's result is a new copy. `reference` is the history's copy the step came back
    /// to; only a step that can come back to the file is compared with it.
    pub(crate) fn still_saved(&mut self, reference: &Arc<SlideFile>) {
        if Arc::ptr_eq(&self.doc, &self.saved_doc) || self.saves.no_file {
            return;
        }
        if (self.saves.parted || Arc::ptr_eq(reference, &self.saved_doc)) && self.holds(&self.saved_doc) {
            self.now_filed(self.doc.clone());
        }
    }

    /// `doc` is what the file holds, as [`DocState::saved_doc`] was: a save of that one is one of it.
    pub(crate) fn now_filed(&mut self, doc: Arc<SlideFile>) {
        let was = std::mem::replace(&mut self.saved_doc, doc);
        for given in [self.saves.given.get_mut(), self.saves.given_before.get_mut()].into_iter().flatten() {
            if Arc::ptr_eq(&given.doc, &was) {
                given.doc = self.saved_doc.clone();
            }
        }
    }

    /// Whether the presentation holds what `other` does: the id counter is no content, and two pictures
    /// whose bytes are not here are the same when they wait for the same ones.
    fn holds(&self, other: &Arc<SlideFile>) -> bool {
        Arc::ptr_eq(&self.doc, other) || {
            let mut doc = (*self.doc).clone();
            doc.next_id = other.next_id;
            let media = || doc.media.iter().zip(&other.media).all(|(mine, theirs)| kdm_model::asset::same_bytes(&mine.data, &theirs.data));
            doc == **other && media()
        }
    }
}

/// Regression (issue-saves-in-question): what is still unknown of a file.
#[cfg(test)]
mod tests {
    use serde_json::json;

    use kition_slide_model::{MediaId, MediaItem};

    use super::*;
    use crate::Session;

    fn deck() -> Session {
        let mut s = Session::with_new();
        s.doc_mut().unwrap().mark_saved();
        s
    }

    fn change(s: &mut Session) -> &mut DocState {
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        s.doc_mut().unwrap()
    }

    #[test]
    fn a_save_without_an_answer_stays_in_question_when_the_file_is_read_again() {
        let mut s = deck();
        let st = change(&mut s);
        st.gave();
        let st = change(&mut s);
        st.took_in(st.kslide_extra.clone());
        assert!(st.is_dirty(), "the bytes given may yet be written over what was read");
        st.save_dropped();
        assert!(!st.is_dirty(), "they did not reach the file: it holds what was read");
        let st = change(&mut s);
        st.gave();
        st.took_in(st.kslide_extra.clone());
        assert!(!st.is_dirty(), "the save gave what the file holds");
    }

    #[test]
    fn a_save_that_another_followed_stays_in_question_when_the_file_is_read_again() {
        let mut s = deck();
        change(&mut s).gave();
        change(&mut s).gave();
        let st = change(&mut s);
        st.took_in(st.kslide_extra.clone());
        st.save_dropped();
        assert!(st.is_dirty(), "the first save was never answered");
        st.gave();
        st.mark_saved();
        assert!(!st.is_dirty(), "a save that reached the file is the last word");
    }

    #[test]
    fn a_save_of_what_the_file_held_stays_in_question_when_another_file_is_read() {
        let mut s = deck();
        let st = s.doc_mut().unwrap();
        st.gave();
        st.gave();
        st.save_dropped();
        st.took_in(st.kslide_extra.clone());
        assert!(!st.is_dirty(), "it is the same file");
        let st = change(&mut s);
        st.took_in(st.kslide_extra.clone());
        assert!(st.is_dirty(), "what the file held before may yet be written over what was read");
        st.gave();
        st.mark_saved();
        assert!(!st.is_dirty());
    }

    /// The entries beside the slides, a picture packed with them, are what the file holds as the slides are.
    #[test]
    fn a_save_without_a_picture_the_file_has_now_stays_in_question() {
        let packed: Entries = Arc::new(vec![("media/a.png".to_owned(), b"a picture".to_vec())]);
        let mut s = deck();
        let st = s.doc_mut().unwrap();
        st.gave();
        st.took_in(packed.clone());
        assert!(st.is_dirty(), "the bytes given lack the picture, and may yet be written over the file");
        st.save_dropped();
        assert!(!st.is_dirty(), "they did not reach the file: it holds what was read");
        st.gave();
        st.took_in(Arc::new((*packed).clone()));
        assert!(!st.is_dirty(), "the save gave the same slides and the same picture");
        st.mark_saved();

        st.gave();
        st.gave();
        st.save_dropped();
        st.took_in(Arc::default());
        assert!(st.is_dirty(), "a save given while the file had the picture was never answered");
        st.gave();
        st.took_in(packed.clone());
        st.mark_saved();
        assert!(st.is_dirty(), "the save given before it was read again is in the file, without the picture");
        st.gave();
        st.mark_saved();
        assert!(!st.is_dirty());
        assert_eq!(st.kslide_extra, packed);
    }

    #[test]
    fn a_picture_that_waits_for_other_bytes_is_another_one() {
        let picture = |hash: char| {
            let asset = kdm_model::asset::AssetRef::new(&hash.to_string().repeat(64), "image/png");
            let data = kdm_model::asset::awaiting(&asset);
            MediaItem { id: MediaId(9_000), name: "a.png".into(), content_type: "image/png".into(), data, link: None }
        };
        let mut s = deck();
        let st = s.doc_mut().unwrap();
        Arc::make_mut(&mut st.doc).media.push(picture('a'));
        st.gave();
        Arc::make_mut(&mut st.doc).media[0] = picture('b');
        st.took_in(st.kslide_extra.clone());
        assert!(st.is_dirty(), "the save names another picture than the file does");
    }
}
