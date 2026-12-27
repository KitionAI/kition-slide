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
    /// The same, given before the file was read again: the presentation is what was read, until the
    /// host says that these bytes reached the file after all.
    given_before: RefCell<Option<Arc<SlideFile>>>,
    /// A save before the last one was never answered: the file may hold it until a save is marked.
    superseded: Cell<bool>,
    /// A step was taken back from under another's later one, or a save marked after the presentation
    /// went on: the history's copies no longer tell when it is again what the file holds.
    parted: bool,
    /// No file holds what [`DocState::saved_doc`] is (a recovered presentation).
    no_file: bool,
}

impl DocState {
    /// Whether the presentation has changes its file does not, or may not have.
    pub fn is_dirty(&self) -> bool {
        let other = |given: &Arc<SlideFile>| !Arc::ptr_eq(given, &self.saved_doc);
        !Arc::ptr_eq(&self.doc, &self.saved_doc) || self.saves.superseded.get() || self.saves.given.borrow().as_ref().is_some_and(other)
    }

    /// A save gave the host the bytes of the presentation as it is now.
    pub fn gave(&self) {
        let earlier = self.saves.given.replace(Some(self.doc.clone())).or_else(|| self.saves.given_before.take());
        if earlier.is_some_and(|earlier| !Arc::ptr_eq(&earlier, &self.saved_doc)) {
            self.saves.superseded.set(true);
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
    /// is still about the bytes that gave.
    pub(crate) fn took_in(&mut self) {
        let given = self.saves.given.take().or_else(|| self.saves.given_before.take());
        self.saves = Saves { given_before: RefCell::new(given), parted: self.saves.parted, ..Saves::default() };
        self.saved_doc = self.doc.clone();
    }

    /// The presentation is recovered: no file holds it.
    pub(crate) fn recovered(&mut self) {
        self.saved_doc = Arc::new((*self.doc).clone());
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

    /// Whether the presentation holds what `other` does: the id counter is no content.
    fn holds(&self, other: &Arc<SlideFile>) -> bool {
        Arc::ptr_eq(&self.doc, other) || {
            let mut doc = (*self.doc).clone();
            doc.next_id = other.next_id;
            doc == **other
        }
    }
}
