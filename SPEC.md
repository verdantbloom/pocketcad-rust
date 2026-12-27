> **Shared format:** [../SPEC.md](https://github.com/verdantbloom/pocketcad/blob/main/SPEC.md) overrides anything below that disagrees with it.
> This track's required changes are listed in [../RECONCILIATION.md](https://github.com/verdantbloom/pocketcad/blob/main/RECONCILIATION.md).
> **Licence:** settled as 0BSD for this project's own code. Dependencies keep their own licences.

# pocketcad / cad-rust: specification

Track: FreeCAD-style parametric CAD, written in Rust, compiled to WebAssembly, running in the browser.
Status, 27 December 2026: M0 is built, and of M2 everything but revolve, cone and torus, on version 2 of the shared
format with the `sketch` and `rims` capabilities: corners of a sketch and outlines of a prism can be rounded and
bevelled. Undo and redo of M1 are built too. The rest is a plan. Where this text says
"SHARED", the shared format has since decided; section 3 of ../SPEC.md is what the code follows.
Companion files: `RESEARCH.md` (evidence, with what is and is not verified) and `SHARED.md` (requests
to the shared document format). The seed is `../SPEC.md` ("v1"); this app must always open v1 documents.

Version numbers and licences quoted here were read from crates.io on 2026-12-26. Nothing has been
compiled. Statements that depend on an unbuilt combination of crates are marked **(unverified)**; M0
exists partly to settle them.

---

## 1. Goals and non-goals

### Goals

1. A parametric solid modeller in the PartDesign style: sketch on a plane, constrain it, pad or pocket
   it, edit any earlier number and have the model rebuild.
2. Runs from static files in desktop Chrome and Firefox, usable with touch on a phone-sized screen. No
   server, no account, works offline once loaded.
3. Opens every valid v1 document and passes the shared conformance test on all of them, at every
   milestone, forever.
4. Output fit for 3D printing: closed meshes, binary STL and 3MF.
5. Entirely free and open source; no dependency under GPL, LGPL or AGPL; project licence
   `MIT OR Apache-2.0`.
6. A core that does not know it is in a browser, so it can be tested natively and, optionally, reused
   by the phone tracks (§12).

### Non-goals

- Assemblies, technical drawings, FEM, CAM, BIM, rendering, scripting or macro systems, add-ons.
- FCStd import with history, IGES, OCCT `.brep`.
- Exact B-rep geometry in the main line. Curved surfaces are tessellated at a document tolerance. A
  B-rep path is a gated experiment (M6), not a promise.
- Real-time collaboration, cloud storage, accounts.
- Writing our own boolean kernel or our own B-rep kernel.
- Pixel-identical rendering across browsers.

---

## 2. Features, prioritised

Priority reasoning is from FreeCAD's documented beginner workflow (Body → Sketch → Pad/Pocket → dress-up)
and the 3D-printing use case. No usage survey was found, so the ordering is judgement, not data.

| Pri | Feature | Milestone |
|---|---|---|
| P0 | Open/save v1 JSON; all eight v1 features; validation with readable errors | M0 |
| P0 | Orbit/pan/zoom viewport, shaded with edges | M0 |
| P0 | Feature list; edit numeric fields; live rebuild | M0 |
| P0 | Binary STL export | M0 |
| P1 | Add, delete, rename, reorder features; undo/redo; autosave | M1 |
| P1 | Picking and highlight; fit view; standard views; bounding box and volume readout | M1 |
| P1 | Touch navigation and phone layout | M1 |
| P1 | 3MF export; STL import as a `mesh` feature | M1 |
| P1 | Sketcher: points, lines, arcs, circles, rectangles; construction geometry | M2 |
| P1 | Constraints with solver, degrees-of-freedom readout, conflict reporting | M2 |
| P1 | Pad, pocket, revolve from sketches; cone and torus primitives | M2 |
| P2 | Named parameters and expressions | M3 |
| P2 | Datum planes; sketch on a planar face (face tags) | M3 |
| P2 | Linear and polar pattern, mirror; scale in transform | M3 |
| P2 | Sketch tools: fillet and chamfer of corners (built), offset, trim; SVG and DXF sketch import/export | M3 |
| P2 | Evaluation off the main thread; incremental rebuild; installable offline (PWA) | M4 |
| P3 | Measure tool (distance, angle), section view, per-feature colour, thumbnails | M5 |
| P2 | Round and bevel of the outline of a prism (`rims`) | built |
| P3 | Fillet and chamfer of any 3D edge; STEP export and import | M6 (gated spike) |
| P4 | Shell, loft, sweep, hole helper, text in sketches, splines and ellipses | after M6, unscheduled |

---

## 3. Milestones

Each milestone ends with the acceptance criteria in §9.4. A milestone is not done until the v1
conformance suite passes in native tests and in both browsers.

- **M0 – Seed viewer/editor.** End to end and small: load a v1 document, evaluate it, show it, change a
  number, save it, export STL. Proves the toolchain (trunk + eframe + manifold-rust on wasm32), the
  kernel adapter, and the browser test harness.
- **M1 – Usable CSG editor.** Full editing of the v1 feature set with undo, picking, touch, autosave,
  3MF, STL import.
- **M2 – Sketcher and sketch features.** Document version 2. Solver go/no-go at the start (§5.5).
- **M3 – Parametrics.** Parameters, expressions, datums, face references, patterns, sketch tools, 2D
  exchange.
- **M4 – Scale and polish.** Web Worker evaluation with cancel, caching, PWA, performance targets met.
- **M5 – Inspection.** Measure, section, colours, thumbnails.
- **M6 – B-rep spike (gated).** Time-boxed experiment with monstertruck for 3D fillets and STEP. Has
  explicit exit criteria (§4.4). The main line does not depend on it.

---

## 4. Kernel decision

### 4.1 Decision

**manifold-rust 0.19.10 (Apache-2.0) is the solid kernel, used only for booleans, behind our own
`Kernel` trait. Primitives, extrusions and revolutions are generated by our own code as indexed
triangle meshes.** A B-rep kernel is not on the main line.

### 4.2 Why

- The v1 conformance test is defined on closed triangle meshes with polyhedral expected values
  (a cylinder is a `segments`-sided prism). A mesh kernel satisfies it by construction; a B-rep kernel
  would have to tessellate back to exactly those prisms.
- Booleans are where kernels fail. manifold-rust is a port of an established algorithm that guarantees
  manifold output, and it offers a second exact-arithmetic engine with an `Auto` mode for inputs the
  first cannot take (useful for imported STL). truck's own documentation says its booleans work "only
  for shapes where faces intersect transversally" and that tangent cases are unsupported. Coincident
  and tangent faces are the normal case in user models (a pocket flush with a face, two boxes sharing a
  wall).
- Pure Rust, `#![forbid(unsafe_code)]`, no C++ toolchain, and upstream ships a browser demo and states
  the wasm build's one limit (single-threaded).
- Generating primitives ourselves removes any dependence on the kernel's vertex placement (the seed
  fixes cylinder vertex angles; SHARED A1 fixes the sphere), and shrinks the kernel surface to four
  calls, so the kernel can be replaced.

### 4.3 What this costs

- **No fillets or chamfers of arbitrary 3D edges** on the main line. Instead sketch corners are cut before padding, and
  the outline of a box, cylinder, extrusion or pad at its ends or sketch plane (§5.6), which covers a large share of
  printed-part needs. Edges that a boolean made wait for M6.
- **No STEP export of exact geometry.** STEP is deferred to M6.
- Curves are faceted. Mitigation: a document tolerance (default chord error 0.02 mm, SHARED B3) and
  smooth shading from analytic normals where the generating feature is known.
- The kernel is young (first published July 2026) with one principal author. Mitigation: exact version
  pin, the `Kernel` trait, our own conformance and property tests run against it on every change, and
  `cargo vendor` of the pinned source into the repository at M0 so a yanked or vanished crate cannot
  stop a build.

### 4.4 Rejected alternatives

| Alternative | Why rejected for the main line |
|---|---|
| truck 0.6 / truck-shapeops 0.4.0 | Booleans limited to transversal intersections; no `difference` export; open issues for panics, hangs and coincident geometry; fillet is single-edge and only on master; no crates.io release since 2024-09-20. |
| monstertruck 0.4.3 | Adds `difference`, healing, a rewritten fillet engine and STEP, but states it keeps truck's boolean algorithm; under 10 months on crates.io, about 189 fork-specific commits by one person, under 3,100 downloads per crate. Too young to be the foundation; right candidate for the M6 spike. |
| manifold3d, manifold-rs | Wrap the C++ library; wasm32-unknown-unknown has no C++ runtime (unverified, not attempted). |
| opencascade-rs | LGPL-2.1, C++; conflicts with the licence goal and the build target. |
| csgrs | BSP-tree CSG; robustness concerns; not evaluated further. |
| boolmesh | MPL-2.0, created November 2025; no advantage over manifold-rust. |
| fornjot | Archived; README says the project was shut down. |
| Writing our own | Fornjot and CADmium show where that leads. |

**M6 exit criteria** (all required to adopt a B-rep path; otherwise record the result and stop):
monstertruck builds for wasm32-unknown-unknown; on a fixed set of 30 models from our fixtures
(including flush pockets and shared walls) boolean results tessellate to closed meshes within 1e-3 of
expected volume in at least 29; fillet of a single box edge, of four parallel edges, and of a closed
loop of edges on a padded profile all succeed; STEP written for those models opens in FreeCAD with one
solid and matching volume; added compressed wasm size is recorded and accepted by the owner.

---

## 5. Architecture

### 5.1 Stack

| Layer | Choice | Rejected |
|---|---|---|
| Language/target | Rust stable 1.100.1, `wasm32-unknown-unknown`; the same code also builds natively for tests and a desktop debug build | emscripten, nightly features |
| Build | trunk 0.22.3; `wasm-bindgen = "=0.2.130"` so the cached CLI in `~/.cache/trunk` is used | wasm-pack (not installed, not needed) |
| UI | egui + eframe 0.38.1, one full-page canvas | Leptos/Dioxus/Yew (two worlds: DOM panels plus a GL canvas, more glue; kept as fallback if phone text entry proves unusable); Slint (GPL or proprietary terms); iced (web status unknown); Bevy (engine-sized) |
| GPU API | WebGL2 through eframe's `glow` backend (glow 0.17.x), custom shaders in an egui paint callback | wgpu: WebGPU is absent in Firefox on Linux and Android and limited in Chrome on Linux, so WebGL2 must work anyway; one path is cheaper to test than two. Revisit when WebGPU is baseline. three-d: a second abstraction with frequent breaking changes |
| Maths | `glam` 0.34 (`DVec3`/`DMat4` in the core, `f32` types at the GPU boundary) | cgmath (last release 2021), nalgebra (heavier; arrives transitively only if `bvh` is adopted) |
| Kernel | manifold-rust 0.19.10 behind `Kernel` | §4.4 |
| Sketch solver | our own, in `pc-sketch` (§5.5) | ezpz 0.2.29 (§5.5); slvs (GPL-3.0), planegcs (LGPL-2.1, separate emscripten module) |
| Serialisation | serde, serde_json | |
| File access | `<input type=file>` and Blob download through `web-sys` directly in M0; evaluate `rfd` 0.18.0 in M1 | File System Access API as the only path (Chrome only) |
| Persistence | localStorage for autosave (M1), moving to IndexedDB if documents exceed quota | |
| Threads | main thread through M3; a Web Worker running a second instance of the core from M4 | wasm-bindgen-rayon (needs nightly, build-std, cross-origin isolation) |

### 5.2 Workspace layout

```
cad-rust/
  Cargo.toml            workspace, shared dependency versions, [profile.release] opt-level="s", lto
  Cargo.lock            committed
  rust-toolchain.toml   channel 1.100.1, targets wasm32-unknown-unknown
  LICENSE-MIT, LICENSE-APACHE, THIRD-PARTY.md
  crates/
    pc-doc/      document model, serde, validation, v1/v2 handling, expressions      (no wasm deps)
    pc-geom/     Mesh, primitives, extrude/revolve generators, measures, transforms  (no wasm deps)
    pc-kernel/   trait Kernel; ManifoldKernel                                         (no wasm deps)
    pc-eval/     evaluator, per-feature results, cache, error propagation            (no wasm deps)
    pc-io/       STL write (M0); STL read, 3MF (M1); SVG, DXF (M3)                   (no wasm deps)
    pc-sketch/   sketch model, solver, profile extraction                            (no wasm deps)
    pc-app/      eframe application: UI, viewport renderer, browser glue, selftest
  fixtures/
    v1/<name>.json, v1/<name>.expected.json     analytic expectations (§9.2)
    v2/...                                      from M2
  web/
    index.html, Trunk.toml
  tests/browser/        scripts that drive headless Chrome and Firefox (§9.3)
```

Dependency direction: `pc-app → pc-eval → {pc-kernel, pc-sketch, pc-geom, pc-doc}`, `pc-io → pc-geom`.
Nothing below `pc-app` may depend on `web-sys`, `wasm-bindgen`, egui or a clock. That rule is what
makes native testing meaningful and phone reuse possible.

### 5.3 Core types (interfaces, not code)

```
Mesh        { positions: Vec<[f64;3]>, triangles: Vec<[u32;3]>, tri_face: Vec<u32>,
              faces: Vec<FaceInfo> }      // indexed, CCW outside, welded
FaceInfo    { feature: FeatureId, tag: String, kind: Planar{origin,normal} | Curved }
Measures    { volume, bbox: Option<(min,max)>, closed: bool, triangles, genus }

trait Kernel {
    type Solid: Clone;
    fn import(&self, mesh: &Mesh) -> Result<Self::Solid, KernelError>;   // must be closed
    fn export(&self, solid: &Self::Solid) -> Mesh;
    fn boolean(&self, op: Union|Subtract|Intersect, inputs: &[&Self::Solid])
        -> Result<Self::Solid, KernelError>;
    fn transform(&self, solid: &Self::Solid, m: &Affine3) -> Self::Solid;
}

Evaluator::evaluate(&Document, &dyn Kernel, &mut Cache) -> Evaluation
Evaluation  { per_feature: Map<FeatureId, Result<Arc<Shape>, FeatureError>>, root: Option<Arc<Shape>> }
```

- `pc-geom` builds every primitive itself: box (12 triangles), cylinder/cone prism with vertex k at
  360·k/segments, UV sphere per SHARED A1, torus, polygon extrusion (triangulated caps via ear
  clipping; `earcutr` 0.5.0, ISC), sketch pads with holes, revolutions.
- Face provenance: every generated triangle carries a face index; `FaceInfo.tag` follows SHARED B6.
  Through booleans, provenance is carried by the kernel's per-face ids if the Rust port exposes them
  on `MeshGL64` **(unverified; `face_id` fields and `TriRef::same_face` exist in `types.rs`)**. The
  fallback, which needs nothing from the kernel, is geometric: after a boolean, each output triangle
  is matched to the input face whose surface it lies on (plane test for planar faces, distance to the
  generating surface for cylinder/cone/sphere/torus faces). M1 decides which path is used.
- Transform uses our own matrix `Rz·Ry·Rx` then translation, never the kernel's Euler helper, so the
  rotation convention is ours.
- The evaluator is a single in-order pass, as the seed requires. A feature whose input failed is
  reported as "blocked by <id>", not evaluated.
- Cache key per feature: hash of its resolved fields (after expression evaluation) and its inputs'
  keys. Editing one number re-runs only that feature and what depends on it.

### 5.4 Application structure

- `AppState { document: Arc<Document>, history: UndoStack, evaluation, selection, mode: Model | Sketch,
  camera, ui prefs }`. All edits are `Command`s that produce a new `Document` value; undo is a stack of
  previous `Arc<Document>` (documents are small; cap 200 entries).
- Rebuild is triggered by any document change, debounced by one frame. While dragging a number the
  previous shape stays on screen until the new one is ready.
- The viewport renderer owns two GL programs (shaded triangles with a simple head-light and face-id
  flat attribute; lines for feature edges and sketch geometry) and uploads buffers only when the
  evaluated mesh changes. Feature edges are edges between triangles of different faces, plus boundary
  edges of smooth faces by a 30° dihedral rule.
- Picking is CPU ray casting against the root mesh, brute force in M1, with a BVH (`bvh` 0.13.0, MIT)
  if profiling shows the need. It returns triangle → face → feature. CPU picking is testable natively
  and has no GPU readback.
- Browser glue (file input, download, localStorage, URL flags, selftest output) is confined to one
  module of `pc-app` behind a `Platform` trait with a native implementation for the desktop build.

### 5.5 Sketcher and solver (M2, built)

- Points hold coordinates; lines, arcs and circles refer to points. The stored coordinates are the solved ones:
  evaluation never calls the solver. Residuals, sides, degrees of freedom, redundant and conflicting constraints are
  as section 3 of ../SPEC.md defines them, and are not repeated here.
- **Decision: our own solver**, with no outside package. The format defines redundancy, conflicts, the side a tangent
  or distance keeps and "a solved sketch comes back unchanged" exactly, and those definitions need the residuals and
  the rank analysis to be ours. ezpz was not built or measured; the gate planned here before was not run.
- Method: unknowns are point coordinates and radii; analytic derivatives; Levenberg–Marquardt with a damped Cholesky
  step, for each connected group on its own. Degrees of freedom are the unknowns less the rank of the derivatives. A
  constraint is redundant when all its equations can be left out without lowering the rank. When no solution is found
  the constraints that remain unmet are reported as conflicting, and the document stays as it was.
- Dragging pulls the points held toward the pointer, then solves without the pull, starting from the frame before.
- Noise is taken out of solved numbers: what moved by less than 1e-12 stays, the rest gets 12 decimals at most.
- A sketch with a constraint of an unknown type is kept, padded and shown, but cannot be changed until that
  constraint is deleted: the app cannot know what it would break.
- Measured on 27 December 2026 on the development machine, native release build, other work running: 6 to 7 ms for
  one step of a drag with 100 constraints in one group. Not measured in a browser.

### 5.6 Rounded and bevelled edges (built)

- The rules are in ../SPEC.md. `pc-sketch::corner` plans a corner cut; `pc-eval::rims` builds a prism with all its
  rounds and bevels at once, as sections stacked along its axis, without a boolean. The two end faces are triangulated
  separately, since they differ. Sections must keep their edges and stay nested, or the step has the fault `E_RIM`.
- A size that does not fit and a name that is gone are faults of evaluation, not of reading: the file opens, the step
  shows the reason, and steps that need it are marked as waiting.
- A new round or bevel goes on the last one of the same prism, before any boolean that uses it. For a pad used by a
  boolean the panel looks at the solids around the outline to see which ends are edges of the part, and whether the
  sketch lies on a face, which an opening or a foot needs. This is a sampling of points and only decides what is
  offered, never what is stored.
- New steps start at 2 mm, or the largest usual size below that which fits, and take the whole outlines that are free.

---

## 6. Data model

- In memory: `Document { name, version_needed, tolerance, parameters, features: Vec<Feature>, root,
  extra }`. `Feature { id, kind: FeatureKind, extra }`. `extra` holds unknown JSON fields so they
  survive a save (SHARED C3).
- `FeatureKind` covers v1 (`Box, Cylinder, Sphere, Extrude, Transform, Union, Subtract, Intersect`) and
  v2 (`Cone, Torus, MeshData, DatumPlane, Sketch, Pad, Pocket, Revolve, PatternLinear, PatternPolar,
  Mirror`). Numeric fields are `Num = Value(f64) | Expr(String)`.
- Loading: parse → check `format` and `version` (1 or 2; anything else is refused with the version
  named) → validate in list order with the seed's reject rules plus SHARED A5, A8, A9 → resolve
  expressions. Errors carry the feature id and a category (`unknown_type, bad_input, duplicate_id,
  bad_size, bad_segments, non_finite, bad_polygon, bad_expr, unsupported_version`).
- Saving: write the lowest version that represents the document (SHARED C2); deterministic layout
  (SHARED C5). Non-finite numbers cannot reach the writer because validation rejects them.
- Units: millimetres and degrees internally and on disk. Display units are a later preference.
- Tolerances: geometric welding 1e-9 mm scaled by bbox diagonal; conformance comparisons per SHARED
  A13; sketch residuals 1e-6.

---

## 7. UI and interaction

### Layout

- Wide screens (≥ 900 px): toolbar on top; feature tree on the left; viewport in the centre; properties
  on the right; status line at the bottom (document version to be written, triangle count, volume,
  rebuild time, first error).
- Narrow screens: viewport fills the screen; a bottom sheet with three tabs (Tree, Properties, Tools)
  that can be collapsed; touch targets at least 44 px.
- No modal dialogs for parameters. Selecting a feature shows its fields; changes apply immediately and
  are undoable.

### Viewport

| Action | Mouse | Touch |
|---|---|---|
| Orbit (turntable, Z stays up) | left-drag on empty space | one-finger drag |
| Pan | right-drag or shift + left-drag | two-finger drag |
| Zoom toward the pointer | wheel | pinch |
| Fit all | double-click on empty space, `F` | double-tap on empty space |
| Select feature | click on a face | tap |
| Standard views | toolbar: Front, Top, Right, Iso | same |

Orthographic projection by default, perspective as a toggle. A small axis triad shows orientation.
Selection highlights the faces of the feature that produced them and selects it in the tree.

### Feature tree

Linear list in evaluation order, with an icon per type, the id (renamable), and a state mark (ok, error,
blocked). Inputs are shown indented under the consuming feature as references. From M1: add menu, delete
(refused with an explanation if other features use it, with an option to delete dependants), drag to
reorder within what the "earlier only" rule allows, "set as root". A rollback bar (show the model as of
feature N) arrives in M3.

### Sketch mode (M2)

Entering a sketch turns the camera normal to its plane, dims the solid, and swaps the toolbar for
sketch tools: point, line (chained), rectangle, circle, arc (centre–start–end), construction toggle,
and constraints. Drawing snaps to existing points, to horizontal and vertical, and adds those
constraints automatically, unless the switch for it is off. On small screens the tools are one row that
scrolls sideways, hints are in a line under the drawing, and constraints and numbers are in a panel that
folds; what a finger has to hit is at least 40 points in size. Dragging any point re-solves live. A dimension is
edited by tapping its label. The status line shows degrees of freedom; fully constrained geometry
changes colour; conflicting constraints are listed by name and highlighted. Leaving sketch mode with an
open profile is allowed but shows a warning on the features that use it.

### Numbers on phones

egui's on-screen-keyboard support in mobile browsers is unreliable by its own documentation. Numeric
fields therefore open an in-app keypad drawn by egui (digits, sign, decimal point, and from M3 parameter
names and operators) on touch devices, and use normal text input with a hardware keyboard. Feature and
document names still need the system keyboard; that path is tested in M1 and, if unusable, replaced by
a DOM text field overlaid on the canvas.

### Other

Keyboard: `Ctrl+Z`/`Ctrl+Shift+Z`, `Ctrl+S` (download), `Ctrl+O`, `Delete`, `F`, `Esc`. Light and dark
theme following the browser. Errors are sentences that name the feature ("Pocket 'p2': sketch 'sk3' has
an open profile at line 'l7'"). English only; strings kept in one module for later translation.
Accessibility is limited by the canvas approach and is listed as a risk.

---

## 8. Import, export and performance targets

### Formats

| Format | Direction | Milestone | How |
|---|---|---|---|
| pocketcad JSON v1 | open, save | M0 | serde_json |
| pocketcad JSON v2 | open, save | M2 | serde_json |
| STL binary | export | M0 | hand-written: 80-byte header not starting with `solid`, u32 count, 50-byte records, computed normals, f32 |
| STL binary and ASCII | import → `mesh` feature | M1 | hand-written reader, vertex welding, closedness check; non-closed input is offered to the kernel's robust import, else refused with the count of open edges |
| 3MF | export | M1 | `zip` (deflate only) + hand-written XML, unit millimetre; fall back to the `threemf` crate (0BSD) if hand-writing proves fiddly |
| OBJ | export | M1 | hand-written |
| SVG | sketch import and export | M3 | `usvg` for import (paths flattened to lines and arcs where exact), hand-written export |
| DXF | sketch import and export (LINE, ARC, CIRCLE, LWPOLYLINE) | M3 | `dxf` 0.6.2 (MIT), wasm build to be confirmed |
| STEP | export, then import | M6 only | through the B-rep spike; no faceted STEP on the main line |
| FCStd, IGES, BREP | never | | |

### Performance targets

These are goals to test against, not measurements. None has been measured. Reference machine: this
development box, Chrome and Firefox, release build.

| Target | Value | From |
|---|---|---|
| Cold start to first frame, cached | ≤ 2 s | M0 |
| Each v1 fixture evaluates | ≤ 50 ms | M0 |
| Orbit frame time with 200,000 triangles on screen | ≤ 16.7 ms | M1 |
| Number edit to updated view, document ≤ 30 features and ≤ 50,000 triangles | ≤ 150 ms | M1 |
| Sketch drag re-solve, 100 constraints | ≤ 16 ms | M2 |
| UI stays responsive (frame ≤ 50 ms) during any rebuild; rebuild can be cancelled | yes | M4 |
| Rebuild after editing the last feature of a 100-feature document | ≤ 100 ms | M4 |
| Compressed download size | measured and recorded at M0; budget set by the owner after that | M0 |

No size figure for an eframe + manifold-rust wasm build was found in any source, so no number is
promised.

---

## 9. Test plan

### 9.1 Layers

1. **Native unit and property tests** (`cargo test --workspace`) cover everything below `pc-app`:
   validation, expressions, generators, measures, kernel adapter, evaluator, writers, solver. This is
   the main safety net and needs no browser.
2. **Conformance** (`cargo test -p pc-eval --test conformance`): every file in `fixtures/` is loaded,
   evaluated and compared with its `.expected.json` using the seed's rule (closed; volume and bbox
   within 1e-3 relative, with the SHARED A13 floor). Reject fixtures must fail with the expected
   category.
3. **Property tests** with proptest (dev-dependency): random valid documents never panic; results are
   closed; `V(A∪B) = V(A) + V(B) − V(A∩B)` within tolerance; `V(A−B) = V(A) − V(A∩B)`; rigid transforms
   preserve volume; save → load → save is byte-identical; STL written then read back has the same
   volume to f32 precision.
4. **Browser self-test**: the same conformance suite compiled into the wasm app and run inside Chrome
   and Firefox (§9.3). This is what proves the kernel behaves identically on wasm32.
5. **UI logic tests** with `egui_kittest` from M1 (tree operations, undo, property edits) natively.
6. **Manual checklist** per milestone for what automation cannot see: rendering looks right, touch
   gestures on a real phone, file dialogs.

Not used: `wasm-bindgen-test` (its runner is not installed and installs are out of scope for now);
golden-image comparison (driver-dependent; revisit in M5 with a tolerance).

### 9.2 Fixtures

Until shared fixtures exist, cad-rust carries its own v1 set, with expected values derived by hand from
formulas and written next to each file with the derivation in a comment field. Minimum set for M0:

| Fixture | Expected volume |
|---|---|
| box 10×20×30 | 6000 |
| cylinder r=5, h=10, segments=32 | ½·32·25·sin(11.25°)·10 |
| sphere r=10, segments=16 | SHARED A1 formula |
| extrude of an L-shaped polygon, given clockwise | area × h |
| transform: box rotated 90° about Z then translated | same volume; bbox swapped and shifted |
| transform with all three rotations non-zero on an asymmetric box | bbox from the eight rotated corners (fixes the rotation convention) |
| union of two overlapping boxes | sum − overlap |
| union of two boxes sharing a face | sum |
| subtract: box minus a through-prism | box − prism |
| subtract: pocket flush with the top face | box − pocket |
| intersect of two boxes | overlap |
| intersect with empty result | 0, no bbox |
| nested: subtract of union of transforms | computed by inclusion–exclusion |
| twelve reject cases | one per rule in the seed and SHARED A5, A8 |

### 9.3 Browser self-test procedure (no installs needed)

The app accepts `?selftest=1`. In that mode, before the UI starts, it runs the embedded fixtures and
writes a result block into a plain DOM element: one line per fixture and a final attribute
`data-selftest="pass"` or `"fail"`. It does not depend on WebGL, so it works in headless browsers
without a GPU.

- Serve: `trunk serve --release` from `cad-rust/web` (or any static server on `dist/`).
- Chrome: `google-chrome --headless=new --virtual-time-budget=30000 --dump-dom
  'http://127.0.0.1:8080/?selftest=1'` and search the output for `data-selftest="pass"`.
- Firefox: start `/snap/bin/geckodriver`, create a headless session over the WebDriver HTTP API with
  `curl`, navigate to the same URL, poll the element's attribute, delete the session. A shell script in
  `tests/browser/` does both and exits non-zero on failure.

Both command sequences are **(unverified)** until M0 runs them; if `--dump-dom` returns before the wasm
finishes, the Chrome side switches to the DevTools protocol over `--remote-debugging-port` driven by a
small script using the installed `node`.

### 9.4 Acceptance criteria per milestone

**M0**
1. `cargo test --workspace` passes natively, including all fixtures of §9.2.
2. `trunk build --release` succeeds with the pinned versions and without downloading tools (the cached
   wasm-bindgen 0.2.130 and wasm-opt are used).
3. Browser self-test reports pass in Chrome and in Firefox.
4. Manual: open each fixture by file picker; the model appears; orbit, pan, zoom work with a mouse;
   changing box `x` from 10 to 15 updates the view and the volume in the status line; saving downloads
   a JSON that, re-opened, is identical; a v1 document is saved as version 1.
5. Exported STL of the box fixture is exactly 684 bytes (84 + 50·12), and re-reading it natively gives
   volume 6000 within 1e-6 relative and a closed mesh after welding.
6. Each reject fixture shows its message in the UI with the feature id; the app does not panic (panics
   are routed to the page by `console_error_panic_hook` and count as failure).
7. Dependency licence listing (§10) regenerated from `cargo metadata` shows no GPL, LGPL or AGPL.
8. Recorded: compressed wasm size, cold-start time, per-fixture evaluation time in both browsers.

**M1**
1. All M0 criteria.
2. A scripted `egui_kittest` session builds the "box minus cylinder" model from an empty document using
   UI commands only, undoes to empty and redoes to the same document bytes.
3. Picking: native test casts rays at known faces of three fixtures and gets the right feature id.
4. STL import of our own exported fixtures yields `mesh` features with matching volume; an STL with a
   missing triangle is refused with an open-edge count.
5. 3MF export opens in a slicer chosen by the owner with correct size in millimetres (manual).
6. Autosave: reload the page and the document returns (manual, both browsers).
7. Touch: orbit, pan, pinch, tap-select, and numeric entry by keypad on one Android phone in Chrome and
   Firefox (manual).
8. Orbit and edit performance targets met on the reference machine.

**M2**
1. All earlier criteria; v1 documents still save as v1.
2. Solver gate decision recorded with its measurements.
3. Solver corpus (at least 40 sketches written for this project, not copied from GPL/LGPL projects):
   each converges from perturbed starts to residual ≤ 1e-6, reports the expected degrees of freedom,
   and flags the seeded redundant and conflicting constraints.
4. v2 fixtures with analytic expectations pass natively and in both browsers: rectangle pad; pad with a
   circular hole (volume by the SHARED B3 polygon); pocket through a pad; revolve of a rectangle to a
   ring; cone; torus.
5. Stored-coordinate rule: evaluating a v2 fixture with the solver compiled out gives the same result.
6. Manual: draw a rectangle with a circle, constrain fully (status shows 0 degrees of freedom), pad it,
   change one dimension, see the solid update.
7. Sketch drag target met.

**M3**
1. Expression tests: grammar, degrees trigonometry, error cases, ordering rule; a shared table of
   expression → value agreed with the other tracks if available.
2. Fixtures: parameter-driven box; pattern_linear and pattern_polar of a boss; mirror; sketch on the
   `end` face of a pad; sketch on a datum plane.
3. Face-reference stability: for five models, editing an upstream dimension keeps every face reference
   resolved; deleting the referenced face produces the specified error and no panic.
4. SVG and DXF: export a sketch, import it back, same profile area within 1e-9 relative.

**M4**
1. Rebuild runs in a worker; a deliberately heavy document (200 unions of spheres) keeps frames ≤ 50 ms
   and can be cancelled within 200 ms.
2. Cache test: editing the last feature of the 100-feature benchmark re-evaluates exactly one feature.
3. With the network disabled after first load, the app starts and works (manual, both browsers).
4. All performance targets of §8 met and recorded.

**M5**: measure results on fixtures match analytic distances and angles to 1e-9; section view of a
fixture shows the analytically expected cross-section area; thumbnails embedded as `x-thumbnail`.

**M6**: the exit criteria in §4.4, with a written go/no-go.

---

## 10. Licences

Project: `MIT OR Apache-2.0`. Policy: only MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, 0BSD, BSL-1.0,
Unicode licences; anything else needs the owner's decision. The app serves a "Licences" page generated
from the dependency tree, including the Apache-2.0 text and any NOTICE content.

Direct dependencies (versions and licences as read from crates.io on 2026-12-26):

| Crate | Version | Licence | Used from | Role |
|---|---|---|---|---|
| manifold-rust | 0.19.10 | Apache-2.0 | M0 | booleans |
| eframe, egui | 0.38.1 | MIT OR Apache-2.0 | M0 | UI and app shell |
| egui_glow | 0.38.1 | MIT OR Apache-2.0 | M0 | GL paint callback |
| glow | 0.17.x (as required by eframe 0.38.1) | MIT OR Apache-2.0 OR Zlib | M0 | WebGL2 calls |
| glam | 0.34.4 | MIT OR Apache-2.0 | M0 | maths |
| serde | 1.0.230 | MIT OR Apache-2.0 | M0 | serialisation |
| serde_json | 1.0.157 | MIT OR Apache-2.0 | M0 | JSON |
| earcutr | 0.5.0 | ISC | M0 | cap triangulation |
| wasm-bindgen | =0.2.130 | MIT OR Apache-2.0 | M0 | JS interop |
| web-sys, js-sys | =0.3.107 | MIT OR Apache-2.0 | M0 | browser APIs |
| console_error_panic_hook | 0.1.7 | Apache-2.0/MIT | M0 | panic reporting |
| log | 0.4.35 | MIT OR Apache-2.0 | M0 | logging |
| thiserror | 2.0.24 | MIT OR Apache-2.0 | M0 | error types |
| proptest (dev) | 1.12.0 | MIT OR Apache-2.0 | M0 | tests |
| egui_kittest (dev) | 0.38.1 | MIT OR Apache-2.0 | M1 | UI tests |
| zip | 9.10.1 | MIT | M1 | 3MF container |
| bvh (if needed) | 0.13.0 | MIT | M1 | picking acceleration |
| rfd (if adopted) | 0.18.0 | MIT | M1 | file dialogs |
| usvg | 0.51.0 | Apache-2.0 OR MIT | M3 | SVG import |
| dxf | 0.6.2 | MIT | M3 | DXF |
| criterion (dev) | 0.8.2 | Apache-2.0 OR MIT | M4 | benchmarks |
| monstertruck-* (spike only) | 0.4.3 | Apache-2.0 | M6 | B-rep experiment |

Known transitive dependencies of the kernel: clipper2-rust (BSL-1.0), dashu-int and dashu-ratio
(MIT OR Apache-2.0 for their newest releases; the 0.5.x releases actually resolved were not checked),
num-traits (MIT OR Apache-2.0), rustc-hash (Apache-2.0 OR MIT).

Tools (not linked into the app): trunk 0.22.3 (MIT/Apache-2.0), wasm-bindgen CLI 0.2.130, binaryen
wasm-opt version_131 (licence not looked up).

**Not verified:** the full transitive tree of eframe/egui and friends (fonts embedded by egui included).
It can only be listed once a lockfile exists. M0 criterion 7 generates the list with `cargo metadata`
(no extra tool). `cargo-deny` 0.22.3 would enforce the policy in CI but needs installing; that is the
owner's call.

---

## 11. Risks

| Risk | Likelihood | Effect | Response |
|---|---|---|---|
| manifold-rust misbehaves on wasm32 or on a case we need (flush faces) | medium | blocks M0/M1 | M0 runs the fixtures in both browsers first; `Auto`/robust engine as a second attempt; `Kernel` trait allows a swap; vendored source allows a local fix |
| manifold-rust is abandoned or changes licence | low–medium | long-term | exact pin, vendored copy, Apache-2.0 already granted for the pinned version |
| The pinned set (eframe 0.38.1 + wasm-bindgen 0.2.130 + manifold-rust) does not resolve or build | medium | delays M0 | allowed fallback: let trunk fetch the wasm-bindgen CLI that the lockfile needs (one download, owner's approval) |
| No 3D fillets disappoints users expecting FreeCAD parity | high | perception | say so plainly in the app; sketch corners and prism outlines are built; M6 spike |
| Faceted curves look or measure wrong | medium | quality | tolerance setting, smooth normals, volume shown with the tolerance stated |
| Face references break after edits (topological naming) | medium | M3 | tags derive from generating features, planar faces only, explicit error state; geometric fallback |
| egui on phones: text entry, small targets, no screen-reader support | high | usability, accessibility | in-app keypad, phone layout, DOM overlay for names; DOM-UI rewrite of the panels kept as a costed option |
| WebGL2 context loss on mobile | medium | blank viewport | rebuild GL resources from the cached mesh on context restore |
| Other tracks decide the shared format differently | high | rework in pc-doc | all format knowledge lives in one crate; v1 behaviour is frozen by fixtures; SHARED.md lists every assumption |
| Main-thread rebuild freezes the UI on large models before M4 | medium | usability | debounce, triangle budget warning, move the worker earlier if M1 measurements are bad |
| wasm download too large | unknown | load time | measure at M0; `opt-level="s"`, LTO, wasm-opt; trim egui features |
| Headless self-test commands do not behave as assumed | medium | test harness | DevTools-protocol script with the installed node as the alternative |
| Disk: `/home` is 95 % full and cargo's registry and `target/` live there by default | high | builds fail | set `CARGO_TARGET_DIR` under `/data`; consider moving `CARGO_HOME` |

---

## 12. Reuse by the phone apps through FFI (option, not a plan)

The crates below `pc-app` are plain Rust with no browser dependencies, and the kernel is pure Rust
without unsafe code, so in principle they compile for `aarch64-apple-ios` and `aarch64-linux-android`.

- **Shape of the interface**: one coarse call, `evaluate(document_json) → { measures, mesh buffers,
  errors }`, plus `validate`, `export_stl`, and from M2 `solve_sketch(sketch_json, drag)`. JSON in,
  flat buffers out. A narrow interface keeps the Swift and Kotlin sides thin and avoids sharing object
  graphs across the boundary.
- **Binding generators**: UniFFI 0.33.0 (MPL-2.0; used at build time, with generated code and a runtime
  crate linked in, so its licence needs a look) produces Swift and Kotlin bindings; alternatively a
  hand-written C ABI of five functions, used from Swift directly and from Kotlin through JNI.
- **What it would buy**: identical evaluation and identical solver on all platforms, so cross-app
  conformance becomes nearly automatic for those tracks.
- **What it costs**: Rust toolchains and targets in the phone builds (Xcode and NDK integration, an
  XCFramework and per-ABI `.so` files), larger app binaries, and the swift and kotlin tracks would no
  longer be independent implementations, which weakens the value of having four implementations check
  each other.
- **Not established**: that manifold-rust builds for the mobile targets (not attempted; no
  mobile target is installed here), binary size, UniFFI's exact licence obligations.
- **Suggested position**: keep the phone tracks native as planned; keep `pc-doc`, `pc-geom`, `pc-kernel`
  and `pc-eval` free of browser dependencies so the option stays open at no cost; revisit only if a
  phone track cannot find a workable boolean kernel in its own language.

---

## 13. Open questions for the owner

1. **Mesh kernel on the main line**: is "no 3D fillets and no STEP until an optional M6" acceptable for
   a FreeCAD-style app, or is a B-rep core a requirement from the start (which would mean accepting
   truck-family boolean limits)?
2. **Shared format**: the resolutions in SHARED.md A1–A13 (sphere tessellation above all) and the v2
   proposals need agreement across tracks. Who decides, and when?
3. May M0 use the network for crates.io downloads, and, if the pinned set fails to resolve, for one
   wasm-bindgen CLI download by trunk?
4. Where should cargo's `target/` and registry live, given `/home` is 95 % full?
5. Is `MIT OR Apache-2.0` the project licence for all tracks?
6. Is WebGL2-only acceptable until WebGPU reaches Firefox on Linux and Android?
7. Is English-only UI acceptable for the first milestones?
8. Which phones and browsers count for the manual touch tests?
9. May `cargo-deny`, `chromedriver` or Playwright be installed later for CI, or should the test harness
   stay with what is on the machine?
10. Should the app be hosted somewhere eventually (static hosting), or run only from a local server?
