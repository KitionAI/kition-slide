//! Whether a presentation has changes its file does not (engine contract E4). The rules are those of
//! kition-kit's `SavedState`, which compares KDM states: a presentation here has one only once it is
//! edited, so the presentations are compared ([`DocState::still_saved`]).

use std::cell::{Cell, RefCell};
use std::sync::Arc;

use kition_slide_model::SlideFile;

use crate::DocState;

/// What is known of the saves of a presentation beside [`DocState::saved_doc`], what its file holds.
#[derive(Clone, Debug, Default)]
pub(crate) struct Saves {
    /// What a save gave the bytes of, until the host says whether they reached the file. It says
    /// neither when the presentation changed while they were written: the file may then hold either.
    given: RefCell<Option<Arc<SlideFile>>>,
    /// The same, given before the file was read again: the presentation is what was read, and the host
    /// may yet say that these bytes reached the file after all.
    given_before: RefCell<Option<Arc<SlideFile>>>,
    /// A save before the last one was never answered: the file may hold it until a save is marked.
    superseded: Cell<bool>,
    /// The same of a save of what the file holds already: it says nothing while the file is that, and may
    /// yet be written over another one read in its place.
    repeated: Cell<bool>,
    /// A step was taken back from under another's later one, or a save marked after the presentation
    /// went on: the history's copies no longer tell when it is again what the file holds.
    parted: bool,
    /// No file holds what [`DocState::saved_doc`] is (a recovered presentation).
    no_file: bool,
}

impl DocState {
    /// Whether the presentation has changes its file does not, or may not have.
    pub fn is_dirty(&self) -> bool {
        self.saves.no_file || !Arc::ptr_eq(&self.doc, &self.saved_doc) || !self.known()
    }

    /// Whether a file holds [`DocState::saved_doc`]: none holds a recovered presentation until it is saved.
    pub fn has_file(&self) -> bool {
        !self.saves.no_file
    }

    /// Whether the file holds [`DocState::saved_doc`] whatever becomes of the saves the host said nothing of:
    /// they gave that very presentation, or there are none.
    fn known(&self) -> bool {
        let same = |given: &RefCell<Option<Arc<SlideFile>>>| given.borrow().as_ref().is_none_or(|given| Arc::ptr_eq(given, &self.saved_doc));
        !self.saves.superseded.get() && same(&self.saves.given) && same(&self.saves.given_before)
    }

    /// A save gave the host the bytes of the presentation as it is now.
    pub fn gave(&self) {
        if let Some(earlier) = self.saves.given.replace(Some(self.doc.clone())).or_else(|| self.saves.given_before.take()) {
            let kind = if Arc::ptr_eq(&earlier, &self.saved_doc) { &self.saves.repeated } else { &self.saves.superseded };
            kind.set(true);
        }
    }

    /// The bytes given last are in the file. The presentation may have changed since.
    pub fn mark_saved(&mut self) {
        let given = self.saves.given.take().or_else(|| self.saves.given_before.take());
        let changed_since = given.filter(|given| !self.holds(given));
        self.saves = Saves { parted: self.saves.parted || changed_since.is_some(), ..Saves::default() };
        self.saved_doc = changed_since.unwrap_or_else(|| self.doc.clone());
        self.opened.saved();
    }

    /// The bytes given last did not reach the file, which holds what it held before them.
    pub fn save_dropped(&mut self) {
        if self.saves.given.take().is_none() {
            self.saves.given_before.take();
        }
    }

    /// The file was read again, and the presentation is what it holds. The answer to a save under way
    /// is still about the bytes that gave: until it comes, they may yet be written over what was read,
    /// and so may those of a save another one followed.
    pub(crate) fn took_in(&mut self) {
        let given = self.saves.given.take().or_else(|| self.saves.given_before.take());
        let given = given.map(|given| if self.holds(&given) { self.doc.clone() } else { given });
        let repeated = self.saves.repeated.get();
        let another = repeated && !self.holds(&self.saved_doc);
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
            if Arc::ptr_eq(given, &was) {
                *given = self.saved_doc.clone();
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
        st.took_in();
        assert!(st.is_dirty(), "the bytes given may yet be written over what was read");
        st.save_dropped();
        assert!(!st.is_dirty(), "they did not reach the file: it holds what was read");
        let st = change(&mut s);
        st.gave();
        st.took_in();
        assert!(!st.is_dirty(), "the save gave what the file holds");
    }

    #[test]
    fn a_save_that_another_followed_stays_in_question_when_the_file_is_read_again() {
        let mut s = deck();
        change(&mut s).gave();
        change(&mut s).gave();
        let st = change(&mut s);
        st.took_in();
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
        st.took_in();
        assert!(!st.is_dirty(), "it is the same file");
        let st = change(&mut s);
        st.took_in();
        assert!(st.is_dirty(), "what the file held before may yet be written over what was read");
        st.gave();
        st.mark_saved();
        assert!(!st.is_dirty());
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
        st.took_in();
        assert!(st.is_dirty(), "the save names another picture than the file does");
    }
}
