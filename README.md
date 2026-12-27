# pocketcad-rust

Parametric CAD (FreeCAD-style): Rust compiled to WASM, in the browser. Part of [pocketcad](https://github.com/verdantbloom/pocketcad).

Status: milestone M0. It opens, edits and saves version 1 `.pcad` files: boxes, cylinders, spheres, extruded
polygons, moves and turns, unions, subtractions and intersections. It shows the solid and its volume and exports
binary STL. No undo, picking or sketches yet; [SPEC.md](SPEC.md) says what comes next.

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

The tests read the shared fixtures from `../fixtures/cad`, where they are in a checkout of the pocketcad
repository. Set `POCKETCAD_FIXTURES` to use another folder.

```sh
cargo test --workspace                          # everything but the browser, interface included
cargo test -p pc-eval --test conformance -- --nocapture    # one line per fixture
PROPTEST_CASES=20000 cargo test --release -p pc-eval --test properties
cargo clippy --workspace --all-targets -- -D warnings

tools/release.sh
node tests/browser/run.mjs                      # dist/ in headless Chrome and Firefox
```

The browser test needs Node 22 or newer, Chrome, Firefox and geckodriver, and no packages. It serves `dist/`
under the content security policy of the live site, runs every fixture in WebAssembly, opens each through the
file picker, edits numbers, reads back the saved files and STLs, and fails on any message in Chrome's console.

After a change of dependencies, `node tools/licences.mjs` updates the notices and fails when a package is not
under a permissive licence.

## Feedback

The Feedback button opens a form. Sending it posts to `/api/feedback` on the site the app came from, where
feedback-intake turns it into a **public** GitHub issue in this repo. It contains the words, the chosen chip,
a picture of the window unless that is unticked, the app version, renderer, number of features and triangles,
the error messages on the screen, the window size, page path, time and browser type. File and document names
are kept out, as is everything the messages quote, and the document itself is not sent. The picture shows what
is on the screen, feature names included. Nothing is sent before Send is pressed. If the service is there but
does not answer, the report waits in localStorage and goes later. On a host without the service the form says
that it could not send, and everything else works.

The form is in `feedback/`, an unchanged copy of the feedback-intake client; `feedback-setup.js` connects it.

## Layout

| Crate | Contents |
|---|---|
| `pc-geom` | Meshes, the shared vertex rules for every primitive, polygons, measures |
| `pc-doc` | The document: reading, checking, editing, saving. Unknown fields are kept |
| `pc-kernel` | Booleans, through [manifold-rust](https://crates.io/crates/manifold-rust). The only crate that knows it |
| `pc-eval` | From document to solid, with a cache per step |
| `pc-io` | STL |
| `pc-app` | The interface, on egui. Only its `web` module knows about the browser |

## Licence

0BSD. Third-party dependencies keep their own licences: see [THIRD-PARTY.md](THIRD-PARTY.md).
