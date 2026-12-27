> **Superseded.** This is the track's original proposal, kept for the record.
> The settled format is [../SPEC.md](https://github.com/verdantbloom/pocketcad/blob/main/SPEC.md).

# cad-rust: what this track needs from the shared document format

For reconciliation across tracks. The seed is `pocketcad/SPEC.md` ("v1").
This file lists (A) gaps in the seed that block conformance today, (B) the extension this track
proposes ("v2"), (C) rules that keep v1 documents opening everywhere, (D) what this track does not need.

Nothing here changes how a valid v1 document evaluates.

---

## A. Gaps in the v1 seed

Each of these lets two correct apps disagree by more than the 1e-3 tolerance, or leaves a fixture
author without an expected value. Proposed resolutions are the ones cad-rust implements.

| # | Gap | Proposed resolution |
|---|---|---|
| A1 | **Sphere tessellation is undefined.** `segments` is given but not what it divides. | UV sphere. `n = segments` meridians, `m = ceil(segments / 2)` bands. Poles at (0,0,±r). Ring j (1 ≤ j ≤ m−1) at polar angle 180·j/m; vertex k of a ring at azimuth 360·k/n. 2n(m−1) triangles. Expected volume: `(n/6)·sin(360°/n)·Σ_{j=0}^{m−1} h_j·(ρ_j² + ρ_j·ρ_{j+1} + ρ_{j+1}²)` with `ρ_j = r·sin(180°·j/m)`, `h_j = r·(cos(180°·j/m) − cos(180°·(j+1)/m))`. Checked numerically against generated meshes for n = 3, 4, 5, 8, 16, 33. |
| A2 | **"Derived analytically" is ambiguous** for cylinder and sphere: the true cylinder volume πr²h differs from a 32-sided prism by 0.64 %, above tolerance. | State that expected values are those of the specified polyhedron. Cylinder: `½·n·r²·sin(360°/n)·h`. Bounding box likewise from the vertex formula (a prism with n not divisible by 4 does not reach ±r on y). |
| A3 | **Rotation convention.** "rotate about X, then Y, then Z" does not say fixed or moving axes. | Fixed world axes: `p' = Rz·Ry·Rx·p + t`. Positive angle is counter-clockwise looking down the axis toward the origin (right-hand rule). |
| A4 | **Extrude placement.** Not stated where the prism sits. | Polygon in the XY plane, prism from z = 0 to z = h. |
| A5 | **Non-simple polygons.** "simple closed polygon" is required but self-intersection is not in the reject list. | Add to the reject list: self-intersecting polygon, repeated consecutive point, zero area. A closing point equal to the first is accepted and dropped. |
| A6 | **Boolean edge cases.** Empty results, a single input, coincident faces. | `inputs` needs at least 1 id for union/intersect and at least 1 for subtract (base alone is the identity). An empty result is valid: zero triangles, volume 0, no bounding box; it passes the closedness test vacuously. Fixtures with exactly coincident faces are allowed only where the result is unambiguous as a point set (regularised booleans: no zero-thickness walls, no zero-volume slivers). |
| A7 | **`root` and unused features.** | `root` must name an existing feature. Features not reachable from `root` are still validated but need not be evaluated. |
| A8 | **Number rules.** | JSON numbers only, finite. `segments` must be an integer. A cap is needed for safety; propose `segments ≤ 1024` as a reject rule. |
| A9 | **Id rules.** | Non-empty string, unique, case-sensitive. Propose `[A-Za-z0-9_.-]{1,64}` so ids are safe in file names and expressions. |
| A10 | **Unknown fields.** The seed says to reject unknown types but is silent on unknown fields. | Unknown fields are ignored on evaluation and preserved on save (see C3). |
| A11 | **Track naming.** The seed lists four apps (web-node, web-rust, android, ios); the project now has eight tracks, {cad, mesh} × {node, rust, swift, kotlin}. | Update the seed's first paragraph and say whether mesh tracks read CAD documents (see B7). |
| A12 | **Fixtures do not exist yet.** `fixtures/` is referenced but absent. | Agree a fixture file layout: `fixtures/<name>.json` plus `fixtures/<name>.expected.json` holding `{ "volume", "bbox": [[minx,miny,minz],[maxx,maxy,maxz]], "closed": true }` or `{ "error": "<category>" }` for reject cases. Error categories as fixed strings, messages free. |
| A13 | **Tolerance for near-zero expected values.** 1e-3 relative is undefined when the expected value is 0 (a bbox min at z = 0). | Pass when `|got − want| ≤ 1e-3·max(|want|, L)` where L is the largest bbox extent of the expected result. |

cad-rust ships its own copy of analytic fixtures built on these resolutions (SPEC §9.2) until shared
fixtures exist, then switches to the shared set.

---

## B. Proposed v2 extension

`"version": 2`. A v2 document may contain everything in v1, unchanged, plus the following.

### B1. Top level

```json
{
  "format": "pocketcad", "version": 2, "name": "bracket",
  "tolerance": { "chord": 0.02, "min_segments": 12, "max_segments": 256 },
  "parameters": [ { "id": "wall", "value": 3 }, { "id": "len", "value": { "expr": "wall*10" } } ],
  "features": [ ... ],
  "root": "body"
}
```

- `tolerance` (optional, defaults as shown, mm): governs tessellation of analytic curves in v2 features
  only. v1 primitives keep their explicit `segments`.
- `parameters` (optional): ordered; each may refer only to earlier parameters.
- Units stay millimetres and degrees. No `units` field; display units are an app preference.

### B2. Numeric fields and expressions

Any numeric field of a v2 feature (and of a v1 feature inside a v2 document) is either a JSON number
or `{ "expr": "<text>" }`. No cached value is stored, so there is nothing to go stale.

Grammar, deliberately small so four languages can implement it identically:

```
expr   := term (('+'|'-') term)*
term   := unary (('*'|'/') unary)*
unary  := '-' unary | power
power  := atom ('^' unary)?
atom   := number | ident | ident '(' expr (',' expr)* ')' | '(' expr ')'
ident  := [A-Za-z_][A-Za-z0-9_]*
```

Constants: `pi`. Functions: `sin cos tan asin acos atan atan2 sqrt abs min max floor ceil round`.
Trigonometric functions take and return **degrees**. IEEE-754 double arithmetic. A result that is
non-finite, an unknown name, or a reference to a later parameter is a validation error. Integer fields
(`segments`, `count`) require the result to be within 1e-9 of an integer.

### B3. Curve tessellation rule (needed for cross-app conformance)

A full circle or arc of radius r sweeping angle s (degrees, 0 < s ≤ 360) is replaced by a polyline with
vertices on the circle:

```
theta = 2·acos(1 − min(chord, r)/r)            (degrees)
n     = clamp(ceil(s / theta), ceil(min_segments·s/360), max_segments), and at least 1
```

Vertices at parameter i/n along the sweep, i = 0..n, starting at the arc start (for a full circle,
starting at azimuth 0 in the sketch frame, n distinct vertices). Expected fixture values are computed
for the resulting polygon, as in A2.

### B4. New feature types

All follow the v1 rule: unique `id`, inputs refer to earlier features only.

| type | fields | meaning |
|---|---|---|
| `cone` | r1, r2, h, segments | frustum on z = 0; r1 at the bottom; one of r1, r2 may be 0 |
| `torus` | R, r, segments, tube_segments | axis Z, centred on the origin |
| `mesh` | vertices [[x,y,z],...], triangles [[a,b,c],...] | embedded closed mesh (import result, or geometry from a mesh track); must pass the closedness test |
| `datum_plane` | origin [x,y,z], normal [x,y,z], x_axis [x,y,z] | a named plane for sketches; produces no solid |
| `sketch` | plane, entities, constraints | 2D profile; produces no solid; see B5 |
| `pad` | sketch, h, symmetric (bool, default false), base (optional id) | extrude all closed profiles of the sketch along the plane normal; with `base`, union into it |
| `pocket` | sketch, depth (number or "through"), base | extrude against the plane normal (into the body) and subtract from `base` |
| `revolve` | sketch, axis (entity id of a line in the sketch, or "x" / "y" of the sketch frame), angle, base (optional), cut (bool, default false) | revolve profiles; tessellated by B3 using the largest profile radius |
| `pattern_linear` | input, direction [x,y,z], spacing, count | union of `count` copies |
| `pattern_polar` | input, axis_origin [x,y,z], axis [x,y,z], count, angle | union of `count` copies spread over `angle` |
| `mirror` | input, plane_origin, plane_normal, keep (bool, default true) | mirrored copy, unioned with the input when `keep` |
| `transform` (v2 addition) | optional `scale` [x,y,z], applied before rotation | non-zero components; a negative determinant flips winding, which the app must correct |

Reserved type names, not yet specified, so tracks do not collide: `fillet`, `chamfer`, `shell`, `loft`,
`sweep`, `hole`, `text`.

`pad`/`pocket`/`revolve` are sugar over v1 concepts (extrude, transform, union, subtract). Keeping them
as named features preserves the FreeCAD-style tree ("Pad", "Pocket") while the evaluation stays a single
in-order pass over closed solids.

### B5. Sketch

```json
{ "id": "sk1", "type": "sketch",
  "plane": "xy",
  "entities": [
    { "id": "p1", "type": "point",  "x": 0, "y": 0 },
    { "id": "l1", "type": "line",   "a": "p1", "b": "p2" },
    { "id": "c1", "type": "circle", "center": "p3", "r": 4 },
    { "id": "a1", "type": "arc",    "center": "p4", "start": "p5", "end": "p6" },
    { "id": "l9", "type": "line",   "a": "p7", "b": "p8", "construction": true }
  ],
  "constraints": [
    { "id": "k1", "type": "horizontal", "refs": ["l1"] },
    { "id": "k2", "type": "distance",   "refs": ["p1", "p2"], "value": { "expr": "len" } },
    { "id": "k3", "type": "radius",     "refs": ["c1"], "value": 4, "driving": false }
  ] }
```

- `plane`: `"xy"`, `"xz"`, `"yz"`, or `{ "datum": "<datum_plane id>" }`, or
  `{ "face": { "feature": "<id>", "tag": "<face tag>" } }` (B6). Sketch frame for `"xy"`: x = +X, y = +Y,
  normal +Z; for `"xz"`: x = +X, y = +Z, normal −Y; for `"yz"`: x = +Y, y = +Z, normal +X.
- Entities: `point`, `line` (two point ids), `circle` (centre point id, r), `arc` (centre, start, end
  point ids; counter-clockwise from start to end in the sketch frame). Geometry lives in points; other
  entities refer to points, so "coincident" is usually just sharing a point.
- **The stored coordinates are the solved coordinates and are authoritative.** An app evaluates a
  sketch from the stored numbers without running a solver. A solver runs only when the user edits. This
  removes solver behaviour from cross-app conformance: no two solvers need to agree.
- Constraint types: `coincident`, `horizontal`, `vertical`, `parallel`, `perpendicular`, `tangent`,
  `equal`, `point_on`, `midpoint`, `symmetric`, `fix`, `distance`, `distance_x`, `distance_y`,
  `radius`, `diameter`, `angle`. Dimensional ones carry `value`; `"driving": false` marks a reference
  dimension.
- Validation that any app (or the fixture checker) can do without a solver: every stored constraint
  with `driving` not false has residual ≤ 1e-6 (mm, or 1e-6·180/π degrees for angles) at the stored
  coordinates. Residual definitions are in cad-rust SPEC §5.5 and should move to the shared spec.
- Profiles: the non-construction lines and arcs must form closed, non-self-intersecting loops; circles
  are loops by themselves. Nesting depth decides material: even depth is solid, odd is a hole
  (even-odd rule). A sketch with an open or crossing chain is a validation error only when a feature
  consumes it.
- Apps without a sketcher (for example an early phone build) can still open and evaluate such documents
  and can edit dimension values only if they have a solver; otherwise they treat the sketch as read-only.

### B6. Face tags

Needed for "sketch on a face" and, later, for selecting edges to fillet, without storing triangle or
B-rep indices (the topological naming problem). A face tag is a string derived from the feature that
created the face, not from the result's topology:

| feature | tags |
|---|---|
| box | `x-`, `x+`, `y-`, `y+`, `z-`, `z+` |
| cylinder, cone | `bottom`, `top`, `side` |
| extrude | `bottom`, `top`, `side:<i>` (i = index of the polygon edge) |
| pad, pocket | `start`, `end`, `side:<sketch entity id>` |
| revolve | `side:<sketch entity id>`, `cap:start`, `cap:end` |

A reference is `{ "feature": id, "tag": tag }` and is resolved against the referenced feature's
transformed geometry as it exists in the solid being sketched on. Only **planar** tags may carry a
sketch. If the face no longer exists after an edit, the sketch feature reports an error and keeps its
last plane. This is a v2 proposal that only cad tracks need; an app may refuse `face` planes and still
be v2-conformant for everything else if a capability list is adopted (C4).

### B7. Bridge to the mesh tracks

The `mesh` feature (B4) is the meeting point: a mesh-track app can export its model as a pocketcad
document with a single `mesh` feature as root, and a cad-track app can boolean against it. In the other
direction, a mesh-track app opens any CAD document by evaluating it, or, if it has no evaluator, by
asking for a document whose root is a `mesh`. Whether the mesh tracks adopt the same container
(`"format": "pocketcad"`) is for the owner to decide; cad-rust only needs the `mesh` feature.

Large meshes in JSON are bulky. Proposal for later: optional `"encoding": "base64-f32-u32"` with
`vertices` and `triangles` as base64 strings. Not needed for M0 to M3.

---

## C. Compatibility rules

- C1. **A v1 document is a valid input to every v2 reader and evaluates identically.** cad-rust keeps
  the v1 fixture set in its test suite permanently.
- C2. **Writers emit the lowest version that can represent the document.** If a document uses only v1
  feature types, plain numbers and no v2 top-level fields, cad-rust writes `"version": 1` so the other
  apps can open it. The UI shows which version will be written and why.
- C3. **Round-trip of unknown data.** Unknown top-level and per-feature fields are preserved on save.
  Fields whose names start with `x-` are reserved for app-private data and must be ignored by other
  apps.
- C4. **Refusal is explicit.** A reader given `version` greater than it supports, or a feature type it
  does not implement, reports "document needs <thing>" naming the first offending feature id. Proposal:
  an optional top-level `"requires": ["sketch", "expr", "face-ref", ...]` list written by the saving
  app, so a reader can refuse early with a precise message.
- C5. **Determinism of saved files.** Keys in a fixed order (format, version, name, tolerance,
  parameters, features, root), features in list order, numbers in shortest round-trip form, two-space
  indentation, LF, UTF-8 without BOM. This keeps diffs small across apps. Not required for conformance.

---

## D. Not needed by this track

- Binary STL, 3MF, SVG, DXF, STEP are import/export paths of an app, not part of the shared document.
- View state (camera, selection, colours) belongs in `x-` fields at most.
- No shared solver, no shared tessellator beyond the rules in A1, A2 and B3.

---

## E. Questions for reconciliation

1. Accept the UV sphere of A1, or pick another definition (icosphere, octahedral)? Any choice works for
   cad-rust provided it is written down with a closed-form volume.
2. Is `{ "expr": ... }` acceptable to the node, swift and kotlin tracks, with trigonometry in degrees?
3. Stored-solved-coordinates for sketches (B5): agreed as the conformance model?
4. Even-odd versus non-zero winding for nested profiles.
5. Is the arc segment rule B3 acceptable, in particular the default chord of 0.02 mm?
6. Should `pad`/`pocket` exist as named features, or should the format stay with `extrude` + booleans
   and let each app present sugar in its UI only?
7. One `root`, or allow several output bodies?
