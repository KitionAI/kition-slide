# Transitions and animations: parity with PowerPoint

> **Compared with:** Microsoft PowerPoint

Transitions and animations are what make a slide a slide, and the part of PowerPoint people
notice first when it's missing. Estimated readiness: Transitions ~95%, Animations ~80%. Each
feature's status is in [target-app-parity.md](target-app-parity.md); gaps are in [gaps.md](../gaps.md).

The scores below are the data model's breadth (every kind the model carries and round-trips
through PPTX). The slide show and the MP4 export play both: animations
(`crates/render/render/src/playback.rs` steps a slide's list and gives each shape's state at a
moment; see "Playback" below) and transitions (`crates/render/render/src/transition/`).

## Transitions: 48 of 48

`crates/engine/model/src/anim.rs` `TRANSITIONS` lists every transition in PowerPoint's gallery, in its
three groups, with its Effect Options. All 48 round-trip through PPTX
(`every_transition_kind_round_trips`), including the PowerPoint 2010+ `p14`/`p15` ones.

| Group | PowerPoint | Kition Slide | Fidelity |
|---|---|---|---|
| Subtle (Morph, Fade, Push, Wipe, Split, Reveal, Cut, Random Bars, Shape, Uncover, Cover, Flash) | 12 | 12 | Round-trips through PPTX; played by the show and the movie |
| Exciting (Fall Over, Drape, Curtains, Wind, Prestige, Fracture, Crush, Peel Off, Page Curl, Airplane, Origami, Dissolve, Checkerboard, Blinds, Clock, Ripple, Honeycomb, Glitter, Vortex, Shred, Switch, Flip, Gallery, Cube, Doors, Box, Comb, Zoom, Random) | 29 | 29 | Round-trips through PPTX; played by the show and the movie, with patterns of the kit's own where pieces scatter |
| Dynamic Content (Pan, Ferris Wheel, Conveyor, Rotate, Window, Orbit, Fly Through) | 7 | 7 | Round-trips through PPTX; played by the show and the movie |

| Transition feature | PowerPoint | Kition Slide |
|---|---|---|
| Effect Options per transition | yes | yes |
| Duration, advance on click / after time, Apply To All | yes | yes |
| Transition sounds | yes | yes: 16 sounds of the kit's own or a file, played by the show and in the movie; "stop previous sound" and "loop until next sound" cannot be set, and a file keeps those it has |
| Preview in the editor | yes | yes: on the canvas, as a transition or an option is chosen and by the Preview button |
| Morph: objects move, resize, recolour | yes | yes |
| Morph: Words and Characters | yes | yes |
| Morph: geometry (circle to star) | yes | yes |
| Morph: `!!` name forcing, pictures, 3-D models, ink | yes | names partly; no 3-D or ink |
| Frame-by-frame comparison with PowerPoint | | **not done** |

## Animations: 78 of ~190 effects

| Class | PowerPoint (gallery + More Effects) | Kition Slide | Missing (examples) |
|---|---:|---:|---|
| Entrance | ~50 | 26 | Basic Zoom, Center Revolve, Compress, Stretch, Boomerang, Credits, Curve Up, Drop, Flip, Float, Pinwheel, Spiral In, Whip, Ascend, Descend, Unfold |
| Emphasis | ~25 | 17 | Brush Color, Bold Reveal, Contrasting Color, Flicker, Grow With Color, Shimmer, Blink |
| Exit | ~50 | 26 | Mirrors of the missing entrance effects |
| Motion paths | 64 presets + custom | 6 (Lines, Arcs, Turns, Loops, Shapes-style presets, Custom Path) | Most of Basic (shapes), Lines & Curves and Special presets |
| Media (Play, Pause, Stop) | 3 (+ Seek) | 3 | Seek, bookmarks as triggers |

By how often people use them, the effects present cover nearly all real slides (Appear, Fade, Fly
In, Wipe, Zoom, Float In, Grow/Shrink, Pulse, Spin, motion lines): weighted, ~85% of use; by count,
~34%.

| Animation feature | PowerPoint | Kition Slide |
|---|---|---|
| Start On Click / With Previous / After Previous, duration, delay | yes | yes |
| Effect Options (direction, sequence by paragraph) | yes | yes |
| Effect dialog: sound, after-animation dim/hide, animate text by word/letter, smooth start/end, bounce end, repeat, rewind | yes | yes, in the pane below the list |
| By-paragraph text builds, sub-bullets follow parents | yes | yes |
| Triggers (on click of a shape) | yes | yes |
| Triggers on a media bookmark | yes | no |
| Animation Painter | yes | yes |
| Animation Pane: list, reorder, remove | yes | yes |
| Animation Pane: advanced timeline (bars you drag) | yes | yes: the bar sets the delay, its end the duration |
| Preview in the editor (current effect, from selected) | yes | yes: on the canvas, as an effect or an option is chosen (AutoPreview), by the Preview button, and Play From in the pane |
| Played in the slide show | yes | yes: click steps, With/After Previous, delays, repeats, rewind, smooth start and end, bounce end, triggers, builds by paragraph, word and letter |
| Motion path editing (edit points, reverse, lock) | yes | partly (no edit points) |
| Multiple animations on one object | yes | yes |
| Round trip of the timing tree | yes | flattened to the pane list on read, rebuilt on write (`every_animation_effect_survives`); an animation left as it is keeps what its file says of it (`motion_details.rs`) |

## Playback

How the slide show and the movie draw each effect (`crates/render/render/src/playback.rs`). The
renderer moves, scales, turns, fades, uncovers and recolours a shape, a paragraph, a word or a letter.
`crates/render/render/tests/effects.rs` checks that every effect with each of its options differs half
way from before and after, and from its other options.

| Effects | Drawn as |
|---|---|
| Appear, Fade, Fly In, Float In, Rise Up, Wipe, Peek In, Split, Zoom, Grow & Turn, Spinner, Expand, and their exits | the effect |
| Blinds, Box, Checkerboard, Circle, Diamond, Plus, Shape, Strips, Wedge, Wheel, and their exits | the figure uncovered or covered |
| Dissolve, Random Bars | squares and bars in the kit's own pattern |
| Swivel, Bounce | close to the effect |
| Pulse, Teeter, Spin, Grow/Shrink, Transparency, Object/Fill/Line/Font/Complementary Color, Color Pulse, Darken, Lighten, Desaturate, Underline, Bold Flash, Wave | the effect; a colour change of a shape without a fill is its text's |
| Motion paths | the path, walked by its length |
| A paragraph, a word or a letter of a text build | the effect on it, one after another |
| Dim, hide and hide on the next click after an animation | the object takes the colour or goes |
| Sounds and media Play/Pause/Stop | played by the show and, at the same times, in the movie; a playing video lies over the slide |
