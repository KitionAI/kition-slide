<div align="center">

# Kition Slide

**Kition Slide: a slide editor that opens .pptx files, for people and AI agents**

Layouts and speaker notes · Text and shapes · Tables · Transitions and animations · Opens .pptx · Agent tools with design hints

[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-5645d4)](LICENSE)
[![npm: @kition/sdk/embed](https://img.shields.io/npm/v/@kition/sdk?label=%40kition%2Fsdk&color=5645d4)](https://www.npmjs.com/package/@kition/sdk)
[![KHP 202612](https://img.shields.io/badge/KHP-202612-5645d4)](https://github.com/kitharness/kitharness)
[![Engine: Rust](https://img.shields.io/badge/engine-Rust%20%2B%20WebAssembly-5645d4)](bindings/wasm)

[Use it in Kition](https://kition.ai) · [Embed it](#embed-it-in-your-app) · [Give it to your agent](#give-it-to-your-agent) · [Showcase](https://github.com/KitionAI/kition-showcase/tree/main/slide) · [Developer docs](https://developer.kition.ai) · [KHP](https://github.com/kitharness/kitharness)

</div>

A deck travels. Someone sends you a `.pptx`, you change three slides, and you send it back. Many
tools that open it lose the layouts, the speaker notes or the transitions on the way. An AI agent
has it worse: it sees slides as XML, with no idea which box is the title.

Kition Slide is a slide editor built around the `.pptx` file and its own `.kslide`. You work with
a slides panel, a ribbon and speaker notes. An AI agent works on the same deck through tools that
run the same engine and the same commands. It reads each slide's shapes by id, edits them, and is
told what a designer would change.

<img src="assets/readme/hero.png" alt="The Slide editor on a seven-slide pitch deck: the slides panel, a traction slide with a column chart and three figures, and its speaker notes." width="100%" />

## What it does

### Why Slide

- **Open the `.pptx` you were sent.** Slide edits `.pptx` files and its own `.kslide` and saves
  them back. Slides and layouts, text, shapes, tables, transitions and animations have round-trip
  tests through both formats.
- **Layouts do the arranging.** Start a slide from one of eleven layouts, or change the layout of
  the slide you are on. Duplicate, move, hide and rename slides.
- **Slides that look finished.** Fonts, bullets and numbering, columns and autofit in text; shapes
  you size, rotate, flip, fill and outline; tables with merged cells, borders, shading and styles.
- **Notes and motion, kept in the file.** Write speaker notes under every slide. Set transitions
  and animations with their timing, and they are saved with the deck.
- **An agent works on the same deck.** It names the slide and shapes it acts on, so your current
  slide and selection stay where they are. It is told what a designer would change, with the
  commands that change it, and fixes what the check reports. Its edits can go to a draft that you
  review and merge.
- **Open source, in Rust.** Apache-2.0, engine and editor. The engine is compiled to WebAssembly
  and runs in a Web Worker, off your page's main thread.

### See it

<table>
<tr>
<td width="50%"><img src="assets/readme/layouts.png" alt="The Layout menu open over a template guide whose slide maps eleven layouts as wireframes, from Title Slide to Vertical Title and Text." /><br /><b>Layouts</b>: eleven built-in layouts; give the slide you are on another one from the Layout menu.</td>
<td width="50%"><img src="assets/readme/table.png" alt="A budget table on a slide with the Table Design tab open: its style, shading, borders and the header, banded and total row options." /><br /><b>Tables</b>: a style, banded rows, a header and a total row, shading and borders, from the Table Design tab.</td>
</tr>
<tr>
<td width="50%"><img src="assets/readme/transitions.png" alt="The Transitions tab on the third slide of a pitch deck, with Fade chosen and a duration of half a second." /><br /><b>Transitions</b>: choose one for each slide, with its duration; it is saved with the deck.</td>
<td width="50%"><img src="assets/readme/shapes.png" alt="A rounded card selected on a slide, with its eight size handles, a rotation handle and an adjustment handle for its corners." /><br /><b>Shapes</b>: select one to move, resize, rotate or reshape it with its handles.</td>
</tr>
</table>

### Made with Slide

<table>
<tr>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/slide/product-launch-keynote"><img src="assets/readme/made-1.png" alt="A dark keynote opener with a glowing product ring and a launch date." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/slide/sales-funnel-stages"><img src="assets/readme/made-2.png" alt="A four-stage sales funnel drawn as tapered bands, with conversion rates beside each step." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/slide/water-cycle-lesson"><img src="assets/readme/made-3.png" alt="A school slide that walks the four stages of the water cycle around a sun, with curved arrows." /></a></td>
<td width="25%"><a href="https://github.com/KitionAI/kition-showcase/tree/main/slide/history-of-writing-timeline"><img src="assets/readme/made-4.png" alt="A timeline of seven milestones in writing, from clay tablets to the typewriter." /></a></td>
</tr>
</table>

Every sample is built with Slide's own commands. [See all of them](https://github.com/KitionAI/kition-showcase/tree/main/slide).

### Formats

| Opens | Creates | Exports |
| --- | --- | --- |
| `.kslide`, `.pptx`, `.potx` (edits and saves them; a new deck from a `.potx` or `.potm` is a `.pptx`); `.potm` (to read) | `.pptx`, `.kslide` | `.mp4`, `.pdf`, `.png`, `.jpg`, `.txt` (an outline), `.pptx` |

## Quick start

### Use it in Kition

In Kition, a `.pptx` or `.kslide` file opens in this editor. Kition's agent edits the same deck
with the kit's `slide_*` tools. [Download Kition](https://github.com/KitionAI/kition/releases/latest).

### Embed it in your app

Slide's editor is a static package you host yourself, mounted into your page with
[`@kition/sdk/embed`](https://www.npmjs.com/package/@kition/sdk). You keep the files and the users;
the editor reads and writes through the functions you give it.

1. Download the kit's editor package from npm, `@kition/slide` (`npm pack @kition/slide`), and
   serve the `slide-ui/` folder inside it as static files on its own origin, with the headers in the
   [embed reference](https://github.com/KitionAI/kition-sdk/blob/main/docs/platform/reference/embed.md).
2. Install the SDK and mount the editor:

```sh
npm install @kition/sdk
```

```ts
import { KitionEmbed } from '@kition/sdk/embed'

const editor = await KitionEmbed.mount(document.getElementById('slides')!, {
  kit: { id: 'kit.slide', url: 'https://kits.example.com/slide-ui/' }, // the package you host
  file: { id: 'seed-deck', name: 'Seed deck.pptx' },
  storage: {
    read: async (id) => api.read(id),                    // { bytes, version }
    write: async (id, bytes, { expectedVersion }) =>     // refuse a stale version
      api.write(id, bytes, expectedVersion),             // { version }
  },
})
```

Every save carries the version it read, so an edit made elsewhere is never written over. Identity
and permissions, co-editing, and an agent's draft reviewed in your page are in the
[embed guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/embed.md).

### Give it to your agent

The engine also runs headless, and `kition`, the Kition SDK's command line, serves it as MCP tools
(`slide_inspect`, `slide_run`, `slide_check`, …) on a folder of presentations, for any MCP client.
Nothing is compiled: you need neither Rust nor the Kition app. Install `kition`, then connect your
agent in the folder:

```sh
npm install -g @kition/cli        # Node.js 20 or later; gives the kition command
kition agent add claude           # or codex, cursor: registers kition's MCP server
```

Without installing it:
`claude mcp add kition -- npx -y @kition/cli mcp --workspace "$PWD"`. Without Node.js, install
`kition` with `curl -fsSL https://unpkg.com/@kition/cli/dist/install.sh | sh`
(Windows: `irm https://unpkg.com/@kition/cli/dist/install.ps1 | iex`)
and run the same `kition agent add`.

`kition` holds no kit. The first time the agent opens a `.pptx` or `.kslide` file, through the
`kit_inspect` tool the server offers until Slide is installed, `kition` downloads Slide's headless
executable into `~/.kition/kits` and the slide tools appear. `kition kit install slide` downloads it
ahead of time, and `kition kit upgrade` moves it to the newest version. Claude Desktop, Cursor,
Codex and the other commands are in the SDK's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md#connect-your-agent)
and [`kition` guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md). To run a
build of your own (working on the kit itself), see
[docs/development.md](docs/development.md#the-headless-kit-for-an-agent).

A real session on a copy of the showcase's seed pitch deck, abridged (a shape's id is `shape:` and 32
hex digits; `slide_inspect` without a target lists the slides and their shapes by id):

```text
> slide_inspect {"path":"pitch.pptx","target":{"id":"slide:333"}}
Opened `pitch.pptx`: 7 slides, 960 × 540 pt
{…,"part":{…,"design":[{"code":"design.small-text",
  "message":"\"TextBox 1\" has text under 15 pt, hard to read when presented. Keep body text at 18 pt or more.",
  "shapes":["shape:bcf89cce…"],"try":["drawing.text {ids, text} (a run's fontSize)"]}],…,
  "id":"slide:333","layout":"blank",
  "notes":"Close on the milestone: 40,000 units makes the Series A story.",
  "shapes":[…,{…,"id":"shape:bcf89cce…","kind":"textBox","name":"TextBox 1","text":"THE ASK"},
    {…,"id":"shape:dbf76b78…","kind":"textBox","name":"TextBox 2","text":"Raising $2.5M"}, …]},"revision":"bkr0",…}

> slide_run {"path":"pitch.pptx","basis":"bkr0","target":{"id":"slide:333"},"steps":[
    {"command":"drawing.text","params":{"ids":["shape:dbf76b78…"],
      "text":{"paragraphs":[{"runs":[{"text":"Raising $3M"}]}]}}},
    {"command":"drawing.text","params":{"ids":["shape:bcf89cce…"],
      "text":{"paragraphs":[{"runs":[{"text":"THE ASK","fontSize":18}]}]}}}]}
Ran 2 commands on `pitch.pptx` (saved): 7 slides, 960 × 540 pt Changes: objects 2 changed; 0 new diagnostic(s), 1 resolved.

> slide_inspect {"path":"pitch.pptx","target":{"id":"slide:333"}}
{…,"part":{…,"design":[],…,"shapes":[…,{…,"id":"shape:dbf76b78…",…,"text":"Raising $3M"}, …]},"revision":"…",…}
```

The agent changed the amount on the closing slide, kept its font and size, and took the design
hint on the small kicker; the second inspect has no hints left. The agent's guide is
[agent/guide.md](agent/guide.md).

## Maturity

Version 0.2.2026122821 · KHP 202612, conformance level `agent-ready`.

| Works today | Partly there | Not yet |
| --- | --- | --- |
| Slides, layouts and speaker notes<br />Text and its formatting: fonts, bullets, numbering, columns, autofit<br />Shapes: size, rotate, flip, fill, outline, effects<br />Tables: rows, columns, merging, borders, shading, styles<br />Setting transitions and animations; agent tools with drafts | Themes and slide masters<br />Charts, pictures, audio and video<br />Comments<br />The slide show, which plays the slides' animations, and the presenter view<br />Export to MP4, PDF, PNG, JPEG and an outline<br />Printing, through a host that prints | Playing transitions, sound and video in the slide show<br />Pasting pictures from the system clipboard<br />Legacy `.ppt` files and OpenDocument `.odp`<br />Exporting animated GIFs |

Known gaps: [docs/gaps.md](docs/gaps.md). What's next: [docs/roadmap.md](docs/roadmap.md).

## Build and contribute

Build and test instructions are in [docs/development.md](docs/development.md). Read
[CONTRIBUTING.md](.github/CONTRIBUTING.md) before opening a pull request, and ask questions in
[Discussions](https://github.com/KitionAI/kition/discussions) or on [Discord](https://discord.gg/xKu4UZp3q8).

<!-- kition-family:begin (generated by kition-base from templates/community/repositories.json, its family; edit the data there, not this text) -->
## The Kition family

Kition is the open pro suite for AI: 16 kits, editors that people and AI agents use on the same files, and the products around them ([all repositories](https://github.com/KitionAI)).

| Product | What it is | Links |
| --- | --- | --- |
| Kition Desktop | The open pro suite for AI: 16 editors and an agent in one desktop app | [GitHub](https://github.com/KitionAI/kition) · [kition.ai](https://kition.ai) |
| Kition Showcase | Sample files for every kit | [GitHub](https://github.com/KitionAI/kition-showcase) · [kition.ai/showcase](https://kition.ai/showcase) |
| Kition SDK | Put Kition's editors in your product, and give the same files to your AI agent | [GitHub](https://github.com/KitionAI/kition-sdk) · [developer.kition.ai](https://developer.kition.ai) |
| `kition` command line | Install kits on demand and run them for your agent: `npx @kition/cli` | [developer.kition.ai](https://developer.kition.ai) · [Guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/cli.md) |
| Kition One | A self-hosted team workspace built on Kition's kits, with real-time co-editing; in development | [one.kition.ai](https://one.kition.ai) |
| Kit Harness Protocol (KHP) | The open protocol by which an AI agent uses a kit | [GitHub](https://github.com/kitharness/kitharness) · [kitharness.org](https://kitharness.org) |
| Kition Base | What Kition's kits are built on: the engine contract, the data model, the protocols and the editor | [GitHub](https://github.com/KitionPkg/kition-base) |
| Kition Tessera | The design system for kits | [GitHub](https://github.com/KitionAI/kition-tessera) · [tessera.kition.ai](https://tessera.kition.ai) |
| Kition Universe | A 3D map of the kits and what they make | [GitHub](https://github.com/KitionAI/kition-universe) · [universe.kition.ai](https://universe.kition.ai) |
| Kition Resources | The open fonts and the recordings of instruments the editors use | [GitHub](https://github.com/KitionAI/kition-resources) |

| Product line | Kits |
| --- | --- |
| Office | [Note](https://github.com/KitionAI/kition-note) · [Table](https://github.com/KitionAI/kition-table) · [Board](https://github.com/KitionAI/kition-board) · [Doc](https://github.com/KitionAI/kition-doc) · [Sheet](https://github.com/KitionAI/kition-sheet) · **Slide** · [PDF](https://github.com/KitionAI/kition-pdf) · [HTML](https://github.com/KitionAI/kition-html) |
| Design | [Photo](https://github.com/KitionAI/kition-photo) · [Vector](https://github.com/KitionAI/kition-vector) · [Layout](https://github.com/KitionAI/kition-layout) · [Design](https://github.com/KitionAI/kition-design) |
| Media | [Film](https://github.com/KitionAI/kition-film) · [Motion](https://github.com/KitionAI/kition-motion) |
| Engineering | [CAD](https://github.com/KitionAI/kition-cad) · [Scene](https://github.com/KitionAI/kition-scene) |
<!-- kition-family:end -->

## License

Apache-2.0 ([LICENSE](LICENSE)). Third-party licenses and notices are listed in [NOTICE](NOTICE)
and [docs/attribution.md](docs/attribution.md).

Portions of this kit are derived from a project dual-licensed under MIT or Apache-2.0, used here
under the MIT License and credited in [NOTICE](NOTICE).
