# Changelog

All notable changes to the `opengeometry` package are in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the package follows
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- `KERNEL_BUILD_ID` is the SHA-256 of the `opengeometry_bg.wasm` the package ships, as 64
  lowercase hex digits. The build writes it in, so it is read without `OpenGeometry.create` and
  without a fetch, in Node and in a browser bundle. Two builds of the same source give the same
  ID, and a WebAssembly file that differs in one byte gives another, even when the package
  version is the same. Key results derived from the kernel on it. Import it from `opengeometry`,
  or from `opengeometry/build-id`, which loads no other module.
- A polyhedron keeps its shape. `OG_PRIMITIVE_POLYHEDRON` takes optional `holes`, `faceIds` and
  `cornerIds`, so a face can have holes, such as the top of a box around a courtyard.
  `solid.getPolyhedron()` returns the shape as a `PolyhedronShape`. Copies, `transform`,
  `mirror` and a save as JSON keep each id on its face and corner.
- Five queries for solids with flat faces: `sectionAtHeight`, `planOutline`, `heightBounds`,
  `planarVolume` and `polyhedronFaces` on `Solid`. `OpenGeometry.polyhedronSectionAtHeight`,
  `polyhedronPlanOutline`, `polyhedronHeightBounds`, `polyhedronVolume` and `polyhedronFaces`
  give the same answers for a shape, with no body in the document. New types: `PlanRegion`,
  `HeightBounds` and `PolyhedronFace`.
- `solid.editPolyhedron(edit)` and `OpenGeometry.editPolyhedron(shape, edit)` move a face, an edge
  or a corner, extrude a face, or split one. A face that bends is folded into flat pieces, and
  neighbours that come into one plane are merged. Faces and corners that stay keep their ids, and
  the report names the created, removed, merged and folded faces. New types: `PolyhedronEdit`,
  `CornerOrEdgePoint`, `PolyhedronEditResult` and `PolyhedronEditReport`.
- Revolve accepts an optional signed `angle` in radians for exact capped partial turns.
  Line-and-arc profiles retain analytic plane, cylinder, cone, sphere and torus faces.
  Omitting the angle preserves the existing full-turn behavior.

### Changed

- A polyhedron whose faces cross or touch throws `SelfIntersection` on create and rebuild, also
  when it comes from a saved shape. `details.faces` holds the two face ids, the lower one first.
  3.1.0 accepted it.
- Rust crate: `Primitive::Polyhedron` holds a `PolyhedronShape` in place of `points` and `faces`.
  See "Unreleased" in [MIGRATION.md](./MIGRATION.md).

### Fixed

- Subtracting boxes that touch along full faces, in a pair, a row or a 2 × 2 grid, from a prism
  that is not a cuboid, or a box from a solid with a flat face split in two coplanar parts, no
  longer fails with "layered planar cap has no source face".
- Planar faces that meet in one corner over smooth edges get one shared normal there. With four
  or more faces each face had another normal, and a faceted curved surface showed light and dark
  facets. Each face counts by its angle at the corner, and a sharp edge divides the faces.
- A union, intersection or subtraction of two flat-faced solids with parallel faces a few
  nanometres apart gives a closed solid. It failed with an open boundary, a nonmanifold edge or a
  coverage gap. One distance, a quarter of the geometric accuracy, now decides both that two faces
  are in one plane and that two points are one point.
- `offsetPolylineRegions` with a closed path 1 km or more from the origin no longer gives a
  winding error for a small shape. The area of an outline with lines and arcs is measured from
  its own first corner, not from the origin of the world.
- A box cut of a flat-faced solid that was almost square to the box, such as a slab with one
  corner 0.00005 mm off, threw `UnresolvedIntersection`. So did a cut of a square solid with two
  of its own edges closer together than the tolerance. Both cuts now give a solid. A box that
  only touches such a solid, or is flush with one of its faces, can still be refused.
- A union, intersection or subtraction of two flat shapes failed with an open boundary when an
  edge of one passed within a few micrometres of a corner of the other. It now gives the regions,
  or none when the shapes only touch.
- A union, intersection or subtraction of two flat shapes whose edges lie within the tolerance of
  each other, while a corner is further apart, failed with an open boundary. When every corner was
  further apart, the result could hold the shape twice. Both now give the regions once, such as
  for a rectangle and a copy with one corner 0.0008 mm off in each direction.
- A thin rest of one flat operation, a few thousandths of a millimetre wide, could fail with an
  open boundary in the next operation, such as when `A` minus `B` was joined with `B` again. It
  now gives the regions.
- `planOutline` and `polyhedronPlanOutline` failed with an open boundary for a solid with two
  parts over each other whose edges lie within the tolerance in plan, while a corner is further
  apart. They now give the outline. The sections of `sectionAtHeight` and of a cut between solids
  with flat faces use the same repair.
- `booleanRegions2D` no longer fails when outlines with near edges are combined one after the
  other: a gap narrower than the rounding of the coordinates no longer leaves the boundary open,
  corners within the tolerance are joined only where no other corner lies between them, and small
  areas far from the origin keep their sign.

## [3.1.0] - 2026-12-09

3.1.0 adds face lineage for booleans, face receipts for extrusions and a model unit for STEP and
IFC export. Code written for 3.0.1 runs unchanged.

### Added

- `solid.operateWithLineage(kind, { tools, instances? })` runs a union, subtraction or
  intersection and returns a `BooleanLineageReceipt`: for each face of the result, the stock or
  tool faces it came from and their roles. When the operation has no lineage, `receipt` is `null`
  and `unavailable` gives the reason. `receipt.isCurrent()` and `receipt.isSourceCurrent(slot)`
  say whether the recorded bodies are still live and unchanged.
- `Solid.createExtrusionWithReceipt({ profile, holes?, distance }, options?)` returns the solid
  and an `ExtrusionReceipt` with the IDs of the start cap, the end cap and the side face of each
  profile and hole edge. A whole-circle ring reports `CircleUnavailable` for its sides.
- `OpenGeometry.exportStep` takes `modelUnit`, `'metre'` (default) or `'millimetre'`, the unit
  the bodies are built in. A body built in millimetres and written to a millimetre file keeps
  its numbers.
- `OpenGeometry.exportIfcBody(solid, { modelUnit })` scales a body built in millimetres to
  metres.

### Fixed

- A body built in millimetres and exported to STEP in millimetres came out 1000 times too
  large. Pass `modelUnit: 'millimetre'`.
- A union where a short edge met the end of a long one threw `InvalidTopology` ("open
  boundary"), both in `OpenGeometry.booleanRegions2D` and for planar solids. It builds.

## [3.0.1] - 2026-11-17

Some booleans that threw in 3.0.0 now build, and some refused pairs throw a different error.
See "3.0 to 3.0.1" in [MIGRATION.md](./MIGRATION.md) for each case.

### Changed

- `operate` builds the union and the intersection of two planar solids that are not both
  axis-aligned boxes: a turned cuboid, a polyhedron with sloped faces such as a roof, or a
  polyhedron that is not convex. Faces of both bodies that lie in one plane and face the same
  way become one face. The report's `handlers` is `['boolean_planar_polyhedra']`.
- `OG_OPERATION_SUBTRACT` cuts an extrusion whose profile has arcs, or a cylinder, with a
  slanted cuboid or convex prism, such as a mitre. The cut end is an exact ellipse, and two
  mitres work in one call. A cuboid or convex prism minus a slanted rod also builds.
- Two planar solids that touch on a face unite into one solid. Their intersection, and a
  subtraction that leaves nothing, throw `EmptyResult`.
- A union or intersection of two planar solids that is still refused throws `CoverageGap` with
  `details.families` equal to `['layered planar profile extrusion', 'layered planar profile extrusion']`,
  not `['canonical aligned cuboid', 'canonical aligned cuboid']`. Code that matches the old pair
  must match the new one.

### Fixed

- Subtracting a body that lies wholly inside another made a cavity for only one of its solids
  and could put it in the wrong solid. Each solid now gets its cavity in the solid that holds it.
- A body with a cavity or several solids whose shells lie on different sides of the other body
  gave a wrong result for some pairs. It now throws `UnresolvedIntersection`.
- Subtracting a hollow body that lies wholly inside another threw `InvalidTopology`, and
  subtracting a body that only stands on a face of the host threw `InvalidTopology`. Both build.
- A pair where one solid lay inside the other, very close to its face, threw
  `UnresolvedIntersection`. It builds.
- Flat faces that are parallel up to rounding, as after turning a polyhedron about a slanted
  axis, made some booleans throw `UnresolvedIntersection`. They build.

## [3.0.0] - 2026-11-10

3.0 is a new API. Code written for 2.0 does not run without changes. Version 2.5 was not
published. Follow [MIGRATION.md](./MIGRATION.md): it gives every change with code before and after.

### Changed

- **Breaking:** bodies are made with three classes and a kind constant: `new Wire(kind, params)`,
  `new Solid(kind, params)` and `new Sheet(OG_OPERATION_SWEEP, params)`. The 2.0 classes
  (`Cuboid`, `Cylinder`, `Polygon`, `Opening`, `Sweep`, `AnalyticSolid` and the others) are gone.
  See "Replace this with that" in MIGRATION.md.
- **Breaking:** points and vectors are `[x, y, z]` arrays. `Vector3` is gone.
- **Breaking:** bodies move with `body.transform(kind, params)` and `OG_TRANSFORM_*`. Setting
  `position`, `rotation` or `scale` is reverted with a `PlacementOverwritten` warning.
- **Breaking:** start the kernel with `await OpenGeometry.create(input, options)` before the first
  body. `workerURL` goes in the second argument.
- **Breaking:** the 2D region and offset functions are statics of `OpenGeometry`, such as
  `OpenGeometry.booleanRegions2D` and `OpenGeometry.offsetRingVariable`. The offset calls return
  `CurvedRegion2D` line and arc edges, not `{ x, y, z }` points.
- **Breaking:** `solid.prepareIfcExchange()` is `OpenGeometry.exportIfcBody(solid)`.
- **Breaking:** failures throw `OGError` with a `code`, a `call`, a `message` and `details`.
- **Breaking:** `classifyPoint` takes a point in the body's own coordinates and returns
  `'Inside'`, `'Outside'`, `'Boundary'` or `'Unknown'`.
- **Breaking:** the shell hollows a solid in place:
  `solid.operate(OG_OPERATION_SHELL, { thickness })`. To keep the first solid, shell
  `solid.duplicate()`.
- **Breaking:** a body is displayed when it is drawn or walked by `updateMatrixWorld`. Its new
  mesh is installed after the render that draws it, so the next frame shows it.
- **Breaking:** a body's `surface` and `outline` meshes have `matrixAutoUpdate` set to `false`.
  Code that writes their `position`, `rotation`, `quaternion` or `scale` must call
  `updateMatrix()` on that mesh.
- The outline leaves out smooth edges, and planar faces average their normals across them, so a
  polygon that approximates a curve shades as a curve. The smooth angle is 20° by default; set
  `appearance.smoothAngle` to `0` for the 2.0 look.

### Added

- Solid primitives: cuboid, cylinder, cylinder sector, sphere, cone or frustum, ring torus and
  planar polyhedron. Wire primitives: rectangle, circle, polyline, line-and-arc profile and arc.
  Each goes on any plane through the `plane` option.
- Extrude with holes, from any closed wire, including a line-and-arc profile.
- Sweep along lines and arcs, with one exact bend per arc, into a capped `Solid`, an open-ended
  `Sheet` (`caps: false`), or a closed ring.
- Revolve a closed line-and-arc profile a full turn about an axis in its plane.
- Union, subtract and intersect with one to a hundred tool solids in one `operate` call, and a
  report of the result with `solid.getReport()`.
- `body.rebuild(kind, params)` gives a body new parameters in place. `body.mirror(plane)` rebuilds
  it as its reflection.
- `SystemAssembly` with parent and child placement; `duplicate()` for an independent copy and
  `instance()` for a shared shape.
- Marks with `rollback` and `release`, and `OpenGeometry.transaction(fn, { dryRun })`.
- Queries: `getBounds`, `getBrep`, `getWorldBrep`, `faceNormalAt`, `classifyPoint`, `measure`
  (volume and area within a stated error bound) and `validity`.
- Display for Three.js: every body is a `THREE.Group`, with level of detail that follows the
  camera, tessellation in a web worker or inline, picking to a face or an edge with
  `OpenGeometry.resolveHit`, `OpenGeometry.settled` and `OpenGeometry.flush`.
- Drawing through your own layers: `OpenGeometry.setHostDrawn`, `OpenGeometry.markDisplayed` and
  `OpenGeometry.hostGroup`. `OpenGeometry.releaseIdleGeometry()` frees cached display meshes.
- `OpenGeometry.exportStep` writes STEP in millimetres or metres with Y or Z up, with an export
  report.
- `OpenGeometry.insetCurvedRegion2D` and `OpenGeometry.offsetCurvedRingVariable` inset a
  line-and-arc region exactly, with one distance, or one distance per edge.
- Solid primitives `OG_PRIMITIVE_SLOT_PRISM`, `OG_PRIMITIVE_ROUNDED_BOX` and
  `OG_PRIMITIVE_PIPE_SEGMENT`, with their `OG_PRIMITIVE_PARAMS_*` helpers and the
  `SlotPrismParams`, `RoundedBoxParams` and `PipeSegmentParams` types.
- `OG_PRIMITIVE_POLYSOLID`: a solid wall of constant width and height along a path of straight
  legs and tangent arcs, with `justify` `'centre'`, `'left'` or `'right'`, mitred corners and an
  open or closed path. A joint where an arc meets a segment at an angle throws `InvalidParameter`
  that names the joint. `OG_PRIMITIVE_PARAMS_POLYSOLID` and the type `PolysolidParams` give it a
  type.
- Wire primitives `OG_PRIMITIVE_REGULAR_POLYGON`, `OG_PRIMITIVE_SLOT` and
  `OG_PRIMITIVE_ROUNDED_RECTANGLE`, with their `OG_PRIMITIVE_PARAMS_*` helpers and the
  `RegularPolygonParams`, `SlotParams` and `RoundedRectangleParams` types.

### Removed

- **Breaking:** IFC file text, STL and PDF export, projection, loft, triangulation as a public
  call, and curves other than lines, circles, arcs and polylines, such as the elliptical arc.
  They have no replacement in 3.0. 3.0 has no spline, no ellipse and no elliptical arc. The
  wedge and the 2.0 `Curve` class are gone too. Build a wedge as a five-face
  `OG_PRIMITIVE_POLYHEDRON`, and a 2.0 `Curve` as an `OG_PRIMITIVE_POLYLINE` wire through its
  points.

### Fixed

- A circular hole away from the profile centre extrudes. 2.0 refused some of these.
- Offset corners are exact arcs. 2.0 drew an inside corner as short segments outside the circle.
- A point inside one of two touching solids of a body is `Inside`. 2.0 could read it as outside.
