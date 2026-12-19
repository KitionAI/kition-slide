//! `SlideSession`: the engine bridge's KDM state: `Send`, record/undo/redo and
//! the exchange with a peer, media as references to the host's assets (a change carries no bytes;
//! the bytes come from the host's store), kept in the session until no reachable undo step needs
//! them.

mod common;

use std::sync::Arc;

use common::{canonical, person, slide_file};
use kdm_model::SlideSession;
use kition_slide_model::SlideFile;

fn send(from: &SlideSession, to: &mut SlideSession) {
    let since = to.version();
    // The host's asset store: the bytes `from` holds.
    to.add_blobs(from.blobs()).unwrap();
    to.import_changes(&from.export_changes(&since).unwrap()).unwrap();
}

fn edited(s: &SlideSession, f: impl FnOnce(&mut SlideFile)) -> SlideFile {
    let mut p = s.slide_file().clone();
    f(&mut p);
    p
}

fn picture_count(p: &SlideFile) -> usize {
    p.media.iter().filter(|m| !m.data.is_empty()).count()
}

#[test]
fn a_session_is_send() {
    fn send_able<T: Send>() {}
    send_able::<SlideSession>();
}

#[test]
fn record_undo_redo_and_a_peer_agree() {
    let mut a = SlideSession::create(&slide_file()).unwrap();
    let snapshot = a.snapshot().unwrap();
    let mut b = SlideSession::open_snapshot(&snapshot, a.blobs().clone()).unwrap();
    assert_eq!(canonical(a.slide_file()), canonical(b.slide_file()));

    let after = edited(&a, |p| Arc::make_mut(&mut p.slides[0]).name = "Renamed".into());
    assert_eq!(a.record(&person("a"), &after).unwrap(), 1, "one undo step");
    assert_eq!(a.record(&person("a"), &after).unwrap(), 0, "nothing changed, no step");
    send(&a, &mut b);
    assert_eq!(b.slide_file().slides[0].name, "Renamed");
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());

    assert!(a.undo().unwrap().0);
    assert_ne!(a.slide_file().slides[0].name, "Renamed");
    assert!(a.redo().unwrap().0);
    assert_eq!(a.slide_file().slides[0].name, "Renamed");
    assert!(!a.redo().unwrap().0, "nothing more to redo");
}

#[test]
fn a_new_picture_is_a_reference_and_its_change_carries_no_bytes() {
    let mut a = SlideSession::create(&slide_file()).unwrap();
    let mut b = SlideSession::open_snapshot(&a.snapshot().unwrap(), a.blobs().clone()).unwrap();
    let since = b.version();
    let after = edited(&a, |p| {
        p.add_media("image2.png", "image/png", vec![0x89, b'P', b'N', b'G', 9, 9, 9]);
    });
    a.record(&person("a"), &after).unwrap();
    let changes = a.export_changes(&since).unwrap();
    let hash = kition_kit::session::sha256_hex(&[0x89, b'P', b'N', b'G', 9, 9, 9]);
    assert!(!changes.windows(7).any(|window| window == [0x89, b'P', b'N', b'G', 9, 9, 9]), "the change carries no bytes");
    assert_eq!(a.assets().len(), 2, "the KDM state names both pictures");
    assert!(a.assets().contains(&hash));
    // Without the bytes the picture reads as empty and is wanted from the host.
    b.import_changes(&changes).unwrap();
    assert_eq!(b.missing_assets(), vec![hash.clone()]);
    assert_eq!(picture_count(b.slide_file()), 1);
    send(&a, &mut b);
    assert_eq!(picture_count(b.slide_file()), 2);
    assert!(b.missing_assets().is_empty());
}

#[test]
fn a_picture_whose_blob_arrives_after_its_changes_shows_once_it_does() {
    let mut a = SlideSession::create(&slide_file()).unwrap();
    let mut b = SlideSession::open_snapshot(&a.snapshot().unwrap(), a.blobs().clone()).unwrap();
    let since = b.version();
    let after = edited(&a, |p| {
        p.add_media("image2.png", "image/png", vec![0x89, b'P', b'N', b'G', 7, 7, 7]);
    });
    a.record(&person("a"), &after).unwrap();
    // The changes first: they import, and the picture shows empty meanwhile.
    b.import_changes(&a.export_changes(&since).unwrap()).unwrap();
    assert_eq!(a.state_hash().unwrap(), b.state_hash().unwrap());
    assert!(b.view_loaded());
    assert_eq!(picture_count(b.slide_file()), 1);
    // Then the bytes from the host's store: the view reloads with them.
    assert!(b.add_blobs(a.blobs()).unwrap());
    assert_eq!(picture_count(b.slide_file()), 2);
    assert_eq!(canonical(a.slide_file()), canonical(b.slide_file()));
}

#[test]
fn a_deleted_pictures_blob_lives_while_its_undo_step_does() {
    let mut a = SlideSession::create(&slide_file()).unwrap();
    assert_eq!(a.blobs().0.len(), 1);
    let after = edited(&a, |p| {
        Arc::make_mut(&mut p.slides[2]).shapes.clear();
        p.media.clear();
    });
    a.record(&person("a"), &after).unwrap();
    assert_eq!(a.blobs().0.len(), 1, "the undo step can bring it back");
    assert!(a.undo().unwrap().0);
    assert_eq!(picture_count(a.slide_file()), 1, "undo brought the picture back");
    assert!(a.redo().unwrap().0);
    a.retain_steps(0, 0);
    assert!(a.blobs().0.is_empty(), "no reachable step needs it any more");
    assert!(!a.can_undo());
}
