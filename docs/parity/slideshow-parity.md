# Slide show and presenter view: parity with PowerPoint

> **Compared with:** Microsoft PowerPoint

Presenting is the job PowerPoint is hired for. This doc covers the slide show, presenter view,
rehearsal and recording in the kit's editor. Its slide show (`web/src/SlideShow.tsx`) shows one
slide at a time, full screen, each rendered by the engine at the screen's resolution, and plays
each slide's animations click by click (feature `slide.show.animations`); it plays no transitions
yet. Its keys, menu and controls are feature `slide.editor.slideshow`. Transition and animation playback are in
[animation-parity.md](animation-parity.md); display hardware in
[hardware-parity.md](hardware-parity.md).

## Running the show

| Feature | PowerPoint | Kition Slide | Notes |
|---|---|---|---|
| Play from Start / from Current Slide (F5, Shift+F5, Cmd+Enter) | yes | yes | Slide Show tab, or `show.fromStart` / `show.fromCurrent` |
| Next/previous by click, arrows, Space, Page Up/Down, Enter, Backspace, N/P, wheel | yes | yes | Click, Right/Down, Page Down, Space, Enter and N go on; Left/Up, Page Up, Backspace and P go back; the wheel turns pages as in the editor |
| Go to slide (number + Enter), first/last | yes | yes | A typed number shows at the bottom left until Return (3 s); Home, End |
| Black / white screen (B / W) | yes | yes | Again, a click or a step brings the slide back |
| End screen, Esc to leave | yes | yes | A black end screen after the last slide; one more step or a click ends the show; the editor is then on the slide shown last |
| Animations step by click; a click while they play ends them; Back takes a click away | yes | yes | A slide gone back to shows built |
| Step clock: a click after a long pause plays its step | yes | no | A click always plays the next step |
| Hidden slides skipped | yes | no | |
| Right-click menu (Next, Previous, First, Last, Go to Slide, Screen, End Show) | yes | yes | No Pointer Options, Magnifier, Speaker Notes or Help rows |
| Control bar at the bottom left, pointer hidden while still | yes | yes | Previous, Next, End Show and the slide's number; they hide after the pointer rested 2.5 s |
| Hyperlinks and action settings followed (slides, web, mail, End Show, Last Viewed) | yes | no | |
| Media playback with controls, play across slides, full-screen video | yes | no | Media plays in the editor's Media pane, not in the show |
| Animated GIFs play; pause from their corner button | yes | no | |
| See All Slides grid during the show | yes | no | |
| Zoom into part of a slide during the show | yes | no | |
| Pen and highlighter ink | yes | no | |
| Laser pointer | yes | **no** | |
| Subtitles and live captions | yes (cloud speech) | no | AI dimension |
| Custom shows | yes | defined with `show.customShow`; the show does not play them | |
| Set Up Show: loop until Esc, kiosk (browsed at a kiosk), show without animation/narration, pen colour, slides range | yes | stored with `show.setup`; the show does not apply them | |
| Use rehearsed timings | yes | yes: the show goes on by them (Use Timings) | |

## Presenter view

| Feature | PowerPoint | Kition Slide | Notes |
|---|---|---|---|
| Separate presenter window with current slide, next slide, notes | yes | a panel beside the slide in the same full-screen page, with the next slide and the notes (Slide Show › Presenter View) | |
| Elapsed timer | yes | no | |
| Pause / reset timer, clock | yes | no | |
| Slide counter, previous/next/end buttons | yes | the show's control bar: slide counter, Previous, Next, End Show | |
| Notes font size, scrolling | yes | no font size control | |
| Placed on the presenter's display automatically, show on the projector | yes | **no**: the presenter panel shares the show's screen | |
| Swap displays | yes | no | |
| Pen, laser, black screen, zoom from presenter view | yes | no | |
| See all slides from presenter view | yes | no | |
| Rehearse with Coach (Speaker Coach) | yes (cloud) | no | AI dimension |

## Rehearse and record

| Feature | PowerPoint | Kition Slide |
|---|---|---|
| Rehearse Timings, keep timings | yes | yes: Rehearse Timings records each slide's time (`transition.timing`) as the show goes on |
| Record Slide Show (narration, ink, laser, camera; Cameo) | yes | no (the Record buttons are disabled) |
| Clear timing / narration | yes | timings only (`transition.timing` with `advanceAfter: null`) |
| Export the recorded show to video | yes | MP4 with stored timings, main builds and embedded narration. Interactive triggers and recorded pointer gestures are omitted. |

## Reading View

View › Reading View shows the same slide view without going full screen; the Transitions and
Animations tabs' Preview opens it too.
