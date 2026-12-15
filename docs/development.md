# Development

How to build Kition Slide from source, run its tests, take the README's pictures and publish the
kit's package. To use Slide, start with the [README](../README.md).

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/` | The engine (Rust), in groups: `kdm`, `engine`, `formats`, `media`, `render`, `support`; compiled to WebAssembly for the editor |
| `bindings/` | The engine's two outlets: `wasm` (the in-page editor's engine, behind Kition's `KitDocument` contract) and `headless` (the `kition-slide` program for Kition's agent and `kition mcp`) |
| `web/` | The kit's editor (React, on kition-sdk's `@kition/sdk/editor`) |
| `agent/` | The agent guide and checks (KHP) |
| `conformance/` | The sample presentations the conformance checks open (KHP) |
| `kit.json` | The kit manifest (KHP) |
| `features.yaml`, `cases/` | The feature catalogue and its cases ([quality.md](quality.md)) |
| `docs/` | Documents: entry documents at the first level, parity documents in `docs/parity/` |
| `assets/readme/` | The README's pictures |
| `tools/` | The repository's own tools: `tools/xtask` (`cargo xtask`) |

## What comes from where

Nothing is read, disassembled or copied from another vendor's presentation software or any other
vendor's product, and none of its wording is copied beyond feature and menu names. File formats
come from public standards: ECMA-376 / ISO/IEC 29500 (Office Open XML) and ISO 32000 (PDF).
Preset shape geometry is re-derived in kition-sdk's `kition-office-core` (`preset`). No GPL, AGPL,
LGPL or MPL code is copied; permissive crates are fine as dependencies. The media codec and
container crates (H.264, HEVC, VP9, AV1, Opus, MP4, Matroska, Ogg) come from Kition SDK.
What may be added as an asset is in [attribution.md](attribution.md).

## Build and test

```sh
cargo test --workspace
cargo build --release -p kition-slide                  # the headless kit: target/release/kition-slide
cd web && pnpm install && pnpm engine && pnpm test:flow
```

`pnpm engine` builds `bindings/wasm` into `web/public/engine` and copies fonts from a
[kition-fonts](https://github.com/KitionAI/kition-fonts) checkout next to this repository (or the
one `KITION_FONTS_DIR` names). `pnpm dev` serves `dev.html`, which hosts the editor the way Kition
does; `web/package.json` lists the other browser tests (`test:ribbon`, `test:scroll`,
`test:table`, `test:chart`, …).

Shipped code never panics: most crate roots deny `unwrap`, `expect`, `panic!` and the like
outside tests ([architecture.md](architecture.md), Never crash).

The check every change passes is `cargo xtask ci`, which the kit's CI run on GitHub runs with the
other tests ([quality.md](quality.md)); `cargo xtask --help`
lists the other tasks. `cargo xtask parity` recomputes the summary of
[parity/parity-checklist.md](parity/parity-checklist.md).

### Rewrite the committed presentations

The committed `.kslide` files are written by the kit's own code, so a change to what a presentation
file holds is followed by writing them again (from the repository root). Set
`KITION_REPRODUCIBLE_IDS` (a number, the seed: `KITION_REPRODUCIBLE_IDS=1794182400`) for each
command: the writers then count the document id, actors and object ids from it, and two runs write
the same bytes:

1. `KITION_WRITE_CONFORMANCE=1 cargo test -p kition-slide-kit conformance`: the conformance
   presentations, their expected previews and `agent/checks.json` (`conformance/`);
2. `KITION_WRITE_CASE_INPUTS=1 cargo test -p kition-slide-kit conformance`: the `.kslide` inputs of
   the `slide.agent.*` cases (`cases/slide.agent.*/*/input/`);
3. `cargo run -p kition-slide-kit --example sample -- web/public/sample/Sample.kslide`: the editor's
   sample (the native twin of `web/scripts/sample.mjs`, which writes the same presentation from a
   WebAssembly build, with ids drawn at random).

### Write comment samples

`examples/comment_samples` of `bindings/wasm` writes Kition Slide's own .pptx files for a matrix
of comment scenarios, one file per scenario named after it, for a conformance checker of the
comment parts (ISO/IEC 29500 §19.4 and [MS-PPTX]). Each scenario drives the engine through its
commands and saves; the list is in `scenarios.rs`. After each file it opens the file again and
says when the comments differ from what was saved:

```sh
cargo run -p kition-slide-kit --example comment_samples -- <out-dir>                  # the matrix
cargo run -p kition-slide-kit --example comment_samples -- <out-dir> --only reply-chain,long-body
cargo run -p kition-slide-kit --example comment_samples -- <out-dir> --inputs <dir>   # round trips
```

`--inputs` opens every .pptx in `<dir>` instead, gives it one new reply and saves it as
`roundtrip-<name>.pptx`. The case `slide.review.comments/sample-matrix` runs most scenarios.

### The headless kit for an agent

`kition mcp`, a command of `kition` (the Kition SDK's command line, `npm install -g @kition/cli`),
serves `kition-slide` as MCP tools (`slide_inspect`, `slide_run`, `slide_check`, …) on a folder of
presentations, for any MCP client. `--kit` names a build of your own instead of the kit store's; it
finds `kit.json` above the executable:

```sh
cargo build --release -p kition-slide
kition mcp --workspace <folder> --kit target/release/kition-slide
```

[agent/guide.md](../agent/guide.md) is the guide a model reads first; kition-sdk's
[agent guide](https://github.com/KitionAI/kition-sdk/blob/main/docs/sdk/agent.md) covers the
server's options.

### The editor's dependencies

By default `pnpm install` in `web/` installs kition-sdk's `@kition/sdk` and Kition Tessera's
`@kition/tessera` from npm, at the versions the committed `web/pnpm-lock.yaml` pins, so the editor
needs no other checkout. To develop against local checkouts instead, clone `kition-sdk` and
`kition-tessera` next to this repository (or set `KITION_SDK` and `KITION_TESSERA`), run
`pnpm install` in each of them and build the two packages (`pnpm build` in kition-sdk's
`packages/sdk` and kition-tessera's `packages`: their exports are the built `dist/`), then
run `KITION_LINK=1 pnpm install` in `web/`: `web/.pnpmfile.cjs` links them. The linked install
rewrites `web/pnpm-lock.yaml`; do not commit a lockfile changed that way.

## Take the README pictures

[`web/scripts/readme-shots.mjs`](../web/scripts/readme-shots.mjs) takes the editor pictures in
`assets/readme/` with kition-sdk's shared runner (`tools/readme-shots/` there): the development
host in Classic mode, light theme, English, 1440 × 900 at device scale 2, on the kition-showcase
samples `seed-pitch-deck`, `layout-gallery` and `budget-variance-table`. It needs kition-sdk and
kition-showcase checkouts next to this repository (or `KITION_SDK` and `KITION_SHOWCASE`), the
engine in `web/public/` (`pnpm engine`), and no HTTP proxy set:

```sh
cd web
node scripts/readme-shots.mjs                 # every picture, or name some: hero table
cd ../assets/readme
pngquant --quality 70-90 --force --ext .png hero.png layouts.png table.png transitions.png shapes.png
```

Each picture stays under 400 KB. The `made-*.png` pictures are copies of kition-showcase samples'
`thumb.png`. Every file in `assets/readme/` has a row in [attribution.md](attribution.md)
(`cargo xtask assets`).

## Publish

The kit is published on npm as `@kition/slide` (the editor package: the `slide-ui/` folder with
the editor, the engine and the fonts) and `@kition/slide-<platform>` (`kit.json` and the headless
`kition-slide` executable, for darwin-arm64, darwin-x64, linux-arm64, linux-x64 and win32-x64), as
kition-sdk's `tools/kit-npm.mjs` names them.
They are built on GitHub, never on a developer machine: the Package workflow
(`.github/workflows/package.yml`, which calls Kition's reusable `kit-package.yml`) builds the
commit it is started on, with `gh workflow run package.yml -R KitionAI/kition-slide`, and
publishes the packages npm lacks for the `version` in `kit.json`. A version is published once: bump
`version` in `kit.json` to publish a change. Releasing is a maintainer's step.
