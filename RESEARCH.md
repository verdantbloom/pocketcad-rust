# cad-rust: research findings

Researched 26 December 2026. Five research subagents ran in parallel (FreeCAD feature inventory; Rust
geometry kernels; Rust web rendering and UI; constraint solving and prior art; file formats, licences
and testing). The track lead then re-checked the claims the design rests on against primary sources.

Marking used below:

- **[V]** checked by the track lead against a primary source on 2026-12-26 (crates.io API, GitHub API,
  a file in the upstream repository, or the local machine).
- **[S]** reported by a subagent from a primary source it fetched; not re-checked by the lead.
- **[U]** unverified: background knowledge, inference, or a self-reported upstream claim. Do not rely
  on these without checking.

Nothing was built, installed or run. Every statement about "compiles to wasm32" is therefore [U] unless
the upstream itself ships a wasm build, in which case it says so.

Crate facts come from `https://crates.io/api/v1/crates/<name>` (and `/<name>/<version>/dependencies`).
Version = newest stable; date = publish date of that version.

---

## 1. Local machine [V]

| Item | Finding |
|---|---|
| rustc / cargo | 1.100.1 (2026-11-25) / 1.100.1 |
| Installed targets | wasm32-unknown-unknown, x86_64-unknown-linux-gnu, x86_64-unknown-linux-musl |
| trunk | 0.22.3 |
| trunk tool cache `~/.cache/trunk/` | `wasm-bindgen-0.2.130/wasm-bindgen` (one binary, no `wasm-bindgen-test-runner`), `wasm-opt-version_131/bin` |
| wasm-pack, wasm-bindgen CLI on PATH | missing |
| Browsers | `/usr/bin/google-chrome`, `/usr/bin/firefox` |
| WebDriver | `/snap/bin/geckodriver` present; `chromedriver` missing |
| node / npx | present under `the local tools folder`; Playwright not checked |
| Cargo registry cache | holds `wasm-bindgen-0.2.130`, `js-sys-0.3.107`, `glow-0.17.0` among ~2150 crates; eframe/egui/manifold-rust not seen in the sample listed |

Consequence: pinning `wasm-bindgen = "=0.2.130"` lets trunk reuse the cached CLI with no download.
`web-sys 0.3.107` and `js-sys 0.3.107` are the releases that require exactly `wasm-bindgen =0.2.130`
(`web-sys 0.3.108` requires `=0.2.131`) [V]. `wasm-bindgen 0.2.130` was published 2026-10-30 and is not
yanked [V]. eframe 0.38.1 requires `wasm-bindgen ^0.2.126`, `web-sys ^0.3.103`, so 0.2.130 satisfies
it [V]. Crates not in the cargo cache still need network on first build.

---

## 2. Geometry kernels

### 2.1 Summary table

| Candidate | Version (date) | Licence | Kind | Notes |
|---|---|---|---|---|
| manifold-rust | 0.19.10 (2026-12-20), MSRV 1.77 [V] | Apache-2.0 [V] | mesh booleans, pure Rust | chosen primary |
| truck-modeling / -topology / -polymesh | 0.6.0 (2024-09-20) [V] | Apache-2.0 [V] | B-rep | last crates.io release 15 months old |
| truck-shapeops | 0.4.0 (2024-09-20) [V] | Apache-2.0 [V] | B-rep booleans | `and`, `or` only |
| truck-meshalgo | 0.4.0 (2024-09-20) [V] | Apache-2.0 [V] | tessellation | |
| truck-stepio | 0.3.0 (2024-09-20) [V] | Apache-2.0 [V] | STEP in/out | coverage [U] |
| monstertruck (+ -solid, -fillet, -meshing, -modeling, -io, -wasm) | 0.4.3 (2026-11-23) [V] | Apache-2.0 [V] | B-rep, fork of truck | candidate for the later B-rep spike |
| manifold3d | 0.5.1 (2026-12-12) [S] | Apache-2.0 [S] | wraps C++ Manifold | rejected: C++ on wasm32-unknown-unknown [U] |
| manifold-rs | 0.7.0 (2026-02-24) [S] | MIT OR Apache-2.0 [S] | wraps C++ Manifold [U] | rejected, same reason |
| `manifold` (plain name) | 0.1.0 (2022-08-19) [V] | MIT [V] | unrelated (`farshed/manifold`) | what it does was not read [U] |
| csgrs | 0.20.1 (2025-07-24) [S] | MIT [S] | BSP CSG | rejected: BSP precision concerns [U] |
| boolmesh | 0.2.3 (2026-11-25), MSRV 1.88 [S] | MPL-2.0 [S] | mesh booleans | rejected: young, weak copyleft |
| opencascade (opencascade-rs) | 0.3.0 (2026-08-24) [S] | LGPL-2.1 [S] | C++ OCCT bindings | rejected: LGPL, C++ on wasm32-unknown-unknown [U] |
| fornjot | repository archived, "This project has been shut down" [S] | not determined | own B-rep | rejected: dead |
| vcad | 0.10.0 on crates.io, MIT per crates.io; repo `ecto/vcad` Apache-2.0 per GitHub [S] | see left | Rust/WASM B-rep | not evaluated in depth [U] |

### 2.2 manifold-rust

Sources: https://github.com/larsbrubaker/manifold-rust (README, `Cargo.toml`, `src/lib.rs`,
`src/manifold.rs`, `src/constructors.rs`, `src/cross_section.rs`, `src/types.rs`),
https://crates.io/api/v1/crates/manifold-rust, GitHub API.

- Crate `manifold-rust` 0.19.10, Apache-2.0, MSRV 1.77, first published 2026-07-05, repository created
  2026-03-29, last push 2026-12-26, 44 stars, 0 open issues, not a fork, not archived [V].
- Contributors: larsbrubaker 361 commits, five others with 1 to 3 each [V]. Effectively one maintainer;
  README names MatterHackers as sponsor [V].
- Download count 412,332 total, 409,936 "recent" [V]. That is high for a 44-star repository; the cause
  is unknown, so it is not evidence of adoption [U].
- README: "pure-Rust port of Manifold (Emmett Lalish's C++ geometry kernel, v3.5.4)"; "Port: complete.
  All 18 phases ... every C++ test is ported or covered, and the suite passes" [V that the README says
  so; the claim itself is self-reported, U].
- `src/lib.rs` has `#![forbid(unsafe_code)]` [V].
- Runtime dependencies of 0.19.10: `clipper2-rust ^2.0.0`, `dashu-int ^0.5.1`, `dashu-ratio ^0.5.1`,
  `num-traits ^0.2`, `rustc-hash ^2.1`, optional `rayon ^1.10` [V]. Licences of the newest releases:
  clipper2-rust 2.0.4 BSL-1.0, dashu-int 0.6.4 and dashu-ratio 0.6.2 MIT OR Apache-2.0, num-traits
  0.2.19 MIT OR Apache-2.0, rustc-hash 2.1.5 Apache-2.0 OR MIT [V]. The licences of the exact 0.5.x
  dashu releases that manifold-rust resolves to were not looked up [U].
- API confirmed in source [V]: `Manifold::cube(Vec3, center)`, `Manifold::sphere(radius, segments)`
  (README quickstart); `constructors::extrude(&Polygons, height, n_divisions, twist_degrees,
  scale_top)`, `constructors::revolve(&Polygons, circular_segments, revolve_degrees)` (revolves about
  the Y axis, which becomes Z), `constructors::cylinder(height, radius_low, radius_high,
  circular_segments, center)`; on `Manifold`: `volume`, `surface_area`, `bounding_box`, `genus`,
  `status`, `translate`, `rotate(x_degrees, y_degrees, z_degrees)`, `scale`, `transform(&Mat3x4)`,
  `mirror`, `slice`, `project`, `compose`, `decompose`, `ray_cast`, `original_id`, `as_original`,
  `simplify`, `set_tolerance`; `difference`, `difference_with_engine`, `get_mesh_gl`,
  `from_mesh_gl_robust` (README). `MeshGL`, `MeshGL64` and a generic `MeshGLP` exist (`lib.rs` docs).
  `types.rs` has `TriRef::same_face` and `face_id` fields, so per-face provenance exists in some form.
- Not read: the exact `MeshGL` field names for face provenance after a boolean, the vertex placement
  used by `sphere` and `cylinder`, and the rotation order of `Manifold::rotate` [U]. The spec does not
  depend on any of the three (see SPEC §5.3).
- 2D: `CrossSection` with `circle`, `square`, `area`, `bounds`, `translate`, `rotate`, `scale`,
  `mirror`; the file header says Clipper2-backed "booleans, decompose, simplify, offset, warp" [V];
  the offset function signature was not read [U].
- WASM: README "Known limits": "The WASM build is single-threaded; the `parallel` feature is
  native-only" [V]. A live browser demo is linked (https://larsbrubaker.github.io/manifold-rust/); the
  demo is built with `bun run build:wasm` in `demo/` [V]. The lead did not open the demo or build the
  crate for wasm32 [U].
- Two boolean engines: the "exact" engine (the C++ algorithm) and an original "robust" engine on exact
  rational arithmetic; `BooleanEngine::Auto` picks between them; the default stays `Exact` [V].
- Self-reported numbers (README, not reproduced, machine not stated) [U]: sphere-minus-sphere at 2 M
  input triangles 2.57 s in Rust against 2.61 s in sequential C++; 7,999-sphere grid union 14.5 s
  against 13.5 s; robust engine swept over about 10k Thingi10K meshes with 0 `NotClosed` failures.
- Has a C FFI (`ffi/manifold_rs.h`) and .NET bindings [V]; relevant to the phone-reuse question.
- Formal verification of half-edge topology invariants with Verus is described in the README; it
  explicitly does not cover boolean correctness or floating point [V].

### 2.3 truck

Sources: https://github.com/ricosjp/truck, `truck-shapeops/src/lib.rs`, `truck-modeling/src/builder.rs`,
crates.io, GitHub API.

- Repository Apache-2.0, 1,730 stars, 55 open issues, last push 2026-12-24 [V]. All published crates
  date from 2024-09-20 [V].
- `truck-shapeops/src/lib.rs` on master, verbatim: "Boolean operations are currently supported only for
  shapes where faces intersect transversally. Cases where faces are tangent to each other are not yet
  supported. Furthermore, performance optimization using BSP ... remains a future task." and "Fillets
  can be applied to a single edge whose end vertices are each adjacent to exactly three faces.
  Continuous edges are currently unsupported." Exports: `and`, `or`, `ShapeOpsCurve`,
  `ShapeOpsSurface`, healing types, `pub mod fillet` [V]. No `difference` export [V].
- The `fillet` module is on master only; the 0.4.0 crate predates it [S].
- Builders in `truck-modeling`: `vertex`, `line`, `circle_arc`, `bezier`, `homotopy`,
  `try_attach_plane`, `translated`, `rotated`, `scaled`, `transformed`, `tsweep`, `rsweep`, `cone` [S].
- Workspace members include truck-js (wasm-bindgen wrapper, not on crates.io) [S].
- Issue tracker items reported by the subagent [S]: #135 boolean panic and hang fixed on master only,
  #114 coincident geometry, #68 slow booleans, #91 STEP-imported curves unusable in booleans,
  #53 chamfer/fillet request open.
- Which math crate truck uses was not confirmed [U].

### 2.4 monstertruck (origin and maturity)

Sources: https://github.com/virtualritz/monstertruck (README, `monstertruck-solid/src/lib.rs`,
`monstertruck-fillet/README.md`), crates.io, GitHub API.

- GitHub marks it a fork of `ricosjp/truck` [V]. Apache-2.0 [V]. 46 stars, 8 open issues, last push and
  last commit 2026-11-23 [V]. Contributor counts: ytanimura 2,453 (inherited truck history),
  virtualritz 189, others 1 to 5 [V]. So the fork-specific work is about 189 commits by one person.
- First crates.io publish 2026-03-03; `monstertruck-fillet` first published 2026-08-05 [V].
- Downloads: `monstertruck` 2,813, `-solid` 3,065, `-fillet` 1,682, `-wasm` 254 [V]. Very low use.
- README: "a fortified, feature-expanded fork of the original truck"; forked because "Getting PRs
  accepted upstream was proving to be a challenge" [V].
- Booleans: `solid::and` / `or` / `difference` / `symmetric_difference` return
  `Result<Solid, ShapeOpsError>` [V]. The README states they reverted an upstream boolean rewrite and
  "keep the upstream-derived single-ray algorithm" [V]; so truck's transversal-only limitation very
  probably still applies [U]. Boolean calls take a tolerance argument (`or(&a, &b, 0.05)` in the doc
  example) [V].
- Fillet: README claims "Fillet engine rewrite: per-edge radii, variable-radius open wires,
  multi-chain + chamfer"; `monstertruck-fillet` README: "single-edge fillets, fillets with side face
  updates, and fillets along open or closed wire chains" [V that it is claimed; robustness U].
- STEP: `monstertruck-io` reads and writes STEP through `step-p21` 0.1.1 (Apache-2.0, their fork of
  ruststep) [V]. IGES is a placeholder that returns `Unimplemented` [V].
- WASM: a `monstertruck-wasm` crate exists; `monstertruck-solid` lists `getrandom` under
  `cfg(target_arch = "wasm32")` [V]. Not built by anyone on this project [U].
- README says tests: "59/59 monstertruck-solid tests green under --features step-test" [V claim, U fact].
- Workspace uses wgpu 29 for its own renderer crates [V]; irrelevant if only the kernel crates are used.

### 2.5 2D helpers [S unless marked]

| Crate | Version (date) | Licence | Use |
|---|---|---|---|
| i_overlay | 9.5.0 (2026-12-24), MSRV 1.88 [V] | MIT OR Apache-2.0 [V] | polygon booleans, offsets (alternative to clipper2-rust) |
| clipper2-rust | 2.0.4 (2026-12-17), MSRV 1.77 [V] | BSL-1.0 [V] | already a manifold-rust dependency |
| earcutr | 0.5.0 (2025-05-29) [V] | ISC [V] | polygon triangulation |
| lyon_tessellation | 1.0.23 (2026-10-20) [V] | MIT OR Apache-2.0 [V] | path tessellation |
| kurbo | 0.13.2 (2026-12-17) [V] | Apache-2.0 OR MIT [V] | curve maths |
| robust | 1.2.0 (2025-05-10) [V] | MIT OR Apache-2.0 [V] | Shewchuk predicates |
| spade | 2.15.1 | not fetched [U] | Delaunay |

---

## 3. Rendering, UI, build

### 3.1 Crates

| Crate | Version (date) | Licence | Note |
|---|---|---|---|
| egui, eframe, egui_glow, egui-wgpu, egui_extras, egui_kittest | 0.38.1 (2026-12-15), MSRV 1.95 [V] | MIT OR Apache-2.0 [V] | |
| glow | 0.18.0 newest (2026-07-09) [V]; eframe 0.38.1 requires `glow ^0.17.0` [V] | MIT OR Apache-2.0 OR Zlib [V] | use 0.17.x |
| wgpu | 31.0.1 newest (2026-12-05) [V]; eframe/egui-wgpu 0.38.1 require `wgpu ^30.0`, newest 30.x is 30.0.2 (2026-11-12) [V] | MIT OR Apache-2.0 [V] | subagent's "wgpu 31" recommendation was wrong for eframe 0.38.1 |
| glam | 0.34.4 (2026-12-21), MSRV 1.85 [V] | MIT OR Apache-2.0 [V] | |
| nalgebra | 0.35.0 (2026-05-24), MSRV 1.89 [V] | Apache-2.0 [V] | |
| trunk | 0.22.3 (2026-12-21), MSRV 1.96.1 [V] | MIT/Apache-2.0 [V] | |
| wasm-bindgen | 0.2.131 newest (2026-12-24); 0.2.130 (2026-10-30) [V] | MIT OR Apache-2.0 [V] | |
| web-sys, js-sys | 0.3.108 newest; 0.3.107 pairs with wasm-bindgen 0.2.130 [V] | MIT OR Apache-2.0 [V] | |
| wasm-bindgen-futures | 0.4.81 (2026-12-24) [V] | MIT OR Apache-2.0 [V] | version pairing with 0.2.130 not looked up [U] |
| rfd | 0.18.0 (2026-11-07), MSRV 1.92 [V] | MIT [V] | has wasm deps (js-sys, web-sys, wasm-bindgen-futures) [V] |
| bvh | 0.13.0 (2026-10-12), MSRV 1.90 [V] | MIT [V] | depends on nalgebra ^0.35 [V] |
| gloo-storage | 0.4.1 (2026-11-15) [V] | MIT OR Apache-2.0 [V] | |
| console_error_panic_hook | 0.1.7 (2021-10-11) [V] | Apache-2.0/MIT [V] | |
| three-d | 0.19.0 (2026-04-17) [S] | MIT [S] | rejected |
| bevy | 0.20.1 (2026-10-28) [S] | MIT OR Apache-2.0 [S] | rejected |
| rend3 | 0.3.0 (2022-02-12) [S] | MIT OR Apache-2.0 OR Zlib [S] | stale |
| leptos | 0.8.23 (2026-10-31) [S] | MIT [S] | DOM alternative |
| dioxus 0.7.10, yew 0.23.0, sycamore 0.9.4 | [S] | MIT or MIT OR Apache-2.0 [S] | DOM alternatives |
| slint | 1.19.1 (2026-11-24) [S] | GPL-3.0-only OR Slint Royalty-free-2.0 OR Slint Software-3.0 [S] | rejected on licence |
| iced | 0.14.0 (2025-12-07) [S] | MIT [S] | web status [U] |

### 3.2 Findings

- eframe on the web uses "WebGPU (when available) or WebGL2" with the wgpu backend, or WebGL2 through
  glow; its README lists web limitations including a faked mobile on-screen keyboard that "doesn't
  always work" [S: https://github.com/emilk/egui/tree/main/crates/eframe].
- WebGPU availability, from MDN browser-compat-data `api/GPU.json` [V]:
  Chrome desktop 113 on ChromeOS/macOS/Windows; Linux from 144 and "Intel Gen12+ GPUs only";
  Chrome Android 121; Firefox 141 partial (Windows; macOS on Apple silicon from 145/147; "Does not
  support Linux"); Firefox Android not supported; Safari 26.
  Source: https://raw.githubusercontent.com/mdn/browser-compat-data/main/api/GPU.json
  Consequence: on this Linux machine and on Firefox Android, WebGL2 is the path that will run.
- File System Access API (`showOpenFilePicker`): Chrome 86, Chrome Android 132, Firefox no, Safari
  no [S: MDN BCD `api/Window.json`]. Whether rfd uses it on the web is [U].
- trunk downloads wasm-bindgen and wasm-opt from GitHub releases and caches them; the wasm-bindgen
  version is taken from `Cargo.lock` when present [S: trunk `src/tools.rs`, `Trunk.toml`]. `[build]
  offline`, `[serve] headers`, `[tools] wasm_bindgen` exist [S].
- `wasm-bindgen-test` 0.3.81 needs `wasm-bindgen-test-runner`, which ships with the wasm-bindgen CLI
  [S]. The local trunk cache holds only the `wasm-bindgen` binary [V], so wasm-bindgen-test is not
  usable here without an install.
- wasm-bindgen-rayon 1.3.0 (Apache-2.0) needs SharedArrayBuffer, cross-origin isolation headers, a
  nightly toolchain and `build-std` [S]. Rejected.
- gloo-worker 0.7.0 exists for Web Workers; licence and trunk integration not fetched [U].
- No wasm binary sizes were found in any source for any option [U]. No size is quoted in the spec.
- egui multi-touch gesture API, accessibility on the web, and the `egui_glow` paint-callback API
  details were not read [U].
- Headless Chrome/Firefox WebGL behaviour (software rendering flags) not checked [U].

---

## 4. Constraint solving

| Option | Version (date) | Licence | Finding |
|---|---|---|---|
| ezpz (KittyCAD/Zoo) | 0.2.29 (2026-08-05) [V] | MIT [V] | repo pushed 2026-12-25, 61 stars, 20 open issues [V]; first published 2024-11-15 [V] |
| slvs (SolveSpace bindings) | 0.6.0 (2023-06-20) [S] | GPL-3.0 [S] | compiles the C++ library via cc/bindgen [S]; rejected |
| @salusoft89/planegcs | repo LGPL-2.1 [S] | LGPL-2.1 | FreeCAD's solver as a separate wasm+JS module [S]; rejected |
| sketch-solver (neoscad) | 0.1.0 (2026-10-07) [S] | MIT OR Apache-2.0 [S] | 0 stars, unproven |
| liquid-cad | not on crates.io [S] | Apache-2.0 [S] | README lists solver stability as needing help [S] |
| levenberg-marquardt | 0.15.0 (2025-08-03) [V] | MIT [V] | dense, nalgebra-based |
| faer | 0.24.4 (2026-06-24), MSRV 1.84 [V] | MIT [V] | repo on Codeberg |
| argmin | 0.11.0 [S] | MIT OR Apache-2.0 [S] | general optimiser |

ezpz details:

- Dependencies of 0.2.29: `faer ^0.24.0`, `indexmap`, `libm`, `thiserror`, `winnow`, `mutants`;
  dev: criterion, proptest [V].
- README: three crates; `ezpz-wasm` is "intended for the ezpz maintainers to check if ezpz compiles and
  works in WebAssembly"; "Users should probably integrate ezpz into your web projects directly" [V].
- Constraint enum members read from `ezpz/src/constraints.rs` (list starts mid-enum, earlier members not
  captured) [V]: LineTangentToCircle, CircleTangentToCircle, Distance, DistanceVar, VerticalDistance,
  HorizontalDistance, Vertical, Horizontal, LinesAtAngle, Fixed, ScalarEqual, PointsCoincident,
  CircleRadius, LinesEqualLength, ArcRadius, Arc, Midpoint, PointLineDistance,
  VerticalPointLineDistance, HorizontalPointLineDistance, Symmetric, PointArcCoincident, ArcLength,
  ArcAngle, PointsAtAngle. Parallel and perpendicular are presumably `LinesAtAngle` kinds [U].
  Point-on-circle, equal radius and arc-tangent-to-line were not seen in the part read [U].
- Algorithm per subagent reading of `solver/newton.rs`: Levenberg-Marquardt with adaptive damping,
  sparse linear algebra through faer, Tikhonov regularisation toward initial guesses; separate
  `find_dof.rs` [S].
- README CLI example: "Problem size: 2000 rows, 2000 vars ... Solved in 2943μs" [V that it is printed in
  the README; it is an upstream example, machine not stated, native not wasm, U as a benchmark].
- Whether ezpz reports which constraints conflict or are redundant was not established [U].

FreeCAD planegcs: `GCS.h` has an `Algorithm` enum with BFGS, LevenbergMarquardt, DogLeg (DogLeg
default) and header `SPDX-License-Identifier: LGPL-2.1-or-later` [S:
https://raw.githubusercontent.com/FreeCAD/FreeCAD/main/src/Mod/Sketcher/App/planegcs/GCS.h].

SolveSpace algorithm description (Newton on symbolic equations, rank test for redundancy) is from
memory, not re-read [U].

---

## 5. FreeCAD feature inventory

Sources: https://wiki.freecad.org/Workbenches, /PartDesign_Workbench, /Sketcher_Workbench,
/Topological_naming_problem, /File_Format_FCStd, /Release_notes_1.0, /Import_Export,
/Part_and_PartDesign, /Creating_a_simple_part_with_PartDesign. All [S].

- Workbenches include Assembly (new in 1.0), BIM, CAM (was Path), Draft, FEM, Mesh, OpenSCAD, Part,
  PartDesign, Sketcher, Spreadsheet, Surface, TechDraw and others.
- PartDesign: a Body holds cumulative features, mostly additive or subtractive and built on sketches;
  Pad adds, Pocket subtracts; primitives can be additive or subtractive features.
- The remaining PartDesign tool list (Revolution, Groove, Loft, Pipe, Fillet, Chamfer, Draft, Thickness,
  Hole, patterns, Mirror, datums) and expression/spreadsheet behaviour were not confirmed on a fetched
  page [U].
- Sketcher geometry: line, polyline, arc, circle, ellipse and conic arcs, B-spline, point, rectangle,
  polygons, slot, fillet, chamfer; construction toggle. Constraints: Coincident, Horizontal, Vertical,
  Parallel, Perpendicular, Tangent, Equal, Symmetric, PointOnObject, Block, Lock, Snell's law, Distance,
  DistanceX, DistanceY, Radius, Diameter, Angle; driving/reference toggle.
- Topological naming: internal face/edge names change after modelling operations and break dependent
  features; FreeCAD 1.0 (2024-11-18) integrated a mitigation and its release notes say the problem is
  "not completely solved".
- FCStd: zip with `Document.xml`, `GuiDocument.xml`, shapes as OpenCASCADE `.brp` files, optional
  thumbnail. Parametric import would require mapping FreeCAD object types and an OCCT BREP reader.
- Import/Export table: STEP, STL ("mostly used for 3D printing"), 3MF, OBJ, IGES ("older"), BREP.
  DXF and SVG rows were not confirmed [U].
- Licences: FreeCAD LICENSE is LGPL v2.1 text, headers `LGPL-2.1-or-later`; OpenCASCADE is "LGPL 2.1
  with an additional exception" (https://dev.opencascade.org/resources/licensing).
- No user survey or usage statistics were found. The priority ranking in SPEC §2 is reasoning from the
  documented beginner workflow, not data [U].
- Comparisons with Onshape, Fusion 360, Tinkercad, SolveSpace and OpenSCAD were not researched [U].

---

## 6. Prior art

All from GitHub API fields (licence, archived, pushed_at) read by a subagent [S] unless marked.

| Project | Licence | Stack | Status | Lesson |
|---|---|---|---|---|
| CADmium (CADmium-Co/CADmium) | Elastic License 2.0 per README; GitHub shows no SPDX id | Rust + truck, wasm, web UI | archived, last push 2025-09-05 | a truck-based browser CAD did not survive; keep the core UI-agnostic |
| Fornjot | not determined | Rust, own B-rep | archived, README says shut down | do not write a B-rep kernel |
| Zoo modeling-app | MIT | TS UI + Rust `kcl-lib` wasm | active | solver, language and wasm lib are separate crates |
| Chili3D | AGPL-3.0 | TS + OCCT wasm | active | strongest browser CAD is AGPL; cannot borrow code |
| JSCAD | MIT | JS CSG | active | |
| CascadeStudio | MIT | OCCT wasm | pushed 2026-10 | |
| bitbybit | MIT | TS, OCCT/JSCAD/Manifold wasm | active | |
| SolveSpace | GPL-3.0 | C++ | active (pushed 2026-12-23) | web build not checked [U] |
| Dune3D | GPL-3.0 | C++/GTK, OCCT | active | |
| Graphite | Apache-2.0 | Rust core in wasm + web frontend | very active | Rust core + thin frontend scales |
| Rerun | Apache-2.0 | Rust, egui, wasm viewer | active | large egui-on-wasm apps exist |
| liquid-cad | Apache-2.0 | Rust, egui, 2D constraints | last push 2025-01-24 | solver stability is where small projects stall |

Not checked: Replicad, opencascade.js, ImplicitCAD, build123d, ruststep status beyond its README [U].
The search for Rust CAD kernels new in 2025-2026 was not exhaustive [U].

---

## 7. File formats and their crates

| Crate | Version (date) | Licence | Note |
|---|---|---|---|
| serde | 1.0.230 (2026-12-08) [V] | MIT OR Apache-2.0 [V] | |
| serde_json | 1.0.157 (2026-12-07) [V] | MIT OR Apache-2.0 [V] | |
| schemars | 1.2.3 (2026-10-12) [V] | MIT [V] | JSON Schema generation |
| jsonschema | 0.67.0 (2026-12-20) [S] | MIT [S] | validation (tests only) |
| serde_jcs | 1.0.0 (2026-12-17) [V] | MIT OR Apache-2.0 [V] | RFC 8785; maturity [U] |
| stl_io | 0.11.1 (2026-12-03) [V] | MIT [V] | not needed; STL is written by hand |
| threemf | 0.8.1 (2026-10-20) [V] | 0BSD [V] | repo hannobraun/3mf-rs |
| lib3mf | 0.1.7 (2026-10-23) [S] | MIT [S] | |
| zip | 9.10.1 (2026-12-22), MSRV 1.89 [V] | MIT [V] | wasm build depends on features [U] |
| quick-xml | 0.43.0 (2026-12-20) [V] | MIT [V] | |
| dxf | 0.6.2 (2026-10-03) [V] | MIT [V] | wasm [U] |
| usvg | 0.51.0 (2026-12-07) [V] | Apache-2.0 OR MIT [V] | |
| gltf | 1.4.1 (2024-05-10) [S] | MIT OR Apache-2.0 [S] | mainly an importer; export [U] |
| ruststep | 0.4.0 (2024-09-20) [S] | Apache-2.0 [S] | README: "experimental stage. DO NOT USE FOR PRODUCT" [S] |
| step-p21 | 0.1.1 (2026-08-18) [V] | Apache-2.0 [V] | monstertruck's ruststep fork |

Format facts, all background knowledge not fetched this session [U]:

- Binary STL: 80-byte header, little-endian u32 triangle count, 50-byte records (12 f32: normal, v1, v2,
  v3; then a u16 attribute count); file size is 84 + 50n; the header must not start with `solid`;
  units undefined; no shared vertices.
- 3MF: OPC zip, `3D/3dmodel.model` XML, `unit` attribute defaulting to millimetre, indexed vertices and
  triangles, counter-clockwise outside. Spec: https://github.com/3MFConsortium/spec_core
- glTF 2.0 uses metres and Y up.
- STEP B-rep export needs MANIFOLD_SOLID_BREP, CLOSED_SHELL, ADVANCED_FACE and the product/context
  boilerplate; a faceted STEP from a mesh imports elsewhere as one face per triangle. Whether FreeCAD
  accepts faceted STEP was not tested.
- serde_json writes non-finite floats as `null`; JSON itself cannot represent them.

---

## 8. Licences [U unless marked]

- MIT, BSD, ISC, Zlib, 0BSD, BSL-1.0 and Apache-2.0 can be statically linked into one binary. Apache-2.0
  §4 requires passing on the licence text, keeping notices, and including NOTICE content where the
  upstream has a NOTICE file (https://www.apache.org/licenses/LICENSE-2.0, not re-fetched).
- MPL-2.0 is file-level copyleft; linking is allowed, changes to MPL files must be published.
- LGPL static linking requires that the user can relink against a modified library; awkward for a wasm
  bundle. GPL and AGPL would make the whole app GPL or AGPL.
- cargo-deny 0.22.3 and cargo-about 0.9.3 are both MIT OR Apache-2.0 [V]; cargo-deny has MSRV 1.95 [V].
- Rust convention for project licences is `MIT OR Apache-2.0`.
- This is not legal advice; nobody on this project is a lawyer.

---

## 9. Testing practice

| Crate | Version (date) | Licence |
|---|---|---|
| proptest | 1.12.0 (2026-10-10), MSRV 1.88 [V] | MIT OR Apache-2.0 [V] |
| insta | 1.49.0 (2026-10-03) [V] | Apache-2.0 [V] |
| criterion | 0.8.2 (2026-02-04), MSRV 1.86 [V] | Apache-2.0 OR MIT [V] |
| cargo-fuzz | 0.13.2 [S] | MIT OR Apache-2.0 [S] |
| wasm-bindgen-test | 0.3.81 (2026-12-24) [V] | MIT OR Apache-2.0 [V] |

- Signed volume by summing v0·(v1×v2)/6 over triangles; closedness by directed-edge matching; Euler
  characteristic V−E+F=2 for genus 0 [standard, U as to source].
- The lead verified numerically (Python, 2026-12-26) that the closed-form volume proposed for a UV
  sphere in SHARED.md matches the signed-tetrahedra volume of the generated mesh to 1e-13 for
  segments 3, 4, 5, 8, 16, 33, and that those meshes are closed [V].
- How truck, Manifold, OCCT or CGAL test themselves was not read [U].

---

## 10. Phone reuse through FFI (option only)

- uniffi 0.33.0 (2026-11-25), MPL-2.0, repository mozilla/uniffi-rs [V]. It generates Swift and Kotlin
  bindings for a Rust library [U: capability from memory, not re-read].
- cargo-ndk 4.1.2 (2025-08-09), Apache-2.0 OR MIT [V].
- manifold-rust already exposes a C ABI and is `forbid(unsafe_code)` pure Rust [V], so it has no C++
  toolchain requirement on iOS or Android [U that it builds for those targets; not attempted].
- Rust targets `aarch64-apple-ios`, `aarch64-linux-android` exist in rustup; none is installed here [V
  for "not installed"].

---

## 11. Corrections made to subagent reports

- "wgpu 31.0.1" as the renderer version: eframe 0.38.1 pins `wgpu ^30.0`; newest matching is 30.0.2.
- "glow 0.18.0": eframe 0.38.1 pins `glow ^0.17.0`.
- monstertruck fork status and commit activity were rate-limited for the subagent; the lead read them
  through an authenticated GitHub API call (fork of ricosjp/truck, last commit 2026-11-23).
- The subagent could not say whether trunk's cache includes the test runner; it does not.
