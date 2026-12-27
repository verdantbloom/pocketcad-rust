# pocketcad-rust

Parametric CAD (FreeCAD-style): Rust compiled to WASM, in the browser. Part of [pocketcad](https://github.com/verdantbloom/pocketcad).

Status: M0 and most of M2. It opens, edits and saves `.pcad` files of version 1 (boxes, cylinders, spheres,
extruded polygons, moves and turns, unions, subtractions and intersections) and of version 2 with sketches: lines,
arcs, circles and points on the XY, XZ or YZ plane, held by 17 kinds of constraints, and pads and pockets made from
them. It shows the solid and its volume, undoes and redoes every change, and exports binary STL. Not there yet:
picking on the solid, revolve, sketches on faces, trimming, expressions and STEP; [SPEC.md](SPEC.md) says what comes
next.

## Sketching

*New sketch* asks for a plane. Draw with the tools above the view: click, or press and drag. New points snap to round
numbers, to points and onto curves, and level and upright lines are kept so unless *Auto H/V* is off. With *Select*, click parts to select
them and drag them to see what can still move; then add constraints on the left and type sizes on the right. Blue can
move, green cannot. A change that contradicts a constraint is not made, and the message names those involved.
*Finish sketch*, then *Pad* for a solid, or *Pocket* to cut into the result. A pocket is stored as a pad and a
subtraction, and shown and deleted as one step. *Edit sketch* goes back at any time, and the solid follows.

In a small window, such as on a phone, the drawing gets most of the screen. The tools are in a row that scrolls
sideways, the constraints that fit the selected parts appear in the row under the drawing, and *Details* unfolds the
panel with all constraints and numbers. Files, the name, help and feedback are in *Menu*.

- [SPEC.md](SPEC.md): what gets built, milestone by milestone
- [RESEARCH.md](RESEARCH.md): sources, and what was not verified
- [Shared file format](https://github.com/verdantbloom/pocketcad/blob/main/SPEC.md), which overrides this repo's SPEC.md where they differ
- [Shared test fixtures](https://github.com/verdantbloom/pocketcad/tree/main/fixtures/cad)
- SHARED.md: this track's original format proposal, superseded

## Run

Needs [rustup](https://rustup.rs), which picks up the right Rust from `rust-toolchain.toml`, and
[trunk](https://trunkrs.dev) 0.22.3 or a later 0.22.

```sh
trunk serve --release        # then open http://127.0.0.1:8080/
```

## Build

```sh
trunk build --release
```

The result is in `dist/`. It is static and works from any folder of any web server. The
browser needs WebGL2. To publish a build, use `tools/release.sh`, which also keeps the folder names of your
machine out of it. The first build downloads wasm-bindgen and wasm-opt.

## Test

The tests read the shared fixtures from `../fixtures/cad`, `cad-v2` and `cad-v2-solve`, where they are in a checkout
of the pocketcad repository. Set `POCKETCAD_FIXTURES` to another `cad` folder; the other two are looked for beside it.

```sh
cargo test --workspace                          # everything but the browser, interface included
cargo test -p pc-eval --test conformance -- --nocapture    # one line per fixture
PROPTEST_CASES=20000 cargo test --release -p pc-eval --test properties
cargo clippy --workspace --all-targets -- -D warnings

tools/release.sh
node tests/browser/run.mjs                      # dist/ in headless Chrome and Firefox
```

The browser test needs Node 22 or newer, Chrome, Firefox and geckodriver, and no packages. It serves `dist/`
under the content security policy of the live site, runs every fixture in WebAssembly, opens each document through
the file picker, edits numbers, draws and constrains a plate with a hole, pads and pockets it with the mouse and with
touches, checks the sketch layout at 360 by 740, 390 by 844 and 844 by 390, reads back the saved files and STLs, and fails on any message in Chrome's console.

After a change of dependencies, `node tools/licences.mjs` updates the notices and fails when a package is not
under a permissive licence.

## Feedback

The Feedback button opens a form. Sending it posts to `/api/feedback` on the site the app came from, where
feedback-intake turns it into a **public** GitHub issue in this repo. It contains the words, the chosen chip,
a picture of the window unless that is unticked, the app version, renderer, number of features and triangles,
the error messages on the screen, the window size, page path, time and browser type. File and document names
are kept out, as is everything the messages quote, and the document itself is not sent. The picture shows what
is on the screen, with the names of the document, its steps and the parts of its sketches left out. Nothing is sent before Send is pressed. If the service is there but
does not answer, the report waits in localStorage and goes later. On a host without the service the form says
that it could not send, and everything else works.

The form is in `feedback/`, an unchanged copy of the feedback-intake client; `feedback-setup.js` connects it.

## Layout

| Crate | Contents |
|---|---|
| `pc-geom` | Meshes, the shared vertex rules for every primitive, polygons, measures |
| `pc-sketch` | Sketches: constraints, the solver, degrees of freedom, closed outlines. No outside packages |
| `pc-doc` | The document: reading, checking, editing, saving. Unknown fields are kept |
| `pc-kernel` | Booleans, through [manifold-rust](https://crates.io/crates/manifold-rust). The only crate that knows it |
| `pc-eval` | From document to solid, with a cache per step |
| `pc-io` | STL |
| `pc-app` | The interface, on egui. Only its `web` module knows about the browser |

## Licence

0BSD. Third-party dependencies keep their own licences: see [THIRD-PARTY.md](THIRD-PARTY.md).
