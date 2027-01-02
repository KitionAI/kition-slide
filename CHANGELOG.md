# Changelog

## Unreleased

- Chinese text starts a line at an opening quotation mark and after a closing one, and never with a dash (——), a wave
  (～) or a middle dot.
- A shape turned by one of the two heroic extreme cameras is drawn with that camera's wide field of view.

## 0.2.2027010117

- A new presentation has the size that was asked for: `slide_create` with `size` `{width, height}` in points, each 72 to 4032. The size was ignored, and every new file was 960 × 540. Slides over 4000 points a side are no longer cut to 4000 when a file opens; a file holds up to 4032.
- `drawing.erase` takes the circle about a point (`x`, `y`, `radius`) as its description says; `x` was missing from its parameters. Erasing the last stroke of an ink layer deletes the layer, which stayed as an empty object.
- The description of `slide.fromOutline` says where its slides go: after the current slide.
- Text goes on shapes, text boxes and table cells. A command that would put text on a connector says to use a text box beside it, and a line that has text stays a line when its end is dragged to a shape.
- An outline's titles and bullets keep a sign or a mark written against the text, as in `-$5M` or `**Total**`. A `-` or `*` is a list marker when a space or a tab follows it; only a minus sign on a digit was kept.
- Pasted slides join the section of the slide before them, as duplicated ones do. They were in no section.

## 0.2.2027010100

- Duplicated slides stay in deck order within their section. Removing a later section with its slides could also delete copies made before it.
- `animation.get` without `id` reads the slide the run is on: the one its `target` names, or an earlier step went to. In a presentation of several slides an agent's run on none is refused, and the message says how to name one.
- `drawing.describe` without `ids` answers the slide its objects are on, as `slide`. A run that named no slide read those of the first one and could take them for another's.
- A host's step through the tools (`origin: "system"`) takes the parameters `slide_commands` lists, and its answer names shapes by the same ids, when the presentation is open in the editor too. There it was read as the editor's own call: shapes came back as numbers, and a parameter kept for the editor was taken.
- An application's `edit.undo` and `edit.redo` under its own name (`origin: "system"`) are refused unless `scope` says whose step they take: its own changes are in no undo history. They took the person's last step.
- The slide show and the video export play every transition with its options, Morph and Random among them. They changed slides without one. Back plays the transition of the slide left the other way round.
- Animations are drawn as what they are: Blinds, Box, Checkerboard, Circle, Diamond, Plus, Strips, Wedge and Wheel uncover that figure, Underline, Bold Flash and the colour effects change the text or the colour, and a text built by word or by letter comes in word by word or letter by letter. Many of them faded or wiped instead.
- A show goes on by itself after a slide's time, stays on a click where the slide says so, passes hidden slides, starts again where it loops, and plays the custom show or the range set up.
- Choosing a transition, an effect or an option plays it on the canvas; Preview plays the slide's again. The Effect Options, Sound and Trigger menus name what they offer and check what is set.
- Change Case keeps the whole converted selection, including both letters when ß becomes SS. Replacing that selection no longer leaves its last letter behind.
- The animation pane lists the slide's animations by click. Drag a row to move it, drag its bar to set when it plays and how long, and set its repeat, its sound and what comes after it below the list. On the Animations tab the slide shows the click each object plays on, and a star marks each slide that moves.
- Importing a text outline keeps minus signs attached to the numbers in slide titles and bullet points. A list marker followed by a space is still removed.
- Transitions and animations take a sound (`transition.sound`, `animation.sound`): one of 16 by name, or a file. The show and the video export play it.
- Audio and video on a slide play in the show by themselves, by a click, or by their Play, Pause and Stop animations, with their trim, fades and loop, and in the video export at the same times.
- `animation.options` sets how much an emphasis does (`amount`), its colour, and `after`: `dim` to `afterColor`, `hide` or `hideOnNextClick`. They are saved in a `.pptx` and read from one.
- Paste and Paste Text Only leave selected words intact when the clipboard is empty or holds a shape without text.
- Another effect for the animation chosen in the animation pane replaces that one. It replaced all of its object's animations. `animation.set` takes `index` for it, and, like `animation.remove`, `animation.timing`, `animation.options` and `animation.sound`, `indices` for several: a change of several is one step to undo.
- The animation chosen in the pane stays the chosen one where a drag or an undo takes it. Delete after an undone drag took another object's animation, and Delete on a list just emptied deleted the object.
- Cut, copied, pasted and duplicated objects keep their animations.
- `animation.set` uses the `start` it is given. A spin turned counterclockwise can be turned back to clockwise.
- Changing one animation of a `.pptx` leaves what the file says of the slide's others. An animation that plays 2.5 times keeps that when its time is changed, and a transition its spokes and whether its sound loops. They were rounded to what the menus offer.
- The colour chosen for Color Pulse is kept, and so is the one a file gives Complementary Color, Darken or Lighten.
- In a `.pptx` saved here, a paragraph added to a text animated by paragraph is animated too, a diagonal Wipe transition is diagonal, media controls turned off for the show stay off, and an animation after one that plays back waits until it is back.
- `animation.sound` and `transition.sound` refuse a file that holds no sound.
- A slide with an advance time plays its clicks' animations by itself, spread evenly over that time, and stays until they are over where they take longer: in the show and in the video export alike. The show held them until the time had passed, and the export left them and their sounds out where the time was shorter than the transition.
- Rehearse Timings stores how long each slide was there once it was in. It counted the transition too, so that the show stayed on the slide longer than the rehearsal had.
- In the video export the first slide comes in from black, audio and video start once their slide is in, Pause, Stop and a second Play do what they say, and a full screen video covers the slide only while it plays.
- A show without animation shows every object, also one that an animation takes away.
- During a transition each slide hides and plays its own clips, also where an object on the other slide has the same number.
- On the end screen of a show nothing goes on playing. A clip stopped or left before it was read stays silent, a full screen video that cannot be played leaves the slide in view, and two sounds at one time are both heard.
- A click ends an animation that repeats until the next click also in its first round. One slide that is slow to draw no longer makes the following ones blurred.
- Shift+F5 starts on the slide being edited, the first one too. All Slides in the Custom Show menu also takes back the range of Set Up Show.
- A preview's sound plays to its end after the slide is back.
- Float Out goes up or down as its option says, in the show, in the video export and in a saved `.pptx`. A Float In from above in a `.pptx` is read as one.
- A second change of an object's colour begins from the colour the first one left. It jumped back to the object's own.
- A thick outline is uncovered with its object by Wipe and the other effects that do so. Half of it showed as the effect began, and its far side only at the end. Vortex and Shred end on the new slide, and Origami begins with the old one, without a jump.
- Preview in the slide sorter and on a notes page shows the slide and plays it. It did nothing.
- A long text with a gradient that plays letter by letter needs as much memory as its letters do. One of 10,000 letters took three gigabytes.

## 0.2.2026123020

- A PowerPoint presentation that opens only with a password opens here with it, and stays under that password over edits, saves and a file another program saved. The editor asks for the password and tells a wrong one from a damaged file.
- Radicals of Chinese characters (such as U+2F08), which text copied out of a PDF often holds for the characters that look the same, are drawn with those characters, in PDFs too.
- Emoji are drawn, in colour, on slides, in pictures and in PDFs, whatever fonts the computer has; they were empty boxes where it has none.
- Signs such as ✔, ➤, ✉ and ⚙, bullets such as ➢, and Thai and Devanagari text are drawn on every machine too, in the text's colour. A sign leaves the line it is in as high as it was. One followed by the character that asks for an emoji (U+FE0F) is drawn in colour.
- An equation has all its signs, letters such as 𝔸 among them, and brackets, roots, sums and integrals as tall as they should be, also where no font for mathematics is installed. Signs its font lacks were empty boxes, and brackets had one size.
- `check` names the characters of a slide no font here has (`slide.missing-glyph`): each is drawn as an empty box.
- Chinese text of a presentation another program made breaks between any two characters, so its lines end where that program ends them and stay in their boxes. It was broken between words and clauses, which took more lines. A presentation made in Kition Slide keeps words and clauses together, as before.
- A table whose style is defined in its own file is drawn in that style. It had the colours and lines of the default style.
- The slice that stands for the second plot in a pie of pie or a bar of pie has its own colour, shadow and label ("Other" and the sum). It took the colour of another point and had no label.
- A table's shadow, glow and reflection are drawn, and stay when a `.pptx` is saved. They were left out.
- A shape with a 3-D rotation is drawn turned, in perspective when it has one, with the sides of its depth. It was drawn from the front. Lights, bevels and the rotation of a whole group are not drawn yet.

## 0.2.2026123007

- A presentation can be read as soon as its editor is there. Its text is drawn with the fonts of the system, in the place it will have, until the kit's own fonts are downloaded. It stayed blank for up to three seconds.
- `drawing.insert` names what an object of its `kind` does not take: `chart` without `kind: "chart"`, and the text, the look or the place of a shape on a chart, a table or a picture. Nothing is inserted then.

## 0.2.2026122913

- Changes since 0.2.2026122801.

## 0.2.2026122821

- A saved `.pptx` says how many words it has with each Chinese character and its punctuation as one; a Chinese sentence was one word.
- A zoom of a `.pptx` pasted into another presentation goes to the slide pasted with it, or is its picture and the answer says that its slide is missing. One without a link of its own went to whatever slide had the same number there.
- A `.pptx` with a slide too large to be opened again (more than 96 MB) is not written, and the message says which part it is.
- A waterfall, funnel, histogram, Pareto, treemap, sunburst, box, stock or surface chart made here is one when its `.pptx` is opened again, with a waterfall's totals, and a chart keeps the colour palette picked for it. They came back as column, bar, line, area or doughnut charts, which other programs show and the export now says.
- A stroke drawn with the pencil is a pencil's when a `.pptx` is opened again. It was a pen's.
- Pictures, sounds and films keep their names in a `.pptx`, also with a space or letters of any script in them, and when two pictures have one name. They came back as `image1.png`.
- A picture opened from a `.pptx` has the saturation it was given. Other programs show the picture as its file has it, which the export says.
- A sound in a `.pptx` is there to see when the file is opened again: it was drawn as nothing, without its loudspeaker. A sound and a film keep their length, and a film its picture's size.
- Design › Colors shows each set's colours, marks the one the presentation uses, and has Customize Colors…: change any of the theme's twelve colours, name the set and save it. It is in the presentation, and stays in the menu for other ones.
- The colour menus show Text 1, Background 1, Text 2 and Background 2 as a dark theme draws them; they showed the dark colours for text and the light ones for the background.
- `theme.colors` takes a name of your own with `colors`, and answers `colorMap` when the theme is a dark one; `theme.list` lists each colour scheme with its colours.
- New Slide on Home and Insert has an arrow that opens the layouts of the presentation's master, each pictured as the slide it adds. The one picked is the new slide's.
- The gridlines and the guides show on a slide of any colour, in the dark theme too and in Slide Master view. They were drawn in the theme's grey, which on a white slide could hardly be seen in the dark theme.
- Saving a `.pptx` checks the size of all its parts before writing and says when the presentation is too large to open.
- Shapes, new slides and notes start a paragraph at CRLF, CR or LF. Opening or saving a `.pptx` with more than 100,000 paragraphs in one text gives the reason it cannot continue.
- Copies of diagrams, extended charts and embedded objects can be edited independently in a saved `.pptx`.
- The length and picture size of a clip are read from it when another program made the `.pptx`.
- Saving a `.pptx` tells you when the host cannot keep comment threads from deleted slides.
- A saved `.pptx` keeps custom table styles and drawings on charts.
- A diagram keeps its new click and hover links after a save. A slide zoom pasted into another presentation follows the slide pasted with it.

## 0.2.2026122801

- Comments have the one form every Kition kit has. `comment.add` answers `{id}`, the thread's, and `comment.reply` the new comment's; `comment.edit {id, body}` takes a comment's id and `comment.delete {id}` a comment's or a thread's; `comment.list` answers `{threads}`. An anchor's `page` is the slide's id (`slide:<n>`), and an agent says where a new thread goes.
- An agent writes comments as itself, changes the text of its own alone, and answers the others with `comment.reply`.
- A comment thread stays when its shape or its slide is deleted: `comment.list` gives it with `orphaned: true` and what it was on, and it can be answered, resolved, moved to a new place or deleted.
- A slide that is cut and pasted brings its comment threads along, with what was said on them since the cut. The threads of a copied slide, and of one from another presentation, are their own.
- A comment on words, or a thread moved to words, is refused to an agent when the text changed since it was read. So is an edit or a deletion of a comment whose mentions changed since.
- With a host that coordinates leases, a command on a comment holds its thread, whoever wrote it. A comment, a reply or an edit that cannot be written says why, and its words stay in the field.
- A `.pptx` is saved with every comment of the slides. More than 10,000 comments on a slide or 1000 replies to one are refused with `too-large:` and the slide's number.
- While others edit too, Escape in a drag takes the drag back alone, also when the others have a part of it already: what somebody moved since stays where they put it, and so does what was typed before the drag.
- Escape takes the whole of a drag back, or leaves the drag where it is as one step for Undo when others' changes stand in its way.
- A command that runs during a drag, from a key, a panel or the host, is a step of its own: Escape leaves it, and Undo takes it alone. One that changes the object being dragged, or a comment on the copy being dragged, goes with the drag.
- An Undo or Redo that cannot be done says so and changes nothing, and can be tried again.
- A presentation shows as saved when it is again what its file holds, whichever of the person's and the agent's steps is undone first. A save counts once it has reached the file.
- A save the host has not answered yet stays in question when the file is read again. A recovered presentation shows as not saved until it is saved, and Revert is offered for one that a file holds.
- A `.kslide` changed by another program is taken as it is, its comment threads and pictures too, and the next save writes everything the file holds beside its slides.
- Text is drawn in the font the presentation embeds, before one of the same name the computer has.
- A font of the computer is known by every name it has, the Simplified Chinese one too when the font gives the Traditional one first.
- A `.kslide` can be exported as a PowerPoint file (`.pptx`) by an agent (`slide_export`) and in the export dialog, which is the one way to export in the editor. The answer's `note`, and a notice in the editor, say what a `.pptx` does not hold of the slides, such as the comments of a deleted slide or how hard a pen was pressed.
- An agent exports a presentation as a movie of more than 48 MB: it arrives whole. The export never ended.
- A chart has a fill, an outline and a shadow as a shape does: `drawing.format`, `shape.fill`, `shape.line`, `shape.effects` and the format painter give them to its chart area, where they are drawn, and a `.pptx` keeps them.
- A `.pptx` is saved with everything nobody changed as the file had it. Opened and saved, it is the same file byte for byte; with one slide changed, the other slides, layouts, masters, themes and pictures are the bytes they were, and in that slide what nobody changed is as it was, with what this kit does not read. Every slide was written anew, without what the kit does not know.
- `slide_inspect` answers in one call what an agent needs to fill in a presentation: each object's `frame`, `placeholder`, words and how they look (listed once in `formats`, in the members `drawing.text` takes), a table's `cells`, a chart's categories and series, each slide's `notes`, the theme's colours, and the `placeholders` each layout holds. Slides one answer of 42,000 bytes has no room for give `shapeCount`; it was 24,000 characters.
- `drawing.text {ids, cells}` writes all the words of a table in one step, a list for each row; each cell keeps its look. It took a step for every cell.
- A new row or column of a table looks as the one beside it: its fill and borders, and the alignment, size, font and colour of its words, which were lost. `table.insertRowAbove` and `table.insertRowBelow` take `cells`, a list of texts for each new row, and write them in one step.
- `drawing.text` with new words alone keeps a paragraph's list level. It went back to the first one.
- `slide.low-contrast` judges text on a picture, a gradient or the layout's art by what is drawn behind its lines, and no longer reports readable text of a template. `slide.empty-space` counts the art of the layout and the master, and is not reported on covers, section headers and slides a picture fills.
- An embedded object of a presentation saved by an older program keeps its picture. It was lost on the first save.
- `format.color` lists `mods` in the form it takes, `[{kind, amount}]`.
- An agent can reset a slide or set its footers after someone else edited a text box on the slide. It was refused, though neither touches a text box. A placeholder that a reset or another layout takes away is kept when someone else has changed it: the write is refused.
- An agent is told to use `slide_create` with `from` for a copy; `file.saveCopy` was offered to it and always refused.
- A `.pptx` that holds a slide, layout, master, theme or picture that cannot be read (a cut, damaged or malformed part, a listed slide that names no part) is refused with `damaged:` and the part's name. It opened without the part or with objects misplaced, and the next save wrote it so over the file.
- Two different pictures named `Logo.png` and `logo.png` stay two in a saved `.pptx`; opened again, both showed the second. A picture whose image the file does not hold stays a picture; it became an empty rectangle.
- A slide or layout with a colour mapping of its own is drawn by it, accents and link colours too, and keeps it in the saved `.pptx`. Its colours were its master's, so light text could turn dark, and the mapping was gone after a save.
- A notes page keeps everything on it when the notes change: pictures, drawings, a header, placeholders where they were put. The saved page held the slide's picture, the notes and the page number alone.
- A chart of a kind the kit does not read (funnel, waterfall, treemap), a 3D model, a zoom and ink stay what they are in the saved `.pptx`; the picture kept for other readers took their place. They show as that picture, with its crop and look, in the editor, in exports and in print. Moved, resized, turned, hidden, renamed, linked or described in Kition, they are so in the saved file; a fill, an outline or an effect they cannot take is refused.
- Export, Print and a copy in another format wait for the pictures, sound and video of the slides they hold, and are refused with `missing-media:` and their number when some of those cannot be had. A picture that had not come yet was written as one pixel.
- Saving a `.pptx` waits for pictures, sound and video on their way, 20 seconds at most, and then writes the file without those that cannot be had. The editor says once how many are missing, and the next save tries again.
- Save as Kition Presentation keeps every picture in the host's store before it writes the `.kslide`, which names them; so does a picture pasted or dropped on a slide. When one cannot be kept, or the slides keep changing meanwhile, nothing is written and the editor says so. Such a file could name pictures that were nowhere.
- Leaving the notes field without typing in it writes nothing. It wrote the notes it had shown over a change made meanwhile by an agent or another person.
- Notes typed stay with the slide they were typed on until they are written, and are tried again when an edit is refused. They could be lost, or go to the slide shown next.
- A date inserted in the editor is today's, in your time zone, and a date field shows today's date whenever the presentation is open. It was inserted as `#`, and a date field kept the date it was saved with.
- A second picture inserted, pasted or dropped while the first is selected is added; it replaced the first when that was in a placeholder.
- `slide.headerFooter` changes what it is given and nothing else: turning slide numbers on gave every slide the first slide's footer and date. `hideOnTitle: false` shows the footer row on title slides also after a `.pptx` was opened again, or when it was given for another slide before; it did nothing then.
- A slide cut or copied and pasted keeps its animations and their triggers, and its comments stay on their objects. Pasted into another presentation, it brings the picture and data of a chart or zoom the kit does not read and what its notes page shows; those were empty or showed another picture.
- `file.export` refuses a `scale` or `dpi` at which a slide would be more than 16,000 pixels on a side or 134 million in all, and names the largest that works. It cut off the right part of a wide slide and stretched the rest over the page.
- Notes pages of a PDF leave room for the notes under a portrait slide, and long notes go on on more pages; they are laid out as text is on slides, Chinese too. A portrait deck's had no notes, and long ones were cut. The copies of a printout share the notes, laid out once.
- A `.pptx` with a table of more than 1000 rows or columns, groups more than 32 deep with objects in them, more than 10,000 slide masters or sections, more than 10,000 comments on a slide, or a notes page of more than 1 MB with the addresses it links to is refused with `too-large:`. What was over the limit was left out.
- A slide with a damaged EMF picture opens in the editor; one stopped the editor's engine.
- The editor's engine no longer keeps the parameters of every command, a pasted picture's data among them, until the presentation is closed.
- A `.pptx` with a copied chart (a duplicated slide, a duplicated or pasted chart) opens in PowerPoint. The copy and the original named one workbook, one chart style and one colour style part, and PowerPoint did not open the file.
- A line break in a table cell now starts one paragraph for CRLF, CR and LF alike when
  inserting a table, updating its cells or adding rows.
- A chart copied to a place before it takes nothing of it: the chart keeps its workbook, its styles and what this kit does not read, under the names the file has.
- A table's texts given back as they were read leave the cells as they are. A cell whose text holds a carriage return lost the look of all its runs but the first. Setting one cell's text and a slide composed with a table take every line ending, too.
- The text size of a new table counts each line of its cells; two short lines in a low row were too large for it. A text of more than 100,000 lines is refused for a cell; opened again, a `.pptx` had only the first 100,000.
- A `.pptx` keeps that the title slides hide their footer, date and slide number. Opened again, a footer asked for later came to them.
- Undo and Redo are offered for the steps they can take, the last hundred, and each takes an edit back. Undo stayed on for older edits, after a change that was refused, and while several people edit, and changed nothing. When the slide of the last step was deleted by someone else, Undo takes the step before it and names that one.
- Escape while dragging puts the object back and keeps what an agent or another person changed meanwhile. Their change was taken back too. An agent's undo no longer ends your drag.
- Undo and Escape in a drag take the drag back and nothing else while others edit with you: when they agreed to what you typed before it, or deleted the shape you were dragging, your typing went with it. A drag stays one step to undo however many edits an agent makes meanwhile; after a hundred it could not be undone. A picture that finishes loading during a drag no longer ends it. What could be redone still can after an edit that changes nothing, and after one the host makes, which is not offered to undo either.
- A link to a slide pasted into another presentation goes to the copy pasted with it, or is left out and the editor says so. It went to whatever slide there had the same number. The same holds for a link the list levels of a text give its paragraphs.
- A shape without words copied with Ctrl+C on Linux pastes as that shape. The words copied before it were pasted instead.
- A picture pasted into another presentation before it has loaded shows there once it has. It stayed empty.
- A presentation another program changed while its pictures were still loading shows the picture it has now. The next save put the old one back when the two had the same name.
- Saving a `.kslide` first stores the pictures, sound and video the slides show, and says so when some could not be stored or cannot be found; the next save tries again. They were missing when the slides were opened again, without a word. The host's own Save waits for them too, and one that takes too long no longer holds up the others.

## 0.2.2026122601

- A deck opens with the fonts its text needs and no others: the editor loaded eleven megabytes of them, and carried a Japanese font of five more inside its engine, for every deck. One in English loads none or the stand-in of its Office font.
- Chinese text without a Chinese font of its own is drawn in one face in the editor, Droid Sans Fallback, as in an export. The editor drew the characters a Japanese font has in that one.
- Text is drawn, checked and exported in the fonts the host lends, found by any of their names (`微软雅黑`) and out of a collection (`.ttc`). It was drawn in the kit's own faces, Chinese in Droid Sans Fallback, whatever the host lent. A lent font draws only the text that names it, so a deck looks the same whatever other decks were open. A font whose licence forbids embedding is drawn and is not written into the PDF.
- The built-in themes and font schemes use fonts the kit has: Lora, Caladea, Bricolage Grotesque, Carlito, Arimo, Tinos and Inter. Six themes and seven schemes named others (Merriweather, Montserrat, Poppins, Roboto), so their decks were drawn in Inter, and `theme.fonts` with a scheme's `name` said nothing of it. It answers `fonts` for a missing one now, as for `major` and `minor`.
- `slide.font-substituted` for a Chinese family names the font its Chinese is drawn with as well as the one of its Latin letters.
- A run with a `basis` and two steps or more edits a deck that holds a picture, sound or video, whatever was edited before in the session. Every one after the first edit was refused ("the bundle must be empty").
- An agent names a picture, sound, video or font file by its path in the workspace (`assets/logo.png`), whatever folder the presentation is in. It had to be named from the presentation's folder, and a file outside that folder could not be used.

## 0.2.8

- Undo and Redo are enabled only when you have a step of your own to take. After an agent's edit Undo looked enabled and did nothing; the agent undoes its own steps, as before.
- Korean text shows in the editor: the package carries Nanum Gothic (2 MB), loaded only once a deck has text the other fonts cannot draw. Every syllable was a box. Chinese and Japanese text looks as before.
- The parameters of `slide.background` and `shape.fill` say that a gradient's stop is `{position, color}`, and `section.move` says that `to` counts from 1. They said `pos` and "from 0", and a call written so was refused.
- `shape.altText` changes only what it is given: `decorative` alone leaves the alt text, which it erased. The Alt Text form opens with the selected shape's own text; it opened empty.
- `shape.effects` refuses a shadow, a glow or soft edges in a form it does not take; it took the effect away or put the default shadow there. `text.edit` and `text.set` take a table's `cell` as `{row, column}` too, as the table commands do, and refuse any other form; `text.edit` went to the first cell.
- `animation.timing` keeps `rewind`: it is saved in a `.pptx` and read from one. The command took it and nothing changed.
- The volume, loop, autoplay, rewind after playing, playing across slides, hiding and full screen of an audio or video clip are saved in a `.pptx` and read from one; they were lost on save, and a file's own were not read.
- A picture, sound or video inserted without a description has no alt text, and `slide_check` reports a picture's as `slide.missing-alt-text`; it was given its file's name.
- The `fix` of `slide.text-off-slide` brings the text back on the slide when its box is already on it: it wraps the text, shrinks it to the box or moves the box. It gave the frame the box had. A `fix` that moves an object keeps it mirrored and places a turned one by what it covers.
- `slide.notes` takes its `text` as a plain string and refuses any other form; given the text object `{paragraphs}` it answered `ok` and emptied the notes. The agent's catalogue says `text` is a string there and in `slide.fromOutline`; it offered the text object. A text or a name left out of `slide.notes`, `slide.fromOutline`, `slide.rename` or `section.rename` is asked for, not taken as empty. A cell of `table.insert`, a category, name, value or total of `chart.insert` and `chart.data`, and an item of `smartGraphic.insert` in another form is refused; it was left blank or dropped.
- Slides opened again on a busy machine show the zoom you left. They could open fitted to the window instead, and that zoom was then kept.
- `kit.json` claims conformance level `agent-ready`: a preview of a `slide_check` diagnostic's `target` that names an object shows that object, with a little of the slide around it and the text drawn past its box; it showed the whole slide. A target that names a slide shows the slide, as before.
- `slide_inspect` without a `target` lists what is on each slide: its objects with `id`, `kind`, `name` and `text`, a table's `cells` and a chart's `title`. It listed the slides alone. In a long deck the slides past the first 24,000 characters answer `shapeCount`; read them with a `target`.
- A `.kslide` whose `content.json` is a host's snapshot (it holds a `version`) is refused as `damaged`.
- A presentation of 300 to 500 MB is edited without waits of seconds. Its pictures and videos are in the engine's memory once and are hashed a little at a time after it opened, not all at the first key; the slide panel draws the slides in view first and leaves the engine free between the others, and the large photos of the next slide are decoded ahead. Reading a slide no longer decodes the photo it shows a second time.
- A `.pptx` with more than the kit takes is refused with `too-large:` and the limit: 1024 MB unpacked in the editor (2048 MB in the headless kit), 96 MB in one XML part, 10,000 slides, 20,000 objects on a slide, 4096 parts the kit does not edit. What was over a limit used to be left out with a line in the log, and the next save lost it.
- A `.pptx` opened to be read copies nothing into the host's asset store; its media goes there with the first change. The engine exports `assetsToKeep`, `hashMedia` and `prepareSlide`.
- A presentation that takes long to save is saved less often while it is edited: eight times what the last save took after the last change, at most 30 seconds.

## 0.2.7

- A `.pptx` carries no Kition identity: the document id is no longer written into a custom XML part, and one an older file holds is not read and is dropped on save. Only a `.kslide` answers `file.identity` and `file.fork` with its document.
- No user id of the host goes into a `.pptx`: Kition's comments extension keeps no author principal id, and a mention is written by its name (KitCommon CM-C13); read back, the name stands for the person.
- The comments panel follows the SDK's one permission rule (KitCommon CM-C12); Slide's own `canEdit`/`canDelete` and `othersReadOnly` are gone.
- The development host is opened with `?kdm-state=1` (was `?replica=1`).
- The engine exports `reconcileComments`, `setCommentRole` and `setCommentName` (`kition_kit::export_comment_members!`). On opening, a `mirror` comments part gives the comments of the `.pptx` back their authors' user ids and, while a comment's body is the part's, the mentioned people's, matched by the comment id `comment.list` gives, as one `system` change that no undo takes back; the deck stays clean. `setCommentRole`: `comment` = commenting only, `view` refuses every comment write. `setCommentName` gives the person's display name, by which a comment read from a file under that name is theirs.

## 0.2.6

- Changes since 0.2.5.

## 0.2.5

- Changes since 0.2.4.

## 0.2.4

- In the editor and read-only preview, the slide panel shows smaller thumbnails when space is
  limited. Hover over the panel or focus it with the keyboard to enlarge the thumbnails without
  moving the slide.

## 0.2.3

- Check inherited typography for editor formatting and enforce agent restrictions.
- The manifest declares KHP 202612. The document format is unchanged.

## 0.2.2

- The editor uses Kition SDK 0.2.2. Agents use the same commands and data types in the editor and in headless sessions.

## 0.2.0

- Version 0.2.0: Kition's vocabulary unification is an incompatible change, so every Kition
  package moves from 0.1.x to 0.2.0 together. Protocol and format versions stay 1.

- `font.embed` embeds a TrueType or OpenType font from a workspace file or base64 data in the
  presentation: its text is drawn with it (also where the kit reads no system fonts), and a .pptx
  saved from it carries the font as an uncompressed Embedded OpenType part. Fonts a .pptx embeds
  uncompressed are drawn when it opens.

- Card type increases preserve title line counts and avoid short CJK endings in labels and bodies. Text layout keeps filename extensions together across cards, titles and table cells.

- Inserting text at the start of a title paragraph keeps its run formatting. Cards, flows and comparisons center measured rows between the heading and footer. Slide checks flag sparse cards and underfilled handmade layouts.

- Compose editable pages with Soundings and Linen themes, measured cards, native tables and connected flows. Slide checks report card fit, body alignment, footer placement and background consistency.

- Slide checks report readability, content density and repeated layouts. The agent guide includes a complete editable comparison slide.

- The open editor accepts guarded multi-step writes, preserves the inspected revision on handoff, and exposes command targeting annotations.
- Slide opens in Classic. Menus remains available from the display mode menu.

## 0.1.0

First public version.
