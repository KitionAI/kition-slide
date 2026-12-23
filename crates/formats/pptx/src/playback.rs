//! How a slide's audio and video play: the volume, loop, rewind, slides, hiding and full screen of a
//! clip's media node in the slide's timing tree (`p:video`, `p:audio`), and the automatic play
//! effect the main sequence starts with where the clip plays by itself. Trims, fades and bookmarks
//! are the picture's own (`p14:media`).

use kition_slide_model::{MediaClip, Shape, ShapeId, ShapeKind};

use crate::xml::{A, El, W};

/// A clip's playback as the timing tree holds it. The default is a clip the tree says nothing of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Playback {
    /// In 1/100,000: 100,000 is full volume.
    volume: u32,
    pub(crate) autoplay: bool,
    loop_play: bool,
    rewind: bool,
    across_slides: bool,
    hide: bool,
    full_screen: bool,
}

impl Default for Playback {
    fn default() -> Self {
        Playback { volume: FULL, autoplay: false, loop_play: false, rewind: false, across_slides: false, hide: false, full_screen: false }
    }
}

const FULL: u32 = 100_000;

/// What a time node leaves once it has played (`fill`): what it changed stays, or, rewound, all is
/// as before it played.
pub(crate) fn fill(rewind: bool) -> &'static str {
    if rewind { "remove" } else { "hold" }
}

/// Whether an effect's or a clip's time node rewinds when it has played (see [`fill`]).
pub(crate) fn rewinds(time: &El) -> bool {
    time.attr("fill") == Some("remove")
}

/// The slides a clip playing across slides plays over (`numSld`), as other programs write it.
const ALL_SLIDES: u32 = 999;

impl Playback {
    pub(crate) fn of(clip: &MediaClip) -> Self {
        Playback {
            volume: (clip.volume.clamp(0.0, 1.0) * f64::from(FULL)).round() as u32,
            autoplay: clip.autoplay,
            loop_play: clip.loop_play,
            rewind: clip.rewind,
            across_slides: clip.play_across_slides,
            hide: clip.hide_while_not_playing,
            // Only a video's node has the attribute.
            full_screen: clip.full_screen && clip.video,
        }
    }

    /// Sets the clip to play so; answers whether that changed it.
    fn set(self, clip: &mut MediaClip) -> bool {
        let before = clip.clone();
        clip.volume = f64::from(self.volume) / f64::from(FULL);
        clip.autoplay = self.autoplay;
        clip.loop_play = self.loop_play;
        clip.rewind = self.rewind;
        clip.play_across_slides = self.across_slides;
        clip.hide_while_not_playing = self.hide;
        clip.full_screen = self.full_screen;
        *clip != before
    }

    /// The media node of the clip written as shape `spid`, its time node numbered `id`.
    pub(crate) fn write(self, w: &mut W, id: u32, spid: u32, video: bool) {
        let tag = if video { "p:video" } else { "p:audio" };
        w.open(tag, A::new().t("fullScrn", self.full_screen));
        w.open(
            "p:cMediaNode",
            A::new().a("vol", self.volume).o("numSld", self.across_slides.then_some(ALL_SLIDES)).o("showWhenStopped", self.hide.then_some(0)),
        );
        w.open("p:cTn", A::new().a("id", id).o("repeatCount", self.loop_play.then_some("indefinite")).a("fill", fill(self.rewind)).a("display", 0));
        w.open0("p:stCondLst");
        w.empty("p:cond", A::new().a("delay", "indefinite"));
        w.close("p:stCondLst");
        w.close("p:cTn");
        w.open0("p:tgtEl");
        w.empty("p:spTgt", A::new().a("spid", spid));
        w.close("p:tgtEl");
        w.close("p:cMediaNode");
        w.close(tag);
    }
}

/// A clip's media node: the shape it plays and how.
fn node(media: &El) -> Option<(u32, Playback)> {
    let node = media.child("cMediaNode")?;
    let volume = if node.bool("mute") == Some(true) { 0 } else { node.u32("vol").unwrap_or(FULL / 2).min(FULL) };
    let playback = Playback {
        volume,
        autoplay: false,
        loop_play: node.child("cTn").and_then(|time| time.attr("repeatCount")) == Some("indefinite"),
        rewind: node.child("cTn").is_some_and(rewinds),
        across_slides: node.u32("numSld").is_some_and(|slides| slides > 1),
        hide: node.bool("showWhenStopped") == Some(false),
        full_screen: media.is("video") && media.bool("fullScrn") == Some(true),
    };
    Some((node.path(&["tgtEl", "spTgt"])?.u32("spid")?, playback))
}

/// The shape an effect's time node plays by itself as a clip's own autoplay: a play effect that
/// waits for no click or time, and holds no build group (`grpId`) as an effect of the animation
/// list is written with.
pub(crate) fn autoplayed(effect: &El) -> Option<u32> {
    let waits = effect.path(&["stCondLst", "cond"]).and_then(|cond| cond.attr("delay")).is_some_and(|delay| delay.trim() != "0");
    let plays = effect.attr("presetClass") == Some("mediacall")
        && effect.u32("presetID") == Some(1)
        && !effect.has_attr("grpId")
        && matches!(effect.attr("nodeType"), Some("afterEffect" | "withEffect"))
        && !waits
        && effect.find("cmd").and_then(|cmd| cmd.attr("cmd")).is_some_and(|cmd| cmd.starts_with("play"));
    plays.then(|| effect.find("spTgt")?.u32("spid")).flatten()
}

/// How the timing tree plays each clip it names, by the clip's shape: `shape` gives the clip a
/// file id names (`None` for any other shape), `leading` the shapes the main sequence starts with
/// playing.
fn read(timing: &El, leading: &[u32], clip: &dyn Fn(u32) -> Option<ShapeId>) -> Vec<(ShapeId, Playback)> {
    let mut nodes = Vec::new();
    timing.find_all("video", &mut nodes);
    timing.find_all("audio", &mut nodes);
    let mut out: Vec<(ShapeId, Playback)> = Vec::new();
    for (spid, playback) in nodes.into_iter().filter_map(node) {
        if let Some(shape) = clip(spid) {
            out.push((shape, playback));
        }
    }
    for shape in leading.iter().filter_map(|spid| clip(*spid)) {
        match out.iter_mut().find(|(known, _)| *known == shape) {
            Some((_, playback)) => playback.autoplay = true,
            None => out.push((shape, Playback { autoplay: true, ..Playback::default() })),
        }
    }
    out
}

/// Every clip on the slide, groups included.
pub(crate) fn clips(shapes: &[Shape]) -> Vec<(ShapeId, &MediaClip)> {
    let mut out = Vec::new();
    kition_slide_model::walk(shapes, &mut |shape, _| {
        if let ShapeKind::Media(clip) = &shape.kind {
            out.push((shape.id, clip));
        }
    });
    out
}

fn clips_mut(shapes: &mut [Shape], each: &mut dyn FnMut(ShapeId, &mut MediaClip)) {
    for shape in shapes {
        let id = shape.id;
        if let ShapeKind::Media(clip) = &mut shape.kind {
            each(id, clip);
        }
        if let Some(children) = shape.children_mut() {
            clips_mut(children, each);
        }
    }
}

/// Sets every clip of `shapes` to play as the timing tree says; `lookup` gives the shape a file
/// id names.
pub(crate) fn apply(timing: &El, shapes: &mut [Shape], lookup: &dyn Fn(u32) -> Option<ShapeId>) {
    let held: Vec<ShapeId> = clips(shapes).into_iter().map(|(id, _)| id).collect();
    let clip = |spid: u32| lookup(spid).filter(|id| held.contains(id));
    let found = read(timing, &crate::read::timing::leading_plays(timing, &|spid| clip(spid).is_some()), &clip);
    clips_mut(shapes, &mut |id, clip| {
        found.iter().find(|(shape, _)| *shape == id).map(|(_, playback)| *playback).unwrap_or_default().set(clip);
    });
}

/// Whether the timing tree plays every clip of `shapes` as the clip says.
pub(crate) fn agrees(timing: &El, shapes: &[Shape], lookup: &dyn Fn(u32) -> Option<ShapeId>) -> bool {
    let held = clips(shapes);
    let clip = |spid: u32| lookup(spid).filter(|id| held.iter().any(|(held, _)| held == id));
    let found = read(timing, &crate::read::timing::leading_plays(timing, &|spid| clip(spid).is_some()), &clip);
    held.iter().all(|(id, clip)| {
        let written = found.iter().find(|(shape, _)| shape == id).map(|(_, playback)| *playback).unwrap_or_default();
        written == Playback::of(clip)
    })
}

/// Whether a clip of `shapes` plays in a way only the timing tree says.
pub(crate) fn any(shapes: &[Shape]) -> bool {
    clips(shapes).into_iter().any(|(_, clip)| Playback::of(clip) != Playback::default())
}

/// Sets each clip to the playback its file holds (a volume in 1/100,000, full screen for a video
/// only); answers whether that changed one.
pub(crate) fn settle(shapes: &mut [Shape]) -> bool {
    let mut changed = false;
    clips_mut(shapes, &mut |_, clip| changed |= Playback::of(clip).set(clip));
    changed
}
