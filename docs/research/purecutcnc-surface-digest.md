# PureCutCNC surface (mesh) machining: algorithm digest

Source: `/Users/markg/git/purecutcnc` at commit `2ebab10e` (2026-10-13). TypeScript, Apache-2.0.
Purpose: input to the DreamCarve Phase 7 design spec. Paths are relative to the PureCutCNC root; `T/` = `src/engine/toolpaths/`, `E/` = `src/engine/`.

Conventions used below:
- Lengths are project units (mm or inch) unless marked mm. `DEFAULT_CLIPPER_SCALE = 10_000` (`T/geometry.ts:38`), so one Clipper unit is 1e-4 project units.
- PureCutCNC project space is **Y-down**; G-code export negates Y (`E/gcode/utils.ts:33-34`). Every winding, side and angle rule is collected in section M.
- "not found" means searched for and absent.

Provenance: sections A, B, C, D, G, H, K, M were read line by line from the source. Sections E, F, F2, I, J, L were compiled by delegated readers; their claims that overlap the dispatcher, the stepdown resolver, the height map, the transition helper and the feed rule were checked against the source and agree, the rest (waterline internals, constant-scallop field, cleanup wall columns, the test catalogue) was not re-read. Treat line numbers there as pointers, and re-read before relying on a constant.

Contents: A mesh data and import, B slicing, C height map, D parallel, E waterline, F constant scallop, F2 slope filter, G scallop formula, H rough, I cleanup, J retained material and protection, K output type, L tests, M Y-down items.

## A. Mesh data and import

**Data structures** (`E/importedMesh.ts:33-46`, `src/types/project.ts:376-435`)
- `ImportedTriangleMesh { positions: Float32Array (xyz), index: Uint32Array, bounds {minX..maxZ} }`. No normals, no per-face data.
- Persisted: `PersistedImportedMesh { storage: 'mesh-v1', sourceFormat?: 'stl'|'obj'|'step', vertexCount, triangleCount, positions: base64(Float32 LE bytes), indices: base64(Uint32 LE bytes), bounds }` in `Project.modelAssets[assetId]` (`importedMesh.ts:282-311`). Decode rejects a byte length that does not equal `count * 3 * 4`.
- Feature side: `STLFeatureData { format?, meshAssetId, scale, axisSwap?: 'none'|'yz'|'xz'|'xy', orientation?: {rx, ry, rz} degrees, silhouettePaths?: Point[][], topViewDataUrl? }`; feature kind `'stl'`, operation `'model'`, `z_top`/`z_bottom`, instance `transform: Matrix2D {a,b,c,d,e,f}`.
- The source file is not persisted (legacy `fileData` only).

**Parsing**
- STL: three.js `STLLoader` then `BufferGeometryUtils.mergeVertices(geometry, 1e-5)` (`importedMesh.ts:689-711, 1113-1144`). That weld hashes position and normal together, so vertices on hard edges stay split.
- OBJ: own parser (`importedMesh.ts:713-851`). Reads `v x y z` and `f` only; `#` comments; `\` line continuation; `a/b/c` tokens use the first index; negative indices relative to the vertices read so far; n-gons fan-triangulated from vertex 0; a face with any invalid index is dropped; a `v` with fewer than 3 finite numbers fails the whole parse; null when no vertices or no triangles. No weld. There is no `src/import/obj.ts`: OBJ shares `stl.ts` for silhouettes.
- STEP is tessellated by a worker (out of scope here).

**Import pipeline** (`src/components/project/importModelFile.ts:155-185`)
1. Parse, with `applyAxisOrientationToPositions` in place: `yz` swaps y,z; `xz` swaps x,z; `xy` swaps x,y (`importedMesh.ts:335-356`).
2. `flipImportedMeshPlanY(mesh, axisSwap)`: `y = -y`; triangle winding reversed (swap 2nd and 3rd index) **only when `axisSwap === 'none'`**, because one swap plus the negation is already a rotation (`importedMesh.ts:273-280`).
3. `normalizeImportedMeshForStorage(mesh, modelScale)`: multiply every coordinate by the import unit scale; recompute bounds (`:200-207`).
4. `splitMeshByConnectedComponents` (`:927-1044`): `COMPONENT_WELD_TOLERANCE = 1e-5` (`:915`). Canonical vertex id = hash of `round(x/tol), round(y/tol), round(z/tol)` (grid quantisation, not a distance test); union-find over each triangle's three canonical ids; one sub-mesh per root with indices compacted and bounds recomputed. One component returns a clone. The weld is local to this function; stored indices are untouched.
5. `MAX_IMPORT_BODIES = 64` (`importModelFile.ts:39`): above it the mesh stays one body and a warning is raised.
6. Bodies are then shifted in XY to align with the stock (`dx = stock.minX - minX`, `dy = stock.maxY - maxY`, `importModelFile.ts:~140-150`; exact conditions not read).

**Post-import orientation** (`E/importedModelTransform.ts:58-192`)
- `ModelOrientation {rx, ry, rz}` degrees, applied X then Y then Z: `p' = Rz * Ry * Rx * p` (`:127-149`).
  `y1 = cx*y - sx*z; z1 = sx*y + cx*z; x2 = cy*x + sy*z1; z2 = -sy*x + cy*z1; out = (cz*x2 - sz*y1, sz*x2 + cz*y1, z2)`.
- Angles normalised to (-180, 180]; `|a| < 1e-9` is 0; identity is stored as absent (`:66-91`). Sine and cosine are exact for 0/90/180/270 (`:110-118`).
- `orientImportedMesh` rotates about the **original bounds centre** (`translation = centre - R*centre`), recomputes bounds from the rotated vertices, shares the index array, and returns the same object for identity (`importedMesh.ts:392-433`). LRU of 4 keyed by asset id and orientation.

**World-space mesh for CAM** (`loadSTLTransformedGeometry`, `E/csg.ts:303-369`)
```
src   = orientImportedMesh(persisted, stl.orientation)
h     = src.maxZ - src.minZ;  if h < 0.001 -> null
s     = stl.scale ?? 1
tgt   = max(0.1, |zTop - zBottom|);  zScale = tgt / (h * s);  bottom = min(zTop, zBottom)
(x,y) = M2D * (s*px, s*py)      // x = a*x + c*y + e;  y = b*x + d*y + f
z     = (s*pz - s*src.minZ) * zScale + bottom
```
- So the Z fit is a Z-only stretch to the feature's `z_top - z_bottom`; XY keeps the uniform scale.
- The index array is copied unchanged: a mirrored instance transform (negative determinant) leaves the winding inside out. No correction found.
- Result is cached per feature and carries lazily built caches on the object itself: `sliceIndex` (B) and `finishHeightMapCache` (C).
- Several target models are concatenated into one mesh for finishing, indices offset, no weld (`T/finishModelSurface.ts:45-63`).

**Silhouette extraction** (`src/import/stl.ts:149-222`)
- `triangleCount <= MANIFOLD_PROJECT_TRIANGLE_LIMIT (200_000)`: `manifold-3d` `Manifold(mesh).project().toPolygons()`. A non-manifold mesh throws and falls back.
- Fallback 1, waterline shadow (`:60-96`): `zEps = max(h*1e-6, 1e-6)`; `low = minZ + zEps`, `high = maxZ - zEps`; `n = clamp(round(steps), 8, 512)`, default 96; `z_i = high - (high - low) * i/(n-1)` (`n = 1` uses the middle); each slice's polygons (>= 3 points) are wound with `normalizeWinding(.., false)`, unioned, and unioned into the running shadow.
  Recommended `n = ceil(modelHeight / 0.5 mm)` or `/ 0.02 in` (`importedModelArtifacts.ts:38-52`).
- Fallback 2, when the shadow is empty (`:98-135`): project every triangle to Clipper integers, skip zero cross products, orient to positive cross, union in batches of 20 000.
- Outer profile = polygon of largest absolute shoelace area. `silhouettePaths = significantSilhouettePaths(all)`: keep paths with `area >= 1e-5 * maxArea` (`T/silhouette.ts:9-40`).
- Consumers wind every silhouette path the same way before a non-zero union (`T/modelSection.ts:81-89`, `T/finishSurfaceParallel.ts:593-604`), so a hole loop in the silhouette is filled, not kept.
- Silhouette and profile are definition-local and re-derived after a re-orientation (`importedModelArtifacts.ts:126-160`).

**Top-view image** (`stl.ts:246-380`): canvas with longest side `MAX_TOP_VIEW_PX = 1024`; per-triangle bbox raster at pixel centres with a max-Z buffer; flat shade per triangle `clamp(0.35 + 0.45*max(0, nz) + 0.2*max(0, -0.35nx - 0.45ny + 0.82nz), 0.18, 1)`; colour `(52 + 72t, 92 + 80t, 118 + 88t) * shade` with `t = (z - minZ)/depth`; a triangle that touches no pixel paints its centroid pixel. PNG data URL. UI only.

## B. Mesh slicing (`T/meshSlicing.ts`)

Constants: `Z_EPS = 1e-8` (`:17`), `PT_EPS = 1e-6` (`:18`), `STITCH_TOLERANCE_SCALE = 1e-5` (`:19`).

**Index** (`buildMeshSliceIndex`, `:89-153`): triangle list with per-triangle `minZ/maxZ`; `bucketCount = clamp(ceil(sqrt(triangleCount)), 16, 256)` equal Z buckets; a triangle spanning more than `bucketCount / 2` buckets goes to a shared `wideTriangles` list, otherwise into every bucket it spans. A mesh with `maxZ - minZ <= Z_EPS` has no buckets and is scanned whole. Cached on the mesh host (`getMeshSliceIndex`, `:155`).

**Slice** (`sliceMeshAtZDetailed`, `:169-218`)
- Result cache keyed `round(z / Z_EPS)`, unbounded.
- A triangle contributes only when it has at least one vertex strictly above (`dz > Z_EPS`) **and** one strictly below (`dz < -Z_EPS`). Triangles lying in or touching the plane from one side contribute nothing, so a slice exactly at a flat face is empty or wrong. Callers always sample `max(span*1e-6, 1e-6)` above the wanted Z (H, E, `T/modelSection.ts:104-112`).
- Edge crossing (`edgeCrossZ`, `:79-87`): a vertex within `Z_EPS` of the plane is returned as is; otherwise linear interpolation. The first two crossings found over edges 01, 12, 20 make the segment. Segment direction is not derived from the face normal.

**Chaining** (`chainSegments`, `:365-477`)
- Node key = `x.toFixed(6), y.toFixed(6), z.toFixed(6)` (`:220`); zero-length segments dropped.
- For each unvisited edge: start at an endpoint whose degree is not 2 if there is one; walk forward, never going straight back unless it is the only unvisited edge; reaching the start closes the chain. If the walk ends open, walk again from the same start (the other half) and join `reverse(backward[1..]) + forward` (issue #689). A second walk that closes is a lasso: keep both pieces. Guard: stop when `points > 2 * segmentCount`.
- Stitching (`:228-363`): `tolerance = max(bboxDiagonal3D(segment endpoints) * 1e-5, 2e-6)`. Repeatedly take the globally closest pair of open-chain endpoints (including a chain's own two ends) within tolerance; own ends close the chain, otherwise the two chains merge and close if the merged ends are within tolerance. Cubic in the open-chain count.
- Output: `polygons` = closed chains with >= 3 points, as `[x, y]` with the first point repeated at the end; `segmentCount`; `openChainCount`. **Open chains are never closed or returned**, only counted. Winding of a polygon is whatever the walk produced; every consumer re-normalises it.

**Decimation** is not in this file. Callers thin each polygon with `simplifyClosedRing(ring, tol)` (`T/arcReconstruction.ts`):
- Rough and cleanup: `tol = clamp(0.01 * toolRadius, 0.002, 0.02)` (`T/modelSection.ts:66-75`), and the measured deviation is paid back by eroding the clearable area (H).
- Waterline: `WATERLINE_SLICE_DECIMATION_TOLERANCE_MM = 0.005` (E).
- Per-level vertex budgets: 50 000 for rough and cleanup (H), 12 000 per slice for waterline (E). Over budget refuses the whole operation with `surface3dMeshTooDense`.

## C. Height map and drop-cutter (`T/finishSurfaceParallel.ts`)

**Grid** (`HeightMap`, `:232-239`): `data: Float32Array(width * height)`, row-major `row * width + col`, `originX/originY` = bbox min, square `cellSize`. `width = max(1, ceil(spanX / cell))`, same for height. A value belongs to the **cell centre** `origin + (i + 0.5) * cell`.

**Rasterisation** (`buildHeightMap`, `:265-319`): per triangle, over the cells of its XY bounding box (`floor((v - min)/cell)`, clamped), test the cell centre with barycentrics (`u < 0 || v < 0 || u + v > 1` rejects; no tolerance), interpolate Z, keep the **maximum** per cell. Triangles with `|2D determinant| < 1e-15` (vertical or degenerate) are skipped. Untouched cells stay `-Infinity`. Consequences: a triangle smaller than a cell that contains no cell centre is not sampled at all; vertical walls are represented only by the faces above and below them.

**Cell size and cap** (`chooseHeightMapCellSize`, `:244-263`): `MAX_HEIGHT_MAP_CELLS = 1_000_000` (`:230`). If `ceil(spanX/c) * ceil(spanY/c)` exceeds it, `c *= sqrt(cells / 1e6)` and warning `surfaceHeightMapReduced {from, to}`. Requested cell: parallel and waterline `min(R/3, 0.5 * stepoverDistance)` (`:664`); constant scallop `max(1e-6, min(R/5, spacing))` (F).

**Extent**: the XY bounds of the target mesh vertices (`computeXYBounds`, `:97`); with an include-first region mask, the region bounds grown by `tool.radius` and clamped to the model bounds (`:657-663`). Nothing outside the mesh bounds exists in the map.

**Cache** (`getCachedHeightMap`, `:321-351`): a `Map` hung on the mesh object, key = `minX|maxX|minY|maxY|cellSize` each `toFixed(6)`. No eviction; it lives as long as the transformed mesh object does.

**Top-surface query** (`queryHeightMapTopZ`, `:491-548`): bilinear over the four nearest cell centres, using only in-range finite cells and renormalising the weights (weights `<= 1e-12` skipped). If none is usable: nearest finite cell centre within `+-2` cells; else `null`.

**Drop-cutter** (`safeToolTipZAt`, `:358-407`; same kernel in `applyGougeProtection`, `:421-489`)
```
n = ceil(R / cell)
tipZ(x, y) = max over cells (r, c) in the (2n+1)^2 window around floor((x - ox)/cell), floor((y - oy)/cell),
             clamped to the grid, with finite cellZ and d = dist(cell centre, (x, y)) <= R of:
    ball_endmill : cellZ - R + sqrt(R^2 - d^2)
    v_bit        : cellZ - d * cot(vBitAngle / 2)      (only when vBitAngle > 0)
    anything else: cellZ                                (flat; conservative default)
no qualifying cell -> -Infinity
```
- The test is on the cell centre only (`d^2 > R^2` rejects, so `d = R` counts); there is no allowance for the half-cell a centre can under-represent.
- V-bit: a pure cone to the full tool radius; no tip flat, no shank above the cone. Tapered ball nose, bull nose: no formula (they take the flat branch).
- `applyGougeProtection` starts from the scan point's own bilinear Z, takes the max with the kernel, then adds `axialLeave`: `z = max(topZ, tipZ) + axialLeave` (`:449, 487`).

**Outside the model**: there is no floor value. Cells no triangle covers are `-Infinity` and are skipped by every query. A scan sample with no finite cell nearby is dropped (`:568`). The only lower bound is `minCutZAtPoint` (D), whose default is `modelBottomZ + axialLeave`.

**Axial stock to leave**: added to the cutter-location Z after the kernel, never to the map (`:487`, `:717`). Radial stock to leave does not enter the height map or the kernel at all for parallel; it only grows the keep-out around neighbours and the region inset (D).

## D. Finish parallel (`generateFinishSurfaceParallel`, `T/finishSurfaceParallel.ts:626-899`)

Dispatcher preconditions and the depth limit are in E and J.4 (`T/finishSurface.ts:161-509`).

**Inputs**: `stepoverDistance = max(finishScallopSpacing(op, tool) ?? (op.stepover ?? 0.5) * tool.diameter, 1e-3)` (`:639-643`); `angleDeg = op.pocketAngle ?? 0`; `axialLeave = max(0, op.stockToLeaveAxial)`. `op.stepdown` must be > 0 (dispatcher) but is otherwise unused: the pass is single depth. `op.cutDirection` is not read.

**Coverage domain** (`:845-889`), in order:
1. `base` = target silhouette (union when several targets). Empty bounds: `surfaceSilhouetteDegenerate`.
2. Region mask: `resolveRegionDomainCentre(base, mask, R + radialLeave)`; include and exclude regions are both dilated by that inset.
3. Slope domain intersection when slope bounds are set (F2); empty: `finishSlopeEmpty`.
4. Minus `buildProtectedFootprintPaths` (non-target adds and models grown by `R + radialLeave`, clamps grown by `R`, tabs excluded, no Z test) (J.3).
- The silhouette itself is **not** inset or outset: the tool centre runs exactly to the silhouette edge, and the cutter body overhangs it by R.

**Pass generation** (`emitScanlines`, `:726-840`)
- Work in a frame rotated by `-angle`: `rot(p) = (x cos t - y sin t, x sin t + y cos t)` with `t = -angleRad`; scanlines are lines of constant rotated Y.
- `for (rotY = rotMinY + stepover/2; rotY < rotMaxY; rotY += stepover)` over the rotated bbox of the domain.
- Intervals: crossings of the rotated contours with the line (half-open rule `a.y <= y < b.y`, horizontal edges skipped), sorted, paired even-odd, intervals shorter than 1e-9 dropped (`:63-95`).
- Samples per interval: `count = max(1, ceil(length / sampleDistance))`, evenly spaced including both ends, `sampleDistance = max(cell, min(stepoverDistance, R * 0.5))` (`:671`, `:550-579`). Each sample is rotated back and takes `queryHeightMapTopZ`; null samples are dropped.

**Per-point Z chain** (order matters, `:757-834`)
1. `splitSurfaceSegmentOnFloorChange`: split where `minCutZAtPoint` changes by more than 1e-9; chunks of fewer than 2 points dropped.
2. Order the chunks (below), reverse if chosen.
3. `applyGougeProtection(.., axialLeave)` (C).
4. `splitSegmentAtUnmachinableSurface`: drop points where `hasMachinableSurface(p, z)` is false; runs of fewer than 2 points dropped (J.4).
5. `z = max(z, minCutZAtPoint(p))`. `minCutZAtPoint = max(subtractFloor ?? effectiveBottom, tabTop)`.
6. `refineSurfacePathAtCliffs(points, scanPointZ, cell)` (`T/surfacePathCliffs.ts:47-110`): segments with `|dz| > tol` are sampled every `cell/2`; where the chord is more than `tol` below the required Z the worst point is inserted on the surface and both halves recurse, until length `<= cell/4` or depth 32. `tol = max(1e-6, cell/4)`.
7. `retainedCheck.splitPolyline` breaks the run where the cutter body would enter retained material (J.1).

**Point simplification**: none. Every surviving sample is emitted as one `cut` move (`toOpenCutMoves3D`, `:144-155`). The global `optimizeLinearMoves` merges only contiguous collinear moves that are both at constant and equal Z, same kind, same `feedScale`, with epsilon 1e-9 (`T/linearMoveOptimization.ts:19, 108-119`); a sloped straight run is never merged. Output density on a slope is one move per `sampleDistance`.

**Ordering and direction** (`:767-795`): within one scanline, greedy nearest endpoint: pick the remaining chunk whose nearer end is closest (XY) to the current position, reverse it when its far end is nearer. Scanlines are taken in increasing rotated Y. The result is zigzag; climb or conventional is not controlled. The first chunk of the first scanline is the one with the smallest rotated X, cut in increasing rotated X.

**Linking** (`:673-706`, `:822-831`, `transitionToCutEntry` in `T/pocket.ts:1298-1356`)
```
linkMaxDistance   = 2 * stepoverDistance          (XY distance)
linkSampleSpacing = max(cell, R * 0.5)
linkCushion       = max(cell * 0.5, 1e-3)
safeLink(from, to) = (no slope domain or both ends and the segment inside it)
                 and (no retained material or retainedCheck.segmentIsClear(from, to))   // exact, no cushion
                 and for interior samples i/steps, steps = max(1, ceil(lenXY / linkSampleSpacing)):
                       lerpZ + linkCushion >= safeToolTipZAt(sample)
transition(from, to):                             XY_ALIGN_EPS = 1e-6
  from == null                         -> rapid marker at (to.xy, safeZ), plunge to to.z
  same XY: dz < 0 -> one 'plunge'; dz > 0 -> one 'rapid'
  from at safeZ and to below safeZ     -> rapid XY at safeZ, 'plunge' down
  distXY <= linkMaxDistance && safeLink -> ONE straight 3D 'cut' move (keep-down link)
  otherwise                            -> rapid up to safeZ, rapid XY, 'plunge' down
```
- Before the transition, when below safe Z and the slope or retained check fails, an explicit `retractToSafe` is forced, because the same-XY branch skips the link check (`:824-830`).
- The link check does not include `axialLeave` in the required Z (parallel only; constant scallop does, F).
- The dispatcher appends one final rapid to safe Z (`T/finishSurface.ts:490-494`).

**Tabs**: not subtracted in XY. Inside a tab footprint grown by `tool.radius` the cut Z is clamped up to `tab.z_top` through `minCutZAtPoint`, and such points always count as machinable (`T/finishSurface.ts:375-392, 418-420`). After generation `applyTabsToEdgeRoute` also runs for `finish_surface` and `finish_surface_cleanup` (`T/generateOperation.ts:131-136`): it splits constant-Z `cut` moves across tab obstacles grown by `R + radialLeave` and adjusts vertical moves (`T/tabs.ts:493-570`); sloped cut moves pass through it unchanged.

**Feed assignment (exact)**. Moves carry no feed. `ToolpathMove = { kind, from, to, feedScale? }`; the post resolves the number per move (`T/feed.ts:37-47`, `E/gcode/postprocessor.ts:437-438`):
- `plunge` -> `op.plungeFeed || tool.defaultPlungeFeed`; `feedScale` ignored.
- `cut`, `lead_in`, `lead_out` -> `(op.feed || tool.defaultFeed) * (feedScale ?? 1)`.
- `rapid` -> G0.
- Parallel sets no `feedScale`. Therefore **every surface-following move and every keep-down link is a `cut` at full cut feed, including moves that descend steeply** (a cliff-refined drop down a wall is a near-vertical `cut`). Plunge feed applies only to the vertical `plunge` produced by the transition helper (from safe Z, or the same-XY step-down). No slope-dependent feed limit exists in any 3D finish strategy.
- Contrast: helix and ramp entries (rough only) are `lead_in` moves carrying `feedScale = min(1, plungeFeed / (cutFeed * |dz| / length))`, which caps the vertical component at the plunge feed (`T/entry.ts:212-221, 448-461`). That limiter is not applied to 3D cut moves.

**Warnings**: `surfaceHeightMapReduced`, `surfaceSilhouetteDegenerate`, `finishSlopeEmpty`, clamp-blocked (`appendClampBlockedWarnings`, `:855-858`), `debug`.

## E. Finish waterline

Files: `finishSurfaceWaterline.ts` (WL), `finishSurface.ts` (FS), `finishSurfaceParallel.ts` (FP), `pocket.ts`, `geometry.ts`, `scallopHeight.ts` (SH), `surfacePathCliffs.ts` (SC). All lengths are project units unless marked mm. `eps = WATERLINE_LENGTH_EPSILON_MM = 0.01 mm` converted to project units (WL:70, 1589). `DEFAULT_CLIPPER_SCALE = 10_000` (geometry.ts:38).

**Level selection (dispatcher, FS:240-364)**
- Stepdown: `finishScallopWaterlineStepdown(op, tool) ?? op.stepdown` (FS:240-242); must be finite and > 0 else `stepdownPositive` (FS:243).
- Scallop-derived Z increment (ball endmill only, else null): `spacing = 2*sqrt(2*R*h - h^2)`, `h = op.finishScallopHeight`, null unless `0 < h < R` (SH:27-31, 53-57); `stepdown = spacing * sin(deg2rad(op.finishSlopeMin ?? 30))`, `DEFAULT_WATERLINE_STEEP_SLOPE_DEGREES = 30` (SH:19, 60-65).
- `effectiveBottom = modelBottomZ + max(0, stockToLeaveAxial)`, then `max(.., deepest related-subtract bottomZ)` (FS:291-327). Axial leave moves only the bottom; no other Z offset of slices by axial leave found.
- `stepLevelTopZ = max(modelTopZ, max topZ of intersecting adds)` (FS:342-344).
- `generateStepLevels(top, bottom, sd)`: `cur = top; while (cur - sd > bottom) { cur -= sd; push }; push(bottom)` — top itself not included (pocket.ts:1358-1375).
- Waterline then adds `stepLevelTopZ`, `modelTopZ`, and every critical floor Z in `(effectiveBottom + 1e-9, stepLevelTopZ + 1e-9]`; sorted descending (FS:347-364). Deduped later by `z.toFixed(6)` key, `WATERLINE_ADAPTIVE_Z_KEY_DECIMALS = 6` (WL:144, 598-608).
- Critical floor Zs `criticalWaterlineFloorZs` (FS:73-102): triangle is horizontal when `|z0-z1| < 1e-6 && |z1-z2| < 1e-6` (`FLOOR_Z_TOLERANCE = 1e-6`, FS:57, 86); sum XY area per Z; merge descending buckets within 1e-6 (keeps lower Z, FS:137-150); keep Z when summed area `>= PI * toolRadius^2` (FS:98-99, 128-130). Sum is over disconnected regions (necessary, not sufficient).

**Contour source: mesh slice, then offset (not height-map iso-contours)**
- `sliceMeshAtZ(getMeshSliceIndex(mesh), clampedZ)` (WL:1638, 1696; meshSlicing.ts:155-167). Triangles with no vertex strictly above or none strictly below (`Z_EPS = 1e-8`) are skipped (meshSlicing.ts:17, 192), so the query is biased up: `sliceSampleEpsilon = max(|modelTopZ - effectiveBottom| * 1e-6, 1e-6)`; `clampedZ = z >= top - e ? max(bottom + e, top - e) : min(top - e, max(bottom + e, z + e))`; `z > top + e` returns empty (WL:1639, 1680-1700).
- Per polygon (>= 3 pts): RDP `simplifyClosedRing(ring, tol)`, `normalizeWinding(.., false)`, to Clipper ints, then `unionClipperPathsEvenOdd` (WL:460-488).
- `sliceAtZ` = mesh slice unioned with footprints of intersecting add features active at z (`bottomZ - 1e-9 <= z <= topZ + 1e-9`) (WL:1702-1715).
- `buildWaterlineLevels` (WL:610-637): iterate Z descending; `shadow = union(shadow, slice)` (cumulative, only grows: undercuts are never followed); `contourPaths = offsetClipperPaths(shadow, +toolOffset)`; raw slice kept in `sliceMaterialByZ`.
- The height map is used only for Z projection, safety lifts, slope mask, link checks and footprint area — never for contours.

**Tool contact offset by tool type**
- XY: `toolOffset = tool.radius + max(0, stockToLeaveRadial)` for every tool type (WL:1585-1586). No per-type XY formula (no effective-radius-at-depth for V or ball): not found.
- Z shift exists only through "project to target contact": active when `radialLeave <= 1e-9 && stockToLeaveAxial <= 1e-9` (WL:1812-1813) and (no intersecting adds, or ring source is `projectedCap`) (WL:2371-2372). Then per vertex (WL:2373-2388):
  `z = max(finite(safeToolTipZAt(p)) ? safeToolTipZAt(p) : ringZ(p), max(subtractFloorZ(p) ?? effectiveBottom, ball ? ring.z - R : -inf))`.
- `safeToolTipZAt` (FP:358-407) = max over height-map cells whose centre is at lateral `d <= R`: ball `cellZ - R + sqrt(R^2 - d^2)`; V-bit `cellZ - d * cot(vBitAngle/2)`; flat/other `cellZ`; `-Infinity` when no cell under the footprint. Neighbourhood `ceil(R / cellSize)` cells.
- Otherwise (any stock to leave) a coarse ring is cut at constant `ring.z` via `toClosedCutMoves/toOpenCutMoves` (WL:2509-2515).
- Height map: `buildHeightMap` rasterises each triangle at cell centres, max Z, `-Infinity` empty (FP:265-319), cached per bbox+cell (FP:334-351). Cell = `chooseHeightMapCellSize(bbox, min(R/3, 0.5*stepoverDistance))` (WL:1782-1784); `MAX_HEIGHT_MAP_CELLS = 1_000_000`, over it `cell *= sqrt(cells/1e6)` + `surfaceHeightMapReduced` (FP:230, 244-264).

**Slice decimation and vertex budget**
- `WATERLINE_SLICE_DECIMATION_TOLERANCE_MM = 0.005` (mm, converted) (WL:204, 1640-1644); 0 disables thinning.
- `DEFAULT_WATERLINE_SLICE_VERTEX_BUDGET = 12_000` vertices per single slice, counted after RDP and before the even-odd union (WL:248, 475-486). On exceed: that slice and all later ones return `[]`, level build breaks (WL:624), whole operation refused with `surface3dMeshTooDense {z, vertices, budget}` and zero moves (WL:1553-1566, 1777, 1888, 1924). `spent` is diagnostic only.

**Adaptive shallow-slope refinement** (`generateProjectedWaterlineLevels`, WL:789-1244)
- Enabled when `(op.waterlineAdaptiveRefinement ?? true) && regionFeatures.length === 0` (WL:1622, 1841). Disabled entirely under any region feature.
- `stepoverDistance = max(scallopSpacing ?? (op.waterlineMicroStepover > 0 ? it : (op.stepover ?? 0.5) * tool.diameter), eps)` (WL:1588-1598).
- `refinementGapThreshold = max(op.waterlineRefinementThreshold > 0 ? it : stepoverDistance, eps)` (WL:1599-1604).
- `tipStepdownDistance = max(op.waterlineTipStepdown > 0 ? it : (scallopStepdown ?? op.stepdown) / 2, eps)` (WL:1616-1621).
- Rings per band: `max(1, min(20_000, userMax > 0 ? floor(op.waterlineMaxRingsPerBand) : ceil(bboxDiagonal / spacing)))` (WL:1613-1615, 1850-1857).
- Gap metric `maxContourGap(A, B)`: Clipper XOR (non-zero), max over result polys of `2*area/perimeter` (WL:499-527).
- Relatedness of two rings (WL:737-750): same Clipper area sign AND (centroid(vertex mean) of one inside the other OR bbox overlap / smaller bbox area `>= WATERLINE_PROJECTED_MIN_BBOX_OVERLAP = 0.05`) (WL:145).
- For each adjacent coarse pair (upper i, lower i+1, both non-empty) (WL:1098-1213):
  1. Each upper path is matched to the related lower path of smallest `maxContourGap` (WL:752-774). Unmatched lower paths go to `forcedLocalTopPaths` (WL:1104-1110).
  2. Local-top test for upper paths with Clipper `Area > 0` (WL:1134-1166): `forced || (!hasHigherParent && (matchedLowerArea > upperArea * 1.3 || isCriticalFloorZ(upper.z)))`. `hasHigherParent`: some path of level i-1 with area ratio `<= WATERLINE_PROJECTED_PARENT_MAX_AREA_RATIO = 8` and related (WL:146, 776-787).
  3. Local top: the coarse ring is suppressed (WL:1170-1171); `peakZ = higher ? higher.z : upper.z`; tip stack run from the matched lower ring (grouped per lower, peakZ = max) or from the ring itself if unmatched (WL:1172-1199).
  4. Remaining matches: `emitProjectedBandFill(.., 'projectedBand', gapThreshold)` (WL:1201-1212).
- Band fill (WL:958-1018): skip if `gap <= minimumGap`; `band = lowerPath \ matchedUppers`; for `step = 1..maxRings`: `inward = offset(lowerPath, -step*spacing)`; nominal `z = lower.z + (upper.z - lower.z) * clamp01(step*spacing / gap)`; ring = `inward ∩ band` minus add footprints; stop on empty. Per-vertex Z: `lower.z + (upper.z - lower.z) * dLower / (dLower + dUpper)` (boundary distances, WL:679-693), or `dLower / max(gap, eps)` when no upper.
- Tip stack `processTipStack(base, baseZ, peakZ)` (WL:1020-1096): climb by `tipStepdownDistance`, slice real mesh contours at `nextZ` (at the peak: `max(curZ + eps, peakZ - eps)`), band-fill base to related contours with source `projectedCap` and `minimumGap = eps`; unrelated/empty: band-fill with no upper, then terminal cap.
- Terminal peak coverage `emitProjectedCapTerminal(path, z)` (WL:884-956): requires centroid inside the cap ring and inside mesh material at `z - eps`. If projecting to target contact: emit the ring, then inward offsets `-(step*spacing)` until collapse (flat `z`, later replaced by contact Z). Always ends with a tiny closed triangle at the centroid, half-size `max(2, round(eps * 10_000))` Clipper units, clipped to the cap ring.
- Budget (WL:1834-1895): dry run sums `demandArea` (band areas; cap disc areas only when projecting). `budgetArea = WATERLINE_REFINEMENT_COVERAGE (= 2) * finiteCells * cell^2` (WL:128, 584-591, 1883-1884). If `demand > budget`: `effectiveStepover = stepoverDistance * demand / budget`, warning `waterlineRefinementCoarsened`. Real pass reuses slice caches. Hard cap `WATERLINE_PROJECTED_MAX_TOTAL_RINGS = 20_000` inserted rings -> `waterlineRefinementTruncated` (WL:143, 837-846, 1944-1949).
- Merge (WL:1896-1912): coarse rings matching a suppressed ring (`|dz| <= eps` and `maxContourGap <= max(eps, 0.25*stepoverDistance)`, WL:1246-1260) are removed; projected levels (those with `source`) appended; sort Z descending.

**Flats / plateaus**: no dedicated flat-area pocketing. A plateau is cut by (a) a critical floor level ring and (b) local-top detection via `isCriticalFloorZ(upper.z)` leading to the tip stack and terminal cap fill (WL:1154-1166, 1858-1864). Inward cap fill only happens with zero stock (WL:903). Plateaus smaller than `PI*R^2` get nothing extra.

**Mesh-safe projected bands (intersecting add features present)**
- Refinement input is rebuilt from mesh-only slices (WL:1771-1774); band/cap rings are differenced against add footprints active at z, offset by `toolOffset` (WL:816-828).
- Safety map = height map with add tops stamped in (WL:276-319, 1800).
- Lift (WL:2390-2409), when not contact-projecting and (adds present or ring is projected): `z = max(baseZ, safeMeshZ + clearance)`; `safeMeshZ = safeToolTipZAt(safetyMap)` with adds, else the raw cell value; `clearance = 0.5*stepoverDistance` with adds and not near the mesh boundary; coarse rings near the mesh boundary are not lifted. Near = `|dist(p, meshSlice) - toolOffset| <= max(1.5*stepover, 0.15*R, 1e-5)` (WL:2359-2364).
- `splitContourByTargetMeshSafety` (WL:1477-1541, 2418-2431): densify at `max(1e-5, min(stepover/2, R/4))`; vertex safe when `safeToolTipZ` non-finite, or `<= z + max(1e-5, 0.05*R)`, or near mesh boundary; unsafe vertices removed, remainder becomes open runs.
- Projected ring dropped when every vertex is lifted by more than `eps` (WL:2456-2463). Non-contact projected rings are densified at `stepover/2` (WL:2410-2413).
- Every projected/contact ring passes `refineSurfacePathAtCliffs` (WL:1455-1475; SC:47-110): segments with `|dz| > max(1e-6, cell/4)` sampled every `cell/2`; worst point more than `cell/4` under required Z is inserted and both halves recursed; stop at length `<= cell/4` or depth 32.

**Region / silhouette clipping, per ring, in order (WL:2205-2273)**; rings are clipped as open polylines (closed ring + repeated start), fragments stitched, re-closed if endpoints coincide (WL:330-444):
1. Region: `compositeAllowed = resolveRegionDomainCentre(silhouette, regionMask, toolOffset)` — include and exclude entries both dilated by `toolOffset`, ordered composition, result intersected with silhouette (WL:1624-1635; regionDomain.ts:100-125). Keep inside.
2. Only with intersecting adds: envelope `offset(union(silhouette), toolOffset + 1e-3)` (WL:1725-1727), then `trimOpenContourCaps` removes `2*toolOffset` (projected: `max(2*toolOffset, 4*stepover)`) from each open end (WL:1266-1316, 2218-2224).
3. Containing-subtract pocket active at ring Z (only when the union of related subtracts contains the silhouette) + same trim (WL:1745-1768, 2235-2249).
4. Difference against `buildProtectedFootprintPaths` at ring Z (feature expansion `toolOffset`, clamp `tool.radius`, tabs excluded, `protectBelowBottom: true`) (WL:2103-2124, 2259-2265).
5. Intersect with slope domain if any (WL:2268-2269).
- No silhouette clip without intersecting adds or regions.

**Ordering (WL:1977-2078, 2173-2195)**
- Flatten to ring entries; single-link union-find clustering on bbox IoU `>= CLUSTER_IOU_THRESHOLD = 0.5` (O(n^2)) into "columns".
- Inside a column: real rings Z descending, then projected rings Z ascending. Columns holding any real ring come before projected-only columns (stable).
- Next column = the one whose first ring's first vertex is nearest (XY) to the current position; first column = input order.

**Linking and entry**
- Closed ring is rotated to the vertex nearest the current XY (`rotateContourToNearestEntry`, pocket.ts:1892), then, when no slope domain, its first vertex is replaced by the current XY if within `entrySnapTolerance = min(max(eps, 0.5*stepover), max(eps, min(0.25*R, 0.25 mm)))` (WL:1428-1447, 2136-2143, 2353-2356).
- `transitionToCutEntry(moves, pos, entry, safeZ, maxLink, slopeSafeLink)` (pocket.ts:1298-1356), `XY_ALIGN_EPS = 1e-6` (pocket.ts:405):
  - same XY: `dz < 0` -> one `plunge` move; `dz > 0` -> `rapid`; no retract.
  - at safe Z and target below: `rapid` XY at safe Z, then `plunge`.
  - XY distance `<= maxLink` and link check passes: one straight 3D `cut` move (may descend or climb).
  - else `rapid` to safe Z, `rapid` XY, `plunge`.
- `maxLink = columnLinkDistance = max(eps, min(1.5*stepover, 0.5*R))` only for the first run of a contour when the previous ring in the column emitted a cut and no protected footprint exists at this Z; otherwise 0 (WL:2144-2147, 2450, 2501, 2508).
- Forced retract before the transition when: entry within `toolOffset + R + 1e-6` of an intersecting-add footprint (WL:2167-2171, 2474-2480); slope link check fails (domain containment + sampled every `cell/2`, `z + eps >= safeToolTipZAt`) (WL:1801-1811, 2481-2483); retained-material `segmentIsClear` fails (WL:2487-2494).
- Skipped runs: open run length `<= max(0.5*toolOffset, stepover)` (WL:2453); open projected fragment `<= max(2*toolOffset, 2*stepover)` (WL:2414).
- `simplifyContiguousCutMoves` merges collinear contiguous cuts (normalised cross `<= 1e-4`, same source); skipped under a slope domain (WL:1345-1377, 2517).
- Dispatcher appends one final rapid to safe Z (FS:490-494).

**Cut direction**
- `direction = op.cutDirection ?? 'conventional'` (WL:1587).
- Tool side is decided geometrically, not from winding (WL:2284-2331): 7x7 samples over the contour bbox; of those inside the ring, `toolInside = inMaterial*2 < inRing` against the raw slice at that Z (false when the slice is empty or contour < 3 pts; projected Zs have no stored slice, so they default to tool-outside).
- `applyContourDirectionBySide(contours, direction, 'tool-outside', closed, sourceRingClockwise, toolInside)` (WL:2339-2346; geometry.ts:263-325): `wantClockwise = toolInside ? climb : !climb`; closed rings re-wound; open fragments reversed when the source ring's winding differs.

**Feed assignment** (`effectiveFeed`, feed.ts:37-47; postprocessor.ts:437-438)
- `kind === 'plunge'` -> `op.plungeFeed || tool.defaultPlungeFeed`. `cut`/lead -> `(op.feed || tool.defaultFeed) * (feedScale ?? 1)`. `rapid` -> no feed.
- Waterline sets no `feedScale`. Therefore every `cut` move that descends in Z (contact-projected rings, band rings, cliff-refined vertices, keep-down column links) runs at full cut feed. Plunge feed applies only to the vertical `plunge` moves made by `transitionToCutEntry` (same-XY step-down, or descent from safe Z). No slope-dependent feed reduction: not found.

**Retained material / neighbours**
- `retainedCheck` (FS:431-442, built from containing adds; waterline uses expansion 0): each run is split by `splitPolyline` at the emitted Z (WL:2439-2448); links checked by `segmentIsClear` (WL:2487-2494).
- Intersecting adds are treated as targets (walls are finished) (WL:1653-1660); other features/clamps are protected footprints. Tabs are not protected here (`includeTabs: false`).

**Warnings**: `surface3dMeshTooDense`, `finishSlopeEmpty`, `waterlineRefinementCoarsened {requested, effective}`, `waterlineRefinementTruncated {rings}`, `surfaceHeightMapReduced`, clamp-blocked (`appendClampBlockedWarnings`, WL:2098-2101), max cut depth (`checkMaxCutDepthWarning`, WL:2134), `debug`. Dispatcher: `finishSlopeInvalid`, `finishNeedsModel`, `targetsNotFound`, `finishNotMesh`, `noToolAssigned`, `toolDiameterPositive`, `finishScallopHeightOutOfRange`, `stepdownPositive`, `surface3dLoadFailed`, `surface3dStockToLeaveTooLarge`, `finishNoDepthInPocket`, `surface3dNoStepLevels` (FS:165-373).

**Y-down-specific**
- Toolpath coordinates are Y-down: export does `dy = origin.y - point.y` (gcode/utils.ts:33-34). `isClockwise = signedArea < 0` is numeric (geometry.ts:200-214), so "CW" in the direction table is visually CCW on the machine. Re-derive the table `tool-inside+climb => CW`, `tool-outside+conventional => CW` (geometry.ts:306-312).
- `normalizeWinding(ring, false)` on slice polygons before the even-odd union (WL:473).
- Clipper `Area(path) > 0` used as "outer ring" (WL:1137-1138) and area-sign equality in relatedness (WL:740); sign flips if a port mirrors Y before Clipper.
- `sourceClockwise` hint for open fragments (WL:2287-2290).
- Orientation-free: slice-material side test, IoU clustering, offsets by signed delta (positive = grow).

## F. Finish constant scallop

Files: `finishSurfaceConstantScallop.ts` (CS), `constantScallopField.ts` (CF). No Z levels are used (FS:346).

**Spacing and grid resolution** (CS:607-626)
- `spacing = finishScallopSpacing(op, tool) ?? (op.stepover ?? 0.5) * tool.diameter`; scallop form `2*sqrt(2*R*h - h^2)`, ball only (SH:27-31, 53-57). Non-positive/non-finite -> `stepoverRatioRange`, no moves.
- `requestedCell = max(1e-6, min(R/5, spacing))`; `cell = chooseHeightMapCellSize(..)` (cap `MAX_HEIGHT_MAP_CELLS = 1_000_000`, FP:230-264). If `cell > spacing + 1e-9` -> `constantScallopResolutionTooCoarse {spacing, cellSize}`, no moves.

**Domain** (`resolveDomain`, CS:555-592): `silhouette` (union over model features) -> `resolveRegionDomainCentre(silhouette, regionMask, R + radialLeave)` -> intersect slope domain if any -> minus `buildProtectedFootprintPaths` (feature expansion `R + radialLeave`, clamp `R`, no tabs). The silhouette itself is not inset: tool centre runs up to the silhouette edge. Empty -> `constantScallopEmpty` (unless `finishSlopeEmpty` already present).

**Cutter-location grid** (`buildCutterLocationGrid`, CS:101-138): same lattice as the height map; samples at cell centres `origin + (i + 0.5) * cell`. `valid` = even-odd scanline fill of the domain at each row's centre Y (half-open crossing rule `a.Y <= y < b.Y`, CS:71-99) AND `safeToolTipZAt` finite. `cutterLocationZ = safeToolTipZAt(x, y) + max(0, stockToLeaveAxial)`.

**Geodesic distance field** (`buildGeodesicDistanceField`, CF:184-195)
- Seeds: every valid cell with any of its 8 neighbours invalid or off-grid; distance 0 (CF:133-158). No seed -> null -> `constantScallopEmpty`.
- Dijkstra with a binary heap, decrease-key, ties broken by lower cell index (deterministic) (CF:51-131).
- Neighbourhood: 16 offsets = 8-connected + the 8 knight moves `(±1,±2), (±2,±1)` (CF:44-49). Knight moves do not check the cells they pass over.
- Edge weight: `hypot(cell * hypot(dx, dy), clZ[to] - clZ[from])` (3D length on the CL surface); relax only if `candidate + 1e-12 < distance[to]` (CF:160-182).

**Level-set extraction** (`extractConstantDistanceContours`, CF:365-384): marching squares.
- Cell corners are four adjacent cell centres (TL, TR, BR, BL order, CF:246-262); a cell is skipped if any corner is invalid or infinite.
- Levels `k * spacing` for `k = max(1, ceil(min/spacing)) .. floor(max/spacing)` (CF:250-254); corner bit set when `value >= level`; linear interpolation along edges, `t = 0.5` when range `<= 1e-12`, clamped to [0,1] (CF:197-207).
- Saddles (masks 5, 10) resolved by `mean(values) >= level` (CF:219-237, 269).
- Joining: endpoints hashed with `tolerance = max(cell * 1e-7, 1e-9)` (`round(coord / tolerance)`); open chains walked first (start at degree-1 endpoints), then loops; closed needs >= 3 points, open >= 2 (CF:281-343, 377).
- Sort by (level, minY, minX, closed first, point count) (CF:345-363).
- Level 0 is not extracted from the field: the domain polygons themselves are added as closed "boundary" contours (CS:140-149, 196).

**Lifting to passes** (`emitContours`, CS:488-553)
- Densify each contour to segments `<= cell` (CS:216-230, 510).
- `splitByDomain` (CS:232-265): boundary contours pass whole; others split wherever a vertex is outside the domain or a segment leaves it (exact Clipper open-path difference).
- `liftFragment` (CS:267-311): per vertex `z = max(safeToolTipZAt + axialLeave, minCutZAtPoint(p))`. The pass is broken (not clamped) when: `safeToolTipZAt` non-finite; `!hasMachinableSurface(p, surfaceZ + axialLeave)`; or the floor value changes by `> 1e-9` between consecutive vertices. Then `refineSurfacePathAtCliffs` (SC:47-110).
- `minCutZAtPoint = max(subtractFloor ?? effectiveBottom, tabTop)` (FS:386-392). `hasMachinableSurface = insideTabFootprint || liftedZ >= subtractFloor - 1e-6` (`UNMACHINABLE_SURFACE_EPSILON = 1e-6`, FS:159, 418-420).
- Retained material: each lifted piece split by `retainedCheck.splitPolyline` (CS:523-527).

**Ordering and linking**
- Planned order (level, minY, minX) (CS:182-201) is only the tie-break/start; actual order is greedy nearest-*point* (3D squared distance from current position to any vertex of each remaining piece), starting with the first planned piece (CS:461-486). Level order is not preserved.
- `presentToCutter` (CS:328-345): closed loop rotated to its nearest vertex; open piece reversed when its far end is nearer.
- `LINK_REACH_IN_SPACINGS = 12` -> `linkMaxDistance = 12 * spacing` (XY distance) (CS:385, 505).
- Link check (CS:399-425): both ends inside the domain and segment stays inside; `retainedCheck.segmentIsClear`; interior samples every `max(cell, 0.5*R)` must satisfy `zLink + cushion >= safeToolTipZAt + axialLeave`, `cushion = max(0.5*cell, 1e-3)`; non-finite samples skipped.
- If the cutter is below safe Z and the check fails: `retractToSafe` first; then `transitionToCutEntry(.., linkMaxDistance, check)` (CS:538-541). No retract after a pass; the dispatcher retracts once at the end.

**Cut direction** (CS:163-214): per level, `toolInside = (containment depth of contour[0] among same-level contours is even)`; `applyContourDirectionBySide(points, direction, 'tool-inside', closed, undefined, roles)`; `op.cutDirection` undefined behaves as conventional. Open fragments have no winding hint (their own signed area is used), and `presentToCutter` may reverse them afterwards — climb/conventional is not guaranteed on open pieces.

**Feeds**: all pass moves and keep-down links are `cut` -> cut feed, including descending ones (no `feedScale`); only the vertical `plunge` from `transitionToCutEntry` uses plunge feed (feed.ts:37-47).

**Caps/constants**: `MAX_HEIGHT_MAP_CELLS = 1_000_000`; `LINK_REACH_IN_SPACINGS = 12`; relax epsilon `1e-12`; join tolerance `max(cell*1e-7, 1e-9)`; `MAX_SLOPE_RECTANGLES = 50_000` (slope). No cap on level count or contour count: not found.

**Warnings**: `stepoverRatioRange`, `constantScallopResolutionTooCoarse`, `constantScallopEmpty`, `surfaceHeightMapReduced`, clamp-blocked (CS:580-583), slope warnings (F2), plus dispatcher refusals listed in E (no `stepdownPositive`).

**Y-down-specific**
- Winding table in `applyContourDirectionBySide` (numeric CW in Y-down coordinates) and `isClockwise` on open fragments.
- Marching-squares corner order and `edgePairs` table assume rows increase with +Y numerically; segment orientation is discarded by joining, so only the final winding normalisation matters.
- `plannedSort`/`compareContours` use numeric min Y — a Y flip changes the start piece and so the deterministic order.
- Orientation-free: Dijkstra, containment depth, domain fill.

## F2. Slope filter (finishSurfaceSlope.ts)

File: `finishSurfaceSlope.ts` (SL). Used by waterline (WL:1792-1801), constant scallop (CS:570-576) and parallel.

**Bounds semantics** (`surfaceSlopeRange`, SL:32-39): both `finishSlopeMin`/`finishSlopeMax` undefined -> no filter (null). One missing -> min 0 / max 90. Valid only if both finite numbers and `0 <= min <= max <= 90`; otherwise `'invalid'` -> `finishSlopeInvalid` and zero moves (SL:58-61; FS:165-167). Degrees from horizontal; inclusive with `±1e-8` (SL:83).

**Slope computation** (SL:62-84): on the cutter-location surface, not the raw mesh. `cl[cell] = toolTipZAt(cell centre)` for cells with a finite height (callers pass `safeToolTipZAt`, no axial leave). Per axis: `d = max(|cl[i] - cl[i-1]|, |cl[i+1] - cl[i]|) / cell` (larger one-sided difference; a side beyond the map edge contributes 0; a NaN interior neighbour makes the cell NaN = ineligible). `slopeDeg = atan(hypot(dx, dy)) * 180/PI`. Cell eligible when finite and within range.

**Mask to polygons** (SL:85-118): row runs of eligible cells become rectangles on cell *edges* (`origin + col*cell`), vertically merged when the next row has the identical `[start, end)` run; `MAX_SLOPE_RECTANGLES = 50_000` -> `finishSlopeTooComplex`, empty domain. `unionClipperPaths`; empty -> `finishSlopeEmpty`. One-cell resolution, no dilation by cutter radius.

**Domain composition** (`intersectSurfaceSlopeDomain`, SL:122-129): `resolveRegionDomainCentre(domain, includeMask(slope), 0)` = `slope ∩ domain`. Waterline: `domain = compositeAllowedForRegion ?? modelSilhouettePaths` (WL:1794-1795); empty -> `finishSlopeEmpty`, no moves.

**Domain check** (`createSurfaceDomainCheck`, SL:161-211): `containsPoint` = even-odd over all paths via edge index; `segmentStaysInside` = true if the segment's bbox meets no edge bbox, else exact Clipper open-path difference (subject non-zero, clip even-odd) must be empty; `linkInside = both endpoints inside && segmentStaysInside`.

**Links across filtered regions**
- Waterline: rings are clipped to the slope domain last, as open polylines (WL:2268-2269). A link is allowed only if `linkInside` and the linear Z interpolation stays `>= safeToolTipZAt - eps` at samples every `cell/2` on the add-stamped map (WL:1801-1811); otherwise retract to safe Z (WL:2481-2483) and the same check is passed into `transitionToCutEntry`. Under a slope domain the entry snap and collinear simplification are disabled (WL:2355, 2517).
- Constant scallop: the slope domain is part of the composed domain; passes split by `splitByDomain`; links refused unless inside the domain (CS:409), else retract/rapid/plunge.
- No "bridge over the filtered gap at feed" behaviour: not found. A filtered region is always crossed at safe Z.

**Y-down-specific**: none in the slope maths (absolute differences, axis-symmetric). Rectangle vertex order `(x0,y0),(x1,y0),(x1,y1),(x0,y1)` is winding-neutral after the union.

## G. Scallop height and stepover (`T/scallopHeight.ts`)

- `scallopHeightToSpacing(R, h) = 2 * sqrt(2*R*h - h^2)`; null unless `R > 0`, `0 < h < R`, both finite (`:27-31`).
- `spacingToScallopHeight(R, s) = R - sqrt(R^2 - s^2/4)`; null unless `R > 0`, `0 <= s < 2R`, both finite (`:34-38`).
- `finishScallopSpacing(op, tool)`: **ball endmill only**; otherwise null and the stepover ratio is used. `op.finishScallopHeight` of `undefined` or `0` means not configured (`:40-57`).
- A configured height that is out of range on a ball endmill refuses the operation: `finishScallopHeightOutOfRange` (`T/finishSurface.ts:231-239`).
- Waterline coarse Z increment: `spacing * sin(op.finishSlopeMin ?? 30 deg)`, `DEFAULT_WATERLINE_STEEP_SLOPE_DEGREES = 30` (`:19, 60-65`).
- The formula is the flat-surface cusp. Parallel applies it as XY spacing, so the real cusp grows with slope (spacing along the surface is `s / cos(slope)`); only constant scallop holds it.

## H. Rough surface (`T/roughSurface.ts`, `T/surfaceStepdown3d.ts`)

Flat-endmill model throughout: each level is a 2D region cleared at one Z, built from mesh slices. No height map. The shared resolver's per-level pseudo-code is in I.2; this section adds what is specific to roughing and the constants.

**Validation, in order** (`surfaceStepdown3d.ts:302-364`): `surface3dNeedsModel`, `targetsNotFound`, `surface3dNotMesh`, `noToolAssigned`, `toolDiameterPositive`, `stepoverRatioRange` (ratio must be in (0, 1]).

**Scalars** (`:417-434`)
```
radialLeave = max(0, stockToLeaveRadial);  axialLeave = max(0, stockToLeaveAxial)
initialInset      = R + radialLeave
stepoverDistance  = diameter * stepoverRatio;  effectiveStepover = max(stepoverDistance, 1e-4)
maxLinkDistance   = 1.5 * stepoverDistance
direction         = op.cutDirection ?? 'conventional'
decimationTol     = clamp(0.01 * R, 0.002, 0.02)
safeZ             = stock.thickness + max(0, meta.operationClearanceZ)      (K)
stockTop          = max(modelTopZ, stock.thickness)
effectiveBottom   = max(modelBottomZ + axialLeave, modelFloorZ + axialLeave)   (J.4)
```

**Level generation** (`:540-577`)
- `generateStepLevels(stockTop, effectiveBottom, op.stepdown)`: `cur = top; while (cur - sd > bottom) { cur -= sd; push }; push(bottom)` (`T/pocket.ts:1358-1376`). The top itself is never a level; the last step can be arbitrarily thin.
- Critical levels, each `+ axialLeave`: flat mesh Zs whose summed horizontal-triangle area is `>= PI * initialInset^2` (triangle is flat when both `|dz| < 1e-6`; buckets merged within `Z_TOLERANCE = 1e-6`, keeping the lower Z); every related subtract's `bottomZ`; tops of non-target adds meeting the envelope when below `stockTop - 1e-6`.
- Merge, dedupe within 1e-6 (keep the lower), filter to `[effectiveBottom - 1e-9, stockTop + 1e-9]`. None: `surface3dNoStepLevels`.

**Envelope (the tool-centre outer boundary)** (`:436-486, 597-621`)
- `envelope(shift) = offset(union(silhouettes), 2 * initialInset + max(1e-4, OUTER_WALL_MARGIN = 1e-3) + shift)`, then the region mask via `resolveRegionDomainArea(.., mask, initialInset)`. Empty: `surface3dDegenerateBoundary`.
- So the band around the model is exactly wide enough for one outer-wall pass: after the later inset by `initialInset`, the tool centre can sit between `initialInset` and `initialInset + ~1e-3` from the silhouette. Roughing does **not** clear the stock around the model beyond that ring.
- `shift = 2 * appliedDecimation`, cached per Clipper-quantised shift.
- `rough_surface` with a finite `modelFloorZ` (related subtract or containing add) uses the cumulative mesh section at the floor level instead of the stored silhouette as the footprint (`useModelFloorEnvelope`, `:597-621`), then intersects with the active subtracts per level.

**Per-level region** (`:706-891`), levels top-down
```
protectionZ = z - axialLeave                         // slice is taken at the surface the tip must stay above
slice       = closed section of the target mesh at protectionZ + eps, decimated, even-odd union (J.6)
appliedDecimation = running max of measured deviation (targets and neighbours)
outline     = envelope(2 * appliedDecimation)  [ intersect union(subtracts with z >= bottomZ - 1e-9) ]
vertex budget: |slice| + |protectedAbove| + |surrounding| + |retained| + |neighbour| > 50_000
               -> whole operation refused, surface3dMeshTooDense {z, vertices, budget}
protected   = union(protectedAbove, slice, modelKeepOut(z), surrounding 2D protection, retained, neighbour keep-out)
open-only slice (no closed polygon, openChainCount > 0): protected += stored silhouette; warn surface3dOpenMesh once
clearable   = outline - protected
clearable   = offset(offset(clearable, -(1e-3 + appliedDecimation)), +1e-3)       // sliver clean + decimation margin
baseRegions = polytree(clearable);  insetRegions = buildInsetRegions(base, initialInset)
insetRegions empty -> level skipped (surface3dFloorCollapsed {z} when it was a critical level)
shadow accumulation:
  sliceArea > 0.95 * silhouetteArea, or open-only  -> protectedAbove += modelKeepOut(z) or stored silhouette
  else if slice non-empty                          -> protectedAbove += slice
```
- Overhang shadow: `protectedAbove` only grows, so a level never clears under anything the mesh occupied at a higher level (undercuts are left). The 0.95 rule swaps the slice for the whole footprint once the section is nearly the full silhouette.
- `DEFAULT_SURFACE_3D_SLICE_VERTEX_BUDGET = 50_000` (`:165`). The waterline counterpart is `DEFAULT_WATERLINE_SLICE_VERTEX_BUDGET = 12_000` per single slice (`T/finishSurfaceWaterline.ts:248`).
- No levels at all: `surface3dNoLevels` (non-fatal, zero moves).
- Neighbour models (non-targets) are protected by their own cumulative sections from their top down; candidates are models whose silhouette box meets the envelope box grown by `tool.diameter` (`:275-300, 693-697`).

**Emission per level** (`roughSurface.ts:224-540`)
- Keep-down link domain: `offset(clearablePaths, -R)`; a link is allowed when both ends and samples every `max(R * 0.5, effectiveStepover * 0.25)` (and at least every `length * 1e-3`) are inside (`:228-233`; `T/modelProtection.ts:362-384`). Longer than `maxLinkDistance` or failing: retract, rapid, re-enter.
- Regions ordered greedy nearest to the current XY (`orderRegionsGreedy`).
- Entry: `createEntryPolicy(op, diameter, regions)` per region (plunge, helix or ramp against this level's own regions, with fallback warnings `entryStrategyFallback`). Every entry starts from the global safe Z; the previous level's floor is deliberately not trusted (`:270-284`).
- Pattern, from `areaCoverage(effectivePocketPattern(kind, pocketPattern))`:
  - `offset`: `cutOffsetRegionRecursive(.., effectiveStepover, .., direction, safeLinkCheck, 'outer-first', ..)` (`:399-420`): concentric insets of the region, outermost ring (the wall-adjacent one) first.
  - `seeded_offset`: `planSeedCircles(region, seedStart, effectiveStepover, 2R, radialLeave)`; full circles innermost first, one stack per open area, each stack preceded by a retract; then the ring tree with the seed islands excluded (`:466-534`). No plan: plain offset.
  - `parallel` (raster): the level boundary contours first (direction applied), then `buildPocketParallelSegments(regions, effectiveStepover, pocketAngle)`, greedy nearest (`:286-356`).
  - `trochoidal`: per-level plan; a failed level aborts the whole operation (`:379-382, 547-556`).
- Feed: `applyLevelFeed` once per level sets `feedScale` on cut moves (slot feed or engagement-based reduction, `:179-191`); plunges take plunge feed; helix and ramp entries are `lead_in` with the plunge-limited `feedScale` (D).
- Corner options: `roundOutsideCorners` (fillet radius from `cornerSmoothingRadius`, island join round instead of miter), `roundLinkCorners` (tangent S-links), `cleanWallCorners`, XY leads only when the pass leaves no radial stock.
- End: retract to safe Z; bounds from all moves; `stepLevels` sorted descending.

**Machining order** (`:95-134`): `feature_first` with more than one target, and every per-feature part still holding a mesh, generates each target separately and merges the blocks nearest-first; otherwise all targets are one surface and levels run top-down (`level_first`). Trochoidal multi-target is all or nothing.

**Tabs**: roughing gets `applyTabWarnings` only; no tab motion is applied to `rough_surface` (`T/generateOperation.ts:129`; `isSupportedTabOperation` excludes it, `T/tabs.ts:314-320`). Tabs are instead an XY keep-out per level: `buildProtectedFootprintPaths` includes each tab's footprint (`tabExpansion: 0`) at levels inside the tab's `[z_bottom, z_top]` span (`surfaceStepdown3d.ts:761-773`, J.3), and the later `initialInset` erosion keeps the cutter off it.


## I. Cleanup (finishSurfaceCleanup.ts)

Entry: `generateFinishSurfaceCleanupToolpath(project, operation)` (finishSurfaceCleanup.ts:639). Flat-tool 2.5D pass over a mesh: one wall pass per "wall column" at its deepest Z, plus floor clearing on flat mesh levels. No height map; everything is Clipper at `DEFAULT_CLIPPER_SCALE = 10_000` (geometry.ts:38).

**Inputs read from the operation:** `target.featureIds` (>=1 STL model; closed region features become a mask), `toolRef`, `stepover` (ratio, must be in (0,1]), `stockToLeaveRadial/Axial`, `finishWalls`, `finishFloor`, `cutDirection` (default `'conventional'`), `pocketPattern`, `pocketAngle`, `roundOutsideCorners`, `roundLinkCorners`, `entryStrategy`/`entryHelixDiameterPercent` (seed start radius only), `pocketSlotFeedPercent`, `pocketFeedReduction`. `operation.stepdown` is NOT used.

### I.1 Levels: the "32 internal levels"
- `CLEANUP_SAMPLE_LEVEL_COUNT = 32` (finishSurfaceCleanup.ts:72). Stepdown handed to the resolver:
  `stepdown = max((modelTopZ - effectiveBottom) / 32, 1/10_000)` (:103-106, passed as `resolveStepdown` at :643-646).
- Ladder: `generateStepLevels(stockTop, effectiveBottom, stepdown)` with `stockTop = max(modelTopZ, project.stock.thickness)` (surfaceStepdown3d.ts:523, 540). `generateStepLevels` (pocket.ts:1358-1376): `cur = top; while (cur - step > bottom) { cur -= step; push(cur) }; push(bottom)`. So the first level is `stockTop - step`, never `stockTop`, and there are MORE than 32 levels when stock stands above the model top (32 divides model height, the ladder starts at stock top).
- Critical levels merged in (surfaceStepdown3d.ts:541-570), each `+ axialLeave`:
  - flat mesh Zs: sum area of triangles with `|z1-z2|<1e-6 && |z2-z3|<1e-6` per Z (:407-413), merged within `Z_TOLERANCE = 1e-6` keeping the lower Z (:229-242), kept when `area >= PI * initialInset^2` (:214-216, 554-556);
  - `subtract.bottomZ` of every related subtract (exempt from the area bound) (:541);
  - tops of non-target adds whose footprint intersects the envelope, only if `< stockTop - 1e-6` (:561-563; retainedMaterial.ts:125-139).
- Final: `dedupeZLevelsDescending(step ∪ critical)` (merge within 1e-6, keep min) filtered to `[effectiveBottom - 1e-9, stockTop + 1e-9]` (:569-570). `isCriticalFloorLevel = critical.some(sameZ)` (:849).

### I.2 Shared resolver `resolve3DSurfaceStepdown` (surfaceStepdown3d.ts:302)
Constants: `initialInset = tool.radius + radialLeave` (:431); `stepoverDistance = tool.diameter * stepover`; `effectiveStepover = max(stepoverDistance, 1e-4)` (:428-434); `maxLinkDistance = 1.5 * stepoverDistance` (:429); `safeZ = getOperationSafeZ` (:427); `OUTER_WALL_MARGIN = 1e-3` (:111).
```
effectiveBottom = modelBottomZ + axialLeave                       (:419)
modelFloorZ = min(relatedSubtracts.bottomZ)  | containing-add top | -inf   (:500-512, see J.4)
effectiveBottom = max(effectiveBottom, modelFloorZ + axialLeave)  (:514)
envelope(shift) = offset(union(model silhouettes), 2*initialInset + max(1e-4, 1e-3) + shift)   (:461-468)
                  then region mask via resolveRegionDomainArea(paths, mask, initialInset)
for z in levels (descending):                                     (:706-891)
  protectionZ = z - axialLeave
  slice = target mesh section at protectionZ (decimated, see J.6)
  appliedDecimation = running max(section.deviation, neighbour deviations)
  outline = envelope(2 * appliedDecimation)
  if relatedSubtracts: outline ∩= union(subtracts with z >= bottomZ - 1e-9)   (:719-739)  // top not a bound
  protected = protectedAbove ∪ slice ∪ buildProtectedFootprintPaths(...) ∪ retained ∪ neighbourKeepOut
  if slice has only open chains: protected ∪= model footprint; warn surface3dOpenMesh once
  clearable = outline − protected
  clearable = offset(offset(clearable, −(1e-3 + appliedDecimation)), +1e-3)   (:834-838)
  baseRegions = polytree(clearable); insetRegions = buildInsetRegions(base, initialInset)   (:847-848)
  push level if insetRegions non-empty (else surface3dFloorCollapsed when critical)
  protectedAbove ∪= (sliceArea > 0.95*silhouetteArea || open-only) ? modelFootprint : slice   (:870-890)
```
`useModelFloorEnvelope` is `rough_surface` only (:597), so cleanup always uses the stored-silhouette envelope. `insetRegions` are tool-centre regions: outer inset by `initialInset`, islands grown by it, miter joins (pocket.ts:1418-1437). Returned `decimationTolerance` is the measured `appliedDecimation`, not the ceiling (:906).

### I.3 Target footprint per level (finishSurfaceCleanup.ts:667-708)
`targetFootprint(z) = union(modelFootprint ∪ relatedSubtract paths with bottomZ-1e-9 <= z <= topZ+1e-9 ∪ intersecting-add paths in the same Z test)`. `relatedIntersectingAddFeatures` is called WITHOUT `excludeContainingAddFeatures`, so containing adds count (:684-690).

### I.4 Wall paths: "deepest retained" per column (:510-604)
```
probe = tool.radius + radialLeave + WALL_PROBE_EPSILON(1e-3) + resolved.decimationTolerance   (:716-717)
columns = []
for level in levels DESCENDING z (top first):
  for region in level.insetRegions, for loop in [outer, ...islands] (len>=3):
    loop = applyContourDirection([loop], direction)[0]
    paths = extractTargetFacingPaths(loop, targetFootprint(level.z), probe)
    dedupe by pathKey (coords rounded to 1e-3; rotation- and reversal-invariant)   (:108-156)
  match each level path to columns: score = max(areaIoU, bboxIoU) vs column.deepest   (:175-196)
     candidates with score >= WALL_COLUMN_OVERLAP_THRESHOLD(0.5), sorted score desc, greedy 1:1
     matched   -> column.deepest = this path (replaced, so only the lowest survives)
     unmatched -> new column
emit map z -> [column.deepest]; per z pruneDuplicateWallPaths (closed first, area asc; drop closed with score >= 0.98 vs a kept closed)
```
`extractTargetFacingPaths` (:319-359): per segment, probe at midpoint ± unit normal × `probe`; classify `left|right|both|none` by even-odd `PointInPolygon` in the target footprint (:283-317; modelProtection.ts:340-353). If no left/right: whole loop closed when any `both`, else nothing. Otherwise keep segments on the majority side (or `both`); on a tie build both masks. All kept → closed loop; else maximal open runs starting after the first gap (:246-281). Open paths have `path=null, area=0`, so they match columns by bbox IoU only (:538-545).
- **Offset:** wall pass sits `tool.radius + radialLeave + appliedDecimation` from the mesh section (inherited from `insetRegions`); no extra offset, no spring pass, no stepdown on walls: one pass per column at full depth.

### I.5 Floor regions (:727-756)
Only when `finishFloor`. Levels ASCENDING z (deepest first), critical only:
```
current  = union(regionArea(insetRegions))        // outer − islands
residual = current − coveredByDeeper
regions  = polytree(residual) kept when area(region ∩ targetFootprint(z)) > 1e-6
coveredByDeeper ∪= current
```
A floor is cut at Z only where no deeper critical level's tool-centre area already covers that XY.

### I.6 Emission (:773-1059)
Levels = `wallZ ∪ floorZ`, sorted DESCENDING (top first) (:758-773). Per level, in this order:
1. Closed wall contours: `orderClosedContoursGreedy` (nearest vertex to current XY, contour rotated to start there; identity when no current position, pocket.ts:1968-1998) → `transitionToCutEntry` → `toClosedCutMoves` (closes back to first point) → `retractToSafe` after all (:818-839).
2. Open wall segments: `orderOpenSegmentsGreedy` (may REVERSE a segment to start at the nearer end, pocket.ts:2031-2073, which silently drops the climb/conventional sense) → cut → `retractToSafe` (:841-861).
3. Floor (if regions at this z):
   - `suppressed = segmentKey` of every wall-path segment at this z (:868-879).
   - Pattern via `areaCoverage(effectivePocketPattern(kind, pocketPattern))` (:783); cleanup offers `offset | seeded_offset | parallel`; `trochoidal/waterline/constant_scallop → none` (pocketPatterns.ts:111-121).
   - `offset` / `seeded_offset` rings (`buildCleanupFloorOffsetPasses`, :401-450): depth 0 = region outer + islands split by suppressed segments (open runs → "segments"); then recurse `buildInsetRegions(region, effectiveStepover)`, each child outer + islands as closed rings; dedupe by key. Rings filleted with `floorSmoothRadius = min(tool.radius, stepover)` when `roundOutsideCorners` (:775-779; offsetSmoothing.ts:998), then `applyContourDirection`.
   - `seeded_offset`: `floorSeedStart = seedStartRadius(op, r)` = `r`, or `min(r, r*helix%/100)` when `entryStrategy==='helix'` (seedClearing.ts:145-151). Per region `planSeedCircles(region, seedStart, stepover, 2r, radialLeave)`; each plan's `island` is appended to the inset recursion only (not depth 0) (:884-905, 434-436). Circles innermost first, each stack preceded by `retractToSafe` (:944-969).
   - `parallel`: `buildPocketParallelSegments(floorRegions, effectiveStepover, pocketAngle)`: rotate by −angle, scanlines `y = minY + step/2 … < maxY − step/2 + 1e-9`, outer intervals minus island intervals, alternate direction by `(regionIndex + scanIndex) % 2` (pocket.ts:2081-2128). No boundary ring is added and suppression is not applied.
   - Order within the floor: seed stacks → closed rings (greedy nearest over ALL rings, not outer-first/inner-first) → open segments (greedy) → seed leftovers (`planCleanupFloorSeedLeftovers`, only when some `plan.islandRadius > plan.lastRadius`; each excursion retract + rapid + plunge, pocket.ts:3788-3829) → `applyLevelFeed` → `retractToSafe` (:971-1054).
   - Tangent S-links: seed circles when `roundLinkCorners`; floor rings when `usesTangentLinks(kind, pattern) && roundLinkCorners`; domain = the level's floor regions, option built with `2r` (:934-943, 960, 991).
- **Stepover:** `effectiveStepover` for rings, seed pitch and raster.

### I.7 Entry, links, retract (pocket.ts:1298-1356, 335-379)
`transitionToCutEntry(moves, from, to, safeZ, maxLinkDistance)` is called with NO `safeLinkCheck` and NO `entryPolicy` anywhere in cleanup:
```
from == null                         -> rapid omitted (start is synthesized at to.xy, safeZ); plunge safeZ -> to.z
same XY (<=1e-6): dz<0 -> 'plunge' from->to; dz>0 -> 'rapid'; else nothing
from at safeZ and to.z < safeZ       -> 'rapid' at safeZ to to.xy, then 'plunge' safeZ -> to.z
XY distance <= maxLinkDistance       -> ONE 'cut' move from -> to (3D, unchecked)
otherwise                            -> 'rapid' up to safeZ, 'rapid' across, 'plunge' down
```
`retractToSafe` = one `rapid` straight up, skipped if already at safeZ. Since every level and every wall group ends in a retract, cleanup never links between Z levels; in-level links ≤ `1.5 * stepoverDistance` are straight `cut` moves with no keep-out test. No ramp/helix entry: all descents are vertical plunges from safe Z (there is no rapid to a clearance plane above the cut).

### I.8 Feed assignment (exact)
Moves carry only `kind ∈ {rapid, plunge, cut}` plus optional `feedScale`; the post picks the number (feed.ts `effectiveFeed`; gcode/postprocessor.ts:437-438):
- `plunge` → `operation.plungeFeed || tool.defaultPlungeFeed`, `feedScale` ignored.
- `cut` (and any non-plunge fed kind) → `(operation.feed || tool.defaultFeed) * (feedScale ?? 1)`.
- `rapid` → G0.
- **Descending in Z:** a vertical descent emitted by `pushRapidAndPlunge` or the same-XY shortcut is `plunge` → plunge feed over the whole distance from safe Z. A descending move emitted as a direct link (`distance <= maxLinkDistance`, not starting at safe Z) is `kind: 'cut'` → full CUT feed, however steep. In cleanup that link is always level-to-same-level (flat), so in practice every cleanup descent is a plunge; in parallel finish (`toOpenCutMoves3D`, finishSurfaceParallel.ts:144-155) and its keep-down links, descending moves are `cut` at cut feed.
- `applyLevelFeed` over the level's moves (:1042-1052; pocket.ts:1238-1267): engagement path when `pocketFeedReduction === 'engagement'`, else slot feed when `resolveSlotFeedScale` ≠ null (`pocketSlotFeedPercent` in (0,100) → `/100`, pocket.ts:501-505). `slotDistance = max(2r * 0.9, stepover * 1.05)`, `ownTrailTolerance = stepover * 0.45` (:798-802; pocket.ts:415-429). It sets `feedScale` on cut moves only.

### I.9 Stock to leave, budgets, warnings
- Radial: only through `initialInset` and the probe distance. Axial: every level Z is `surface + axialLeave`; sections are taken at `z − axialLeave`. Either > 0 adds warning `cleanupStockToLeaveOffsets` (:663-665).
- Decimation: `sliceDecimationTolerance(r) = clamp(0.01 * r, 0.002, 0.02)` (modelSection.ts:66-75). Vertex budget `DEFAULT_SURFACE_3D_SLICE_VERTEX_BUDGET = 50_000` per level, counting slice + protectedAbove + surrounding + retained + neighbour paths; over budget aborts the whole operation with `surface3dMeshTooDense {z, vertices, budget}` (surfaceStepdown3d.ts:165, 781-798).
- Fatal (empty result): `surface3dNeedsModel`, `targetsNotFound`, `surface3dNotMesh`, `noToolAssigned`, `toolDiameterPositive`, `stepoverRatioRange`, `surface3dLoadFailed`, `surface3dStockToLeaveTooLarge`, `surface3dDegenerateBoundary`, `surface3dNoDepthInPocket`, `stepdownPositive`, `surface3dNoStepLevels`, `surface3dMeshTooDense`, `surfaceFinishBothDisabled` (:651-659).
- Non-fatal: `surface3dNoLevels`, `surface3dFloorCollapsed {z}`, `surface3dOpenMesh`, `clampBlockedCut {name}`, max-cut-depth warning, `cleanupStockToLeaveOffsets`, `cleanupNoContours` (no wall and no floor level, :762-771).

**Y-down-specific**
- `applyContourDirection` (geometry.ts:229-238): `'conventional'` = leave Clipper output as is, `'climb'` = reverse. Its comment asserts "CCW in machine Y-up = conventional for inside cuts"; `isClockwise = shoelace < 0` (geometry.ts:212). Re-derive which winding is climb for the wall pass; note it reverses outer and island loops alike, so outer and islands get opposite physical senses.
- `contourPath`/`featureFootprintPaths` use `normalizeWinding(.., false)`; STL silhouettes use `normalizeWinding(.., true)` (modelProtection.ts:157-167). Sign conventions feed Clipper non-zero unions.
- `classifyTargetSide` left normal `(-dy, dx)`: handedness-symmetric (majority vote), not Y-dependent.
- `pocketAngle` rotation (`rotatePoint`, pocket.ts:1844) and scan start at `minY + step/2`: angle sign and which edge the raster starts on flip under a Y mirror.

## J. Retained material, neighbour-model protection, depth clamp

### J.1 Retained material: definition and data structure (retainedMaterial.ts)
"Retained material" = non-target 2.5D `add` features that each caller's containment test drops as base/stock geometry, minus non-target subtracts cut into them, as a stack of Z bands (issue #773; :17-33).
- Which adds: `containingAddFeatures(project, targetIds, envelope, expansion)` = non-target adds with `pathsContainEnvelope(offset(footprint, max(0, expansion)), envelope)`, i.e. `envelope − grownFootprint = ∅` (:100-117; modelProtection.ts:179-182). This is exactly the set `buildProtectedFootprintPaths` skips (modelProtection.ts:619-623).
- `buildRetainedMaterial(project, targetIds, adds)` (:157-216):
```
solid(f) = { paths: footprint(f), minZ, maxZ = resolveFeatureZSpan(f) }
cuts = non-target subtracts whose footprint intersects union(adds)
breakpoints = sorted unique (eps 1e-9) of all minZ/maxZ of adds and cuts
for consecutive (b, t): mid = (b+t)/2
    addsHere = adds with minZ < mid < maxZ; skip if none
    paths = union(addsHere) − union(cuts spanning mid)
    push {bottomZ: b, topZ: t, paths} if non-empty
footprintAbove(z) = union of bands with topZ > z + 1e-9   (prefix unions, highest top first)
```
  Returns `null` when nothing stands.
- `buildRetainedMaterialCheck(material, tool, axialLeave)` (:369-507): exact (non-rasterised) cutter-body test. Per band a `FootprintIndex` (edge grid, cell = `max(reach, span/128, 1e-9)`, `reach = tool.radius`; even-odd containment; nearest-edge distance, 0 inside, ∞ beyond reach) (:223-331).
  - `profileZ(top, d)`: `null` if `d >= r − tol`; ball `top − r + sqrt(r² − d²)`; V-bit `top − d·cot(angle/2)`; else `top` (:388-393).
  - Clear at (x,y,z) iff for every band `z + 1e-6 >= profileZ + leave` (:395-402).
  - Constants: `RETAINED_CONTACT_TOLERANCE = 4/10_000` (lateral, :55); `RETAINED_Z_TOLERANCE = 1e-6` (:65); `SAMPLES_PER_RADIUS = 32` → sample spacing `max(r/32, tol)` (:76, 381).
  - `segmentIsClear(from, to)`: linear-Z samples along the move (:404-428). `splitPolyline(points, closed, zOf, create, sampleZ?)`: returns the input as its only run when clear; otherwise resamples violating edges at the spacing, drops unclear samples, flushes runs of ≥2 points (all returned open), and rejoins the first and last run of a closed ring across the seam (:430-492). `requiredTipZ(x, y)` = max over bands of `profileZ + leave` (:495-503).

### J.2 How each operation consumes it
- **Finish (all strategies)** (finishSurface.ts:431-442): `expansion = 0` for waterline, `tool.radius + radialLeave` for parallel and constant scallop; envelope = union of target silhouettes; check built with `axialLeave`.
  - Parallel (finishSurfaceParallel.ts:812-834, 686): after gouge protection, floor clamp and cliff refinement each scanline run goes through `splitPolyline` (pass BREAKS, it is not lifted); links require `segmentIsClear` with no cushion; before `transitionToCutEntry` a failed check forces `retractToSafe` because the same-XY shortcut bypasses the link check.
  - Constant scallop: same split per lifted piece and in the link check (finishSurfaceConstantScallop.ts:404-412, 520-526).
  - Waterline (finishSurfaceWaterline.ts:2432-2448): each safe run split with `zOf = sampleZ = emittedZAtPoint` (the projected Z when the ring is projected, else the ring Z).
- **Rough and cleanup** (surfaceStepdown3d.ts:647-660, 776): per level `containingAddFeatures(.., levelOutline, 0)`; material cached by add-id set; `retained = footprintAbove(protectionZ)` used only when it intersects the level outline; unioned into the level's protected area, so the `initialInset` erosion keeps the tool `r + radialLeave` off it. Plate tops also become levels (I.1). Cleanup additionally treats intersecting adds as wall targets (I.3).
- Tested intent (surfaceRetainedMaterial.test.ts): cutter stays out of plate/pocket-frame shapes for parallel, waterline, constant scallop, rough, cleanup; rough/cleanup reach a plate top "and no further"; a pass into a wall stops a radius short.

### J.3 Neighbour protection (non-target models, adds, tabs, clamps)
`buildProtectedFootprintPaths(project, opts)` (modelProtection.ts:595-647) returns a union of XY keep-outs:
- Features: non-target `add` and `model` (models skipped when `excludeModels`). Activity:
  - `featureClearanceZ` set: skip when `clearanceZ >= top − 1e-9`; without `protectBelowBottom` also skip when `clearanceZ < bottom − 1e-9`;
  - else `protectBelowBottom && z` set: skip only when `z > top + 1e-9`;
  - else inclusive span test `bottom−1e-9 <= z <= top+1e-9`; `z` undefined = always active.
  Footprint grown by `featureExpansion` (miter, modelProtection.ts:72-81); skipped when the grown footprint contains the whole machining envelope.
- Tabs (unless `includeTabs === false`): rect grown by `tabExpansion`, active when `z` within `[z_bottom, z_top] ± 1e-9`.
- Clamps: `clamp ⊕ (clampClearanceXY + clampExpansion + CLAMP_KEEPOUT_EPSILON)`, `CLAMP_KEEPOUT_EPSILON = 4/10_000`; active when `z < clamp.height + clampClearanceZ` or `z` undefined (:480, 568-593).

Per operation:
| Operation | Models | Adds | Call |
|---|---|---|---|
| rough_surface, finish_surface_cleanup | cumulative mesh sections from the neighbour's top down (`neighbourModelKeepOutPlan`, surfaceStepdown3d.ts:275-300, 693-697): non-target STL models whose silhouette bbox overlaps the envelope bbox grown by `tool.diameter`; sliced at each `protectionZ` | `featureClearanceZ = protectionZ`, `protectBelowBottom: true`, all expansions 0, `excludeModels: true` (:761-773) | clearance comes from the later `initialInset` erosion |
| finish parallel / constant scallop | stored silhouette, all Z | all Z | no `z`; `featureExpansion = r + radialLeave`, `clampExpansion = r`, `includeTabs: false`; subtracted from the XY coverage before scanlines (finishSurfaceParallel.ts:859-865, 887) |
| finish waterline | stored silhouette | per level `z`, `protectBelowBottom: true`, `featureExpansion = r + radialLeave`, `tabExpansion = clampExpansion = r`, `includeTabs: false` (finishSurfaceWaterline.ts:2109-2121) | |
| pocket, surface_clean (2.5D) | `buildCumulativeModelKeepOuts` over every non-target model at the step levels (pocket.ts:3850-3863; surface.ts:490-500, 622, 1127) | own band logic | |
- Neighbours are never put in the finish height map: the finish mesh is targets only, concatenated (finishModelSurface.ts:28-37, 45-63; cache of 8 joined meshes). A neighbour is a keep-out, not a height contribution. Tabs are the one height contribution: `minCutZAtPoint = max(floor, tab.z_top)` inside a tab footprint grown by `tool.radius` (finishSurface.ts:384-392).
- `clampBlockedCut` is raised once per clamp name when its keep-out intersects the domain (modelProtection.ts:523-553).
- Tested intent (finishSurfaceNeighbours / roughSurfaceNeighbours tests): gouge into a non-target box ≤ 0.01 for all four finish strategies; a neighbour "blocks every level below its top"; an add whose bottom is above the level still blocks it; two targets are accepted and both machined.

### J.4 Depth clamp from a subtract (or containing add)
Related subtracts: `relatedSubtractFeatures` = non-target subtracts whose footprint intersects the model footprint, EXCLUDING one "owned" by an add (`isFootprintInsideAddFeature`: an add strictly contains the subtract and does not itself cover the whole model footprint) (modelProtection.ts:223-279).
- **Rough / cleanup:** `modelFloorZ = min(bottomZ)` over related subtracts; with none, `max(span.max)` over containing adds (expansion 0) with `span.min <= modelBottom + 1e-6 && modelBottom + 1e-6 < span.max < modelTop − 1e-6` (surfaceStepdown3d.ts:500-512). `effectiveBottom = max(modelBottom + axialLeave, modelFloorZ + axialLeave)`; above `modelTop + 1e-6` → `surface3dNoDepthInPocket` (:513-521). Per level the outline is intersected with subtracts whose `bottomZ <= z + 1e-9` (:719-739), so each subtract bounds only its own XY.
- **Finish:** each subtract gets `clearancePaths = offset(paths, −tool.radius)` (finishSurface.ts:316-323). `effectiveBottom = max(modelBottom + axialLeave, min(bottomZ))` (no axial leave added to the subtract floor); `>= modelTop` → `finishNoDepthInPocket` (:324-336).
  Per point `safeSubtractBottomZAtPoint` (modelProtection.ts:386-421): among subtracts whose ORIGINAL footprint contains the point: if inside some clearance path → the DEEPEST such bottom; else the SHALLOWEST containing bottom; no subtract → `null` → `effectiveBottom`.
- **`hasMachinableSurface(point, liftedZ)`** (finishSurface.ts:418-420): `inTabFootprint(point) || liftedZ >= subtractFloorAtPoint(point) − UNMACHINABLE_SURFACE_EPSILON (1e-6)`, where `liftedZ` = cutter-location Z including `axialLeave`, BEFORE the floor clamp. Tabs always stay machinable; the operation's own bottom can never trigger it.
- **At the depth limit (#711):** the pass BREAKS; it does not ride the limit. Parallel order (finishSurfaceParallel.ts:757-834): build segment → `splitSurfaceSegmentOnFloorChange` (split where `minCutZAtPoint` changes by > 1e-9, Z untouched) → pick-up order → `applyGougeProtection(.., axialLeave)` → `splitSegmentAtUnmachinableSurface` (drop failing points, keep runs ≥ 2) → `z = max(z, minCutZAtPoint)` → cliff refinement → retained split → emit. Constant scallop flushes the piece at a failing point (finishSurfaceConstantScallop.ts:296-303). Test: zero cut moves at the pocket floor Z, no cut point below it, the model top still machined (finishSurfaceDepthClamp.test.ts:81-107).
- **#712:** parallel now applies `stockToLeaveAxial` (previously ignored): every cut Z rises by exactly `axialLeave` (finishSurfaceParallel.ts:645-647, 717).
- Waterline: `z = max(projectedZ, max(pocketFloorZ, ball ? ringZ − r : −∞))` (finishSurfaceWaterline.ts:2373-2388); a containing-subtract mask applies only when the UNION of related subtracts contains the model silhouette, active for `bottomZ−1e-9 <= z <= topZ+1e-9` (:1745-1760).

### J.5 finishFloorCoverage.ts
Not used by any 3D surface operation; only `pocket.ts` finish floors import it (pocket.ts:70, 4380-4695). `floorCoverage = bandArea − voidBelow`; `restrictFloorRoot(root, coverage, reach)` intersects a floor root with coverage unless that would miss material (`missed` survives an erosion by `noise = max(4 units, reach·scale·1e-3)`), in which case the root is left unchanged (:54-129).

### J.6 modelSection.ts
- `resolveClosedModelSection(mesh, z, tol)` (:98-127): `eps = max((maxZ−minZ)·1e-6, 1e-6)`; empty unless `minZ − eps <= z <= maxZ − eps`; slice at `clamp(z + eps, minZ + eps, maxZ − eps)` (just ABOVE the level); closed polygons (≥3 pts) → `simplifyClosedRing(tol)` tracking max deviation → `normalizeWinding(false)` → **even-odd** union (holes preserved). Returns `{paths, deviation, openChainCount}`; open chains are counted, never closed.
- Evidence rule (`modelPathsAtLevel`, :133-165): closed paths → use them; no closed paths but `openChainCount > 0` → whole stored silhouette (reversed to match union orientation) + `surface3dOpenMesh`; geometry failed to load → silhouette + `surface3dLoadFailed`; neither → nothing (level misses the model).
- `buildCumulativeModelKeepOutPlan(sections, levels, warnings)` (:173-196): levels must arrive top-to-bottom; `keepOut[z] = nonzero-union(keepOut[previous] ∪ sectionsAt(z))`; also returns the raw per-feature section per level so callers do not slice twice.
- `modelSilhouetteClipperPaths` (:81-89): STL silhouettes filtered by `significantSilhouettePaths` (relative-area floor 1e-5, silhouette.ts:9) and wound clockwise; non-STL falls back to the flattened sketch profile.

**Y-down-specific**
- Winding mix: silhouettes are normalised clockwise, feature footprints and mesh sections counter-clockwise; `modelPathsAtLevel` reverses silhouettes before the non-zero cumulative union because mixed orientations cancel (modelSection.ts:140-144). In a Y-up port "clockwise" by shoelace sign names the opposite visual sense: keep the SIGN convention consistent rather than the word.
- `calculateClipperArea` comment ("positive for CW") depends on axis orientation; all uses take `abs` (modelProtection.ts:649-657).
- Containment, distance and band logic (FootprintIndex even-odd, `pathsContainEnvelope`, offsets by positive/negative delta on consistently wound paths) are orientation-independent. Z is up in both; all depth rules port unchanged.
- Parallel finish `pocketAngle` rotation and scan start edge (finishSurfaceParallel.ts:720-754) mirror under a Y flip.

## K. Toolpath output type (`T/types.ts`)

```ts
type ToolpathMoveKind = 'rapid' | 'plunge' | 'cut' | 'lead_in' | 'lead_out'      // :22
interface ToolpathPoint { x; y; z }                                                // :24
interface ToolpathMove  { kind; from: ToolpathPoint; to: ToolpathPoint; source?: string; feedScale?: number }   // :30-47
interface ToolpathResult { operationId; moves; warnings: ToolpathWarning[]; bounds: ToolpathBounds | null;
                           collidingClampIds?; collidingMoveIndices?; debugToolpath?; drillCycles? }            // :68-86
interface PocketToolpathResult extends ToolpathResult { stepLevels: number[]; engagementTelemetry? }            // :88-94
interface ToolpathWarning { code: ToolpathWarningCode; params?: Record<string, string | number> }               // warningCodes.ts:315
```
- Every move stores both ends (`from` and `to`); there is no implicit current position. Moves carry **no feed and no spindle data**: the kind and `feedScale` are resolved against the operation and tool at export (D, feed assignment).
- `source` is a debug tag; waterline also uses it to tell `projectedBand` and `projectedCap` rings from coarse rings, and tests read it.
- All four surface generators return `PocketToolpathResult`. `stepLevels` is the set of distinct cut Zs, descending; for parallel that is every emitted point Z (`finishSurfaceParallel.ts:819-821`), which is large and not meaningful as levels.
- Failure is an empty `moves` array with one warning; there is no error type. A warning code becomes blocking only through a separate severity table (`warningCodes.ts:320+`).
- Warning de-duplication is per call site (`appendUniqueWarning`, key = code plus serialised params).

**Safe Z**: `getOperationSafeZ(project, spans = [])` = `max(stock.thickness, max span top) + max(0, meta.operationClearanceZ)` (`T/geometry.ts:391-399`). Rough, cleanup and all finish strategies call it with no spans (`surfaceStepdown3d.ts:427`, `finishSurface.ts:366`), so safe Z is **stock thickness plus clearance and ignores the model top**. A model standing above the stock top (allowed: `stockTop = max(modelTopZ, stock.thickness)`) is traversed at a safe Z that can be below it. No guard found.

**Start and end**: the first move is a zero-length `rapid` at the entry XY and safe Z (a positioning marker the post turns into G0 Z then G0 XY, kept by the optimiser on purpose, `T/linearMoveOptimization.ts:71-93`), then a `plunge`. Every generator ends with a rapid straight up to safe Z.

**Post-processing chain** (`T/generateOperation.ts:93-141`)
- `rough_surface`: generate -> `applyTabWarnings` -> `optimizeLinearMoves` -> `applyClampWarnings`.
- `finish_surface`, `finish_surface_cleanup`: generate -> `applyTabWarnings` -> `applyTabsToEdgeRoute` -> `optimizeLinearMoves` -> `applyClampWarnings`.
- `optimizeLinearMoves` drops zero-length non-rapid moves and merges collinear same-direction constant-Z moves (D).


## L. Tests worth porting

Source: `/Users/markg/git/purecutcnc`. `T/` = `src/engine/toolpaths/`, `E/` = `src/engine/`, `F/` = `src/test/`.
**Runner correction:** these are not vitest. Each file is a standalone `npx tsx <file>` script (driven by `scripts/run-tests.ts`). Most use a local `assert(cond, msg)` plus `function testX()` called at file end; a minority use `node:test`'s `test('…')`. "Test name" below is therefore either a `test('…')` string or a `testX` function name (both greppable). Lengths in mm unless noted. All assertions are engine-level unless marked **[UI/store]**; **[perf]** = timing-only.

### L1. Per-file catalogue

**E/importedMesh.test.ts (688)** — `approx` eps 1e-6. Wedge = 1 triangle (0,0,0),(2,0,0),(0,3,4).
- `testAxisOrientations` :106 → STL and OBJ bounds max(X,Y,Z): none (2,3,4); yz (2,4,3); xz (4,3,2); xy (3,2,4); mins 0.
- `testTriangleMeshCacheReuse` :120 / `testGeometryCloneCache` :129 / `testObjGeometryCloneCache` :213 → cache identity; three.js clone isolation. JS-cache specific, skip.
- `testGenericFormatDispatch` :147, `testArrayBufferModelInput` :162 → format dispatch loads STL and OBJ; ArrayBuffer OBJ maxZ = 4.
- `testObjFaceSyntaxAndTriangulation` :177 → n-gon fan + negative indices: `index.length === 12` (4 tris), maxX 2, maxY 3.
- `testObjInvalidFaces` :202 → OBJ whose only face uses index 0 returns null.
- `testPersistedMeshRoundTrip` :231 → `normalizeImportedMeshForStorage(mesh, 2)` → `serializeImportedMesh` → `loadPersistedTriangleMesh`: lengths equal, max (4,6,8).
- `testChunker*` :288–:445 (5 tests) → WebGL Uint16 chunking (1000 verts → 1 chunk; 33334×3 verts → ≥2 chunks, every triangle preserved). **Renderer-only**, skip.
- `testSplitSingleBody` :524 (1 component, clone, maxX 5); `testSplitTwoDisjointCubes` :535 (2; X 0..10 and 20..30; vertex/triangle sums preserved; indices in range); `testSplitThreeDisjointCubes` :564 (3); `testSplitEmptyMesh` :575 (0); `testSplitPositionWeldRecognizesSingleBody` :623 (unwelded cube → 1); `testSplitPositionWeldTwoUnweldedCubes` :635 (2; maxX 10 / minX 20); `testSplitSharedVertexTreatedAsOne` :648 (1).

**E/importedModelTransform.test.ts (180)** — top-level loop, no named tests. Box 2×1×3, `scale 0.5`, z band 1..4, five `Matrix2D` cases (:135): identity, translated (e 7, f −3), rotated (a0 b1 c−1 d0 e4 f2), mirrored (a −1, e 5, f −1), scaled/sheared (a2 b.25 c.5 d1.5 e−2 f3). For each: `loadSTLTransformedGeometry` XY bounds = transformed silhouette rect (0,0,1,0.5) within 1e-6 and Z = 1..4 (:153); the three.js preview (:165) and Manifold CSG solid (:175) agree. Port the CAM-geometry third; preview/CSG are **[UI/renderer]**.

**E/modelOrientation.test.ts (408)** — numbered blocks, eps 1e-6.
- §1 :143 → rx=90 maps +Y→+Z; ry=90 maps +Z→+X; rz=90 maps +X→+Y; `{rx:90,ry:90}` equals X-then-Y composition and differs from Y-then-X.
- §2 :176 → `modelOrientationMatrix4` (column-major) agrees with point form for (33,−71,12)°; length preserved.
- §3 :203 → identity for undefined/0/(360,−720,0); `normalizeModelOrientation` returns null for identity and 4×90; 270 → −90; key `'none'`; four X90 turns return (1,2,3) **bit-for-bit** (exact quarter-turn short-circuit).
- §4 :236 → `orientImportedMesh` identity returns the same object; X90 of box 2×1×3 rotates about the bounds centre (1,0.5,1.5): X 0..2, Y −1..2, Z 1..2; source not mutated.
- §5 :259 → rigid-rotation regression: band z 2..3 → extents (2,3,1), minZ 2, maxZ 3, Y −1..2. Preview/CSG parity is **[UI]**.
- §6 :305 → bodies offset (40,25,7) and (70,45,11): repeated edits derive from the original (bitwise equal); XY bounds centre fixed for X/Y/Z 90; CAM minZ 4, maxZ 4+height; export bounds have **Y negated** (:352, see L5).
- §7 :366 → band 0..5 on the X90 box still stretches Z to 5 while Y extent stays 3.
- §8 :384 → cache key includes orientation (Y extent 1 vs 3). JS-cache specific.

**src/import/stl.test.ts (223)** / **obj.test.ts (109)**
- `testAxisBounds` (stl :97, obj :74) → frustum, `extract*ProfileAndBounds(data, 1, axis)`: z_bottom 0; z_top none 6, yz 8, xz 12, xy 6; profile closed, ≥3 segments, ≥1 silhouette path.
- `testSilhouetteArtifactsAreFiltered` (stl :118, obj :95) → exactly 1 silhouette path survives.
- `testMultiBodyImportSplits` (stl :172) → two cubes → 2 bodies; each z 0..10; X spans 0..10 and 20..30 at 1e-3; 1 silhouette path each.

**T/meshSlicing.test.ts (399)** — `buildMeshSliceIndex` + `sliceMeshAtZ[Detailed]`.
- `testCubeMidSlice` :187 → box 0..10² × z −5..5 at z=0: 1 polygon, explicitly closed, ≥5 points, area 100 (1e-6), bounds 0..10.
- `testSliceCacheReuse` :207 → cache identity (skip).
- `testSeparatedIslands` :218 → 2 polygons, areas 25 and 100.
- `testSmallOpenGapsAreStitched` :234 → four quads with 1e-5 gaps: 1 polygon, `openChainCount 0`, area 100 ± 1e-3.
- `testMultipleSmallGapLoopsStaySeparate` :253 → 2 polygons, 0 open, areas 25/100 ± 1e-3.
- `testOpenSliceIsNotClosedWithShortcut` :278 → two-quad open wall: 0 polygons, `openChainCount > 0`.
- `testRingSplitAtOneNodeSlicesAsOneContour` :313 → 32-column square ring (half 10) with one 1e-5 split: 1 contour, 0 open, ≥64 points, area 400 ± 1e-2.
- `testOpenContourCostsWhatTheClosedRingCosts` :361 **[perf]** → 400 quads; equal `segmentCount`; open chains 1 vs 0; CPU ratio < 35.

**T/finishSurface.test.ts (2733)** — 55 tests; tool 1 mm ball (:299); op defaults (:435) stepdown 1, stepover 1, parallel, angle 0, conventional. Fixtures: stepped / tapered / cone / twin cone / pocket block (L2).
- Parallel basics: `testFinishSurfaceCoversLowerTopPlateau` :957 (0 warnings, cuts on the low plateau outside the boss); `…RepeatGenerationIsStable` :971 (equal move count); `…AvoidsSurroundingAddFeature` :983 (0 cuts in protected add); `…RespectsContainingPocketDepth` :997 (min cut Z ≥ 2 − 1e-9); `…RespectsSplitPocketDepths` :1010 (min Z ≥ 1 − 1e-9; below-shallow cuts on the right only); `…ExcludesAddOwnedPocketFromZRange` :1990 (min Z ≥ 0 − 1e-9).
- Helper: `testMaxContourGap{IdenticalContours,DifferentContours,EmptyReturnsThickness}` :1045–:1060 → gap < 0.01; > 1; |gap − 5| < 0.1.
- Waterline basics: `testWaterlineCumulativeShadowProtectsUpperLevels` :1068; `…GeneratesContourMoves` :1101; `…StepLevelsDescend` :1112 (non-increasing); `…RepeatIsStable` :1125; `…RespectsContainingPocketDepth` :1136 (≥ 2 − 1e-9); `…ReachesModelTop` :1791 (`maxTipZ + ballRadius ≥ topZ − 1e-6`).
- Region masks: `…RegionActsAsFilterNotBoundaryContour` :1149 (0 boundary runs); `…IncludeRegionDilatesForCoverage` :1174; `…ExcludeRegionKeepsToolCentreClearance` :1209 (clearance ≥ toolOffset − 1e-3); `…OrderedIncludeThenExcludeComposition` :1239; `…RegionCanOnlyNarrowCuts` :1277 (masked min X ≥ 8.5 − 1e-3).
- Adaptive refinement: `…AdaptivelyRefinesShallowSlope` :1305 (more step levels than coarse; projected max Z > 3.5; Z varies along a move); `…TipCapSmoothsConePeak` :1332 (cap after first real waterline; max cap Z > 3.6; cap Z span > 0.4; |min cap Z − expected side contact Z| < 0.05; max cap radius > 2.5; inner mean Z > outer + 0.4); `…TipCapFillsCollapsedBranch` :1418 (lower-peak inner Z > 2.85); `…TipCapBridgesPeakWithIntersectingAdd` :1456 (nearest cap ring radius ≤ 0.3); `…AdaptiveRefinementCanBeDisabled` :1498 (0 projected + warning); `…MicroStepoverControlsProjectedDensity` :1518; `…ZeroMicroStepoverUsesLegacyRatioFallback` :1543; `…RefinementThresholdControlsProjectedBands` :1569; `…AdaptiveDoesNotRefineSteepVerticalWalls` :1594 (0 3D projected cuts); `…AdaptiveSubdivisionIsBounded` :1613 (projected cuts < 350 000, no `waterlineRefinementTruncated`); `…MaxRingsPerBandLimitsProjectedRings` :1640 ("pass limit" warning).
- **[UI/store]**: `testWaterlineQualityControlsNormalizeAndConvertUnits` :1669, `testWaterlineNewOperationGetsToolDerivedAdaptiveSpacing` :1714.
- Contact/gouge: `testWaterlineProjectsPathsToBallContactSurface` :1737 (>100 compared points, |z − expected| ≤ tolerance); `…BlendsWithRoughInCombinedSimulation` :1807 (combined edge jump ≤ 1.5 × rough jump); `…PocketBlockSimplification` :1865 (outside + pocket wall cuts, no reducible adjacent collinear pair). Shared helper `assertNoTargetMeshGougingCuts` :596 → tolerance `max(1e-5, 0.05·r)`, sample step r/4.
- Add interplay: `…IgnoresContainingAddAsIntersectingWall` :1898; `…CutsIntersectingAddFeatureWalls` :1918; `…ClipsIntersectingWallToActualModelSpan` :1955.
- Tabs/clamps: `testWaterlineRespectsTabZRange` :2005; `testWaterlineRespectsClampFootprint` :2057 (0 cuts in clamp); `testParallelFinishCutsOverDeepTab` :2547; `testParallelFinishPreservesTabWhenSurfaceDipsIntoIt` :2586.
- Direction (see L5): `testApplyContourDirectionBySide{PocketRole,AroundRole,ReversesOpenPolylinesWhenNeeded,AcceptsNaturalWindingHint}` :2117–:2164; `testWaterlineClimbWindsCorrectlyOnBothSides` :2225; `testWaterlineConventionalWindsOppositeOfClimb` :2266.
- Ordering/linking: `…SnapsDriftedClosedRingEntryToPreviousEndpoint` :2296; `…FinishesOneColumnBeforeNext` :2371 (transitions ≤ regions visited); `…ColumnDescentReusesSameXYWithPlunge` :2425 (≥1 in-column plunge, 0 safe-Z round trips); `testParallelFinishLinksScanlinesOnFlatPocket` :2491 (cuts within 0.05 of floor Z, plunges ≤ 2, scanline runs ≤ 2); `testParallelFinishHonorsOrderedRegionMaskModes` :2633; `testParallelFinishExcludeOnlyKeepsOuterCoverage` :2688.

**T/finishSurfaceCleanup.test.ts (1167)** — 22 tests.
- `testCleanupRejectsDisabledFinishModes` :556 (`surfaceFinishBothDisabled`, 0 moves); `…UsesInternalSamplingStepdown` :567 (stored stepdown 0 still cuts, no `stepdownPositive`); `…WarnsOnStockToLeave` :577 (`cleanupStockToLeaveOffsets`).
- `…WallsEmitOnlyLowestRetainedLevels` :587 → Z levels exactly [2, 0]; `…FloorsEmitOnlyLowestRetainedLevels` :600 → exactly [4, 2].
- `…OffsetFloorsReachFinishBoundary` :615 → top floor minX ≤ 0.26, maxX ≥ 19.74; pocket floor minX ≤ 6.26, maxX ≥ 13.74.
- `…SolidBlockOuterWallEmitsSingleContour` :638 → exactly 4 cut moves at the bottom; `…IntersectingOuterWallAvoidsDuplicateReturnLoop` :649 → exactly 6; last cut ends at x > 3.5, y < 1.53.
- `…RespectsContainingPocketDepth` :667 (≥ 3 − 1e-9); `…KeepsOuterWallEnvelopeTight` :679 (bounds within 0..20 × 0..10 ± allowedOvershoot); `…RespectsRegionMask` :698 (maxX ≤ 10 + 1e-6); `…WarnsOnOpenSliceFallback` :712 (`surface3dOpenMesh`); `…RespectsContainingPocketWallsAndFloor` :720 (`model-in-pocket.camj`; wall Zs == [0.5] in; > 100 interior cuts; floor includes 0.5).
- Seeded floor: `…SeededFloorCutsCircles` :895 (≥3 concentric full circles; offset has none); `…SeededFloorLosesNoCoverageAgainstOffset` :931 (> 5000 samples, 0 lost); `…SeededFloorFallsBackToOffsetByteIdentically` :947; `…SeededFloorKeepsSuppressedWallSegments` :977 (each wall segment cut exactly once).
- Feed/links: `testCleanupReducesSlotFeed` :1016; `…EngagementTelemetry` :1042; `…FloorSplicesTangentLinksOn{Offset,SeededOffset}` :1088/:1107; `…FloorParallelSplicesNothing` :1126.

**T/finishSurfaceCliffs.test.ts (204)** — top-level `check(label, moves, surface)` :185. Tool Ø2 flat, stepover 0.25, cell = min(R/3, 0.25) ; `deepestCut` :159 probes centre + 24 points on two rings (footprint/2, footprint = R − 1.5·cell), samples every 0.05; asserts ≥1 cut and depth ≤ **0.05**. Cases (:195–:204): `parallel at {0,90} degrees over a step`; `waterline over a step`; `waterline|parallel on a cone with a cavity in its side`; `{parallel,waterline} on two touching models`.

**T/finishSurfaceConstantScallop.test.ts (419)** — `node:test`. Tool Ø4 ball, stepover 0.25, SPACING 1; mesh `slopeTestMesh(surface, 60, 40, 1)`.
- `pass separation follows the surface, where parallel spacing stretches with slope` :121 → at 0/30/45°, median 3D separation: constant scallop = SPACING ± 5 %; parallel = SPACING/cos θ ± 5 %; at 45° parallel ≥ 1.3·SPACING.
- `scallop height drives emitted parallel and constant-scallop pass spacing` :147 → with `finishScallopHeight = spacingToScallopHeight(2, 1)` and stepover 0.45, separation = 1 ± 5 %.
- `constant scallop preserves legacy motion and ignores unused stepdown` :165.
- `a scallop height at the ball radius refuses without emitting non-finite motion` :180 → `finishScallopHeightOutOfRange`; all coords finite.
- `waterline coarse levels use scallop spacing projected through the steep threshold` :188 → 30° ramp, slope band 30..90: > 10 gaps, median = SPACING·sin 30° ± 0.05.
- `the cutter stays on the cutter-location surface it is lifted onto` :216 → > 1000 interior points; worst ≤ 0.1·SPACING below the ball-tangent surface.
- `the silhouette itself is machined as the seed pass` :240.
- `flat, domed and mixed-slope surfaces all generate, and repeat exactly` :253 → > 100 cuts each; deterministic.
- `climb and conventional wind the same contours in opposite directions` :268 → |A_conv| > 1; |A_conv + A_climb| ≤ 1e-3·|A_conv| (edges ≤ SPACING only).
- `axial stock to leave raises every cut by exactly what was asked for` :294 → X/Y equal to 1e-9; Z offset exact.
- `a spacing the bounded grid cannot represent refuses instead of cutting coarsely` :313; `an unusable stepover is rejected the way the other 3D strategies reject one` :331.
- `contours are linked at depth instead of retracting, and no link cuts into the surface` :343 → links ≥ 10; retract cycles ≤ 6; worst dip ≤ 0.1·SPACING.
- `a link the budget would allow is still refused when it leaves the machinable domain` :387 → link budget > 19.5; crossings exist.

**T/constantScallopField.test.ts (99)** — pure grid maths, cheap to port.
- `testFlatDistanceUsesNearestBoundary` :38 → 7×7 flat grid, centre distance 3 (1e-9).
- `testInclinedDistanceUsesTrue3DEdgeLength` :44 → centre distance equals 3D path length (1e-9).
- `testHoleAndDisconnectedComponentsSeedIndependently` :53 → cell beside a hole is distance 0; second component finite.
- `testLevelSetsJoinIntoStableClosedContours` :63 → ≥1 closed contour; JSON-identical on repeat.
- `testAmbiguousCellProducesTwoDeterministicSegments` :73 → saddle cell yields exactly 2 open 2-point fragments.

**T/finishSurfaceDepthClamp.test.ts (188)** — `node:test`; uses `model-in-pocket.camj`.
- `${pattern}: nothing is cut at a pocket floor the finish has no surface to reach` :81 (per pattern).
- `a tab still gets ridden over, even where the surface is below the floor` :110.
- `parallel raises every cut by exactly the axial stock to leave` :148 → > 100 cuts; X/Y equal 1e-9.
- `the axial stock a parallel finish leaves survives unit conversion` :169 (mm and inch).

**T/finishSurfaceNeighbours.test.ts (215)** — top-level loops (:182, :199). Tool Ø2 (ball for constant_scallop, else flat), TOLERANCE **0.01**, samples every 0.1. Boxes LOW (0..20 × 0..10, z 0..3), TALL (0..20 × 10..14, z 2..8), APART (0..20 × 18..24, z 0..6). For each strategy in parallel / waterline / constant_scallop / cleanup: target LOW or TALL alone → ≥1 cut, cutter body enters no non-target box by > 0.01; target LOW+APART → no `finishNotMesh` / `surface3dNotMesh`, TALL not entered, both finished.

**T/finishSurfaceSlope.test.ts (193)** — `node:test`; fixture `slopeTestMesh(mixedSlopeHeight)` (10° / 45° / 10°), Ø2 ball.
- `bounds are opt-in, one-sided, finite and ordered; bad saved data never generates cuts` :47 → `surfaceSlopeRange` null / {20,90} / {0,30}; seven invalid patches → 0 moves and warnings exactly `[{code:'finishSlopeInvalid'}]`.
- `analytic planes classify correctly at every angle and rotation, in mm and inch` :60 → planes 0/10/25/45/80°, rotation 0/45/90°, scale 1 and 1/25.4; point (8,8) in ≤30 domain iff deg < 30; in 24..26 iff deg = 25.
- `missing samples and sharp ridges cannot be mistaken for flat surface` :74.
- `links reject holes and gaps even when contour winding is lost` :86.
- `${pattern}, adaptive ${adaptive}: cuts and links stay on shallow bands; crossings travel at safe Z` :101 (5 cases) → cuts at x < 15 and x > 45; every cut sample has x ≤ 20 or x ≥ 39.5 (= 40 − r·sin 30°); crossings (23..38) are rapids with from.z = to.z = safe Z exactly; band 89..90 → 0 moves.
- `unit conversion preserves the selected slope band on generated paths` :125.
- `slope, ordered regions, tabs and clamps compose before both generators` :142 → no cut point in 7 < x < 11 (exclude) or 43 < x < 49 (clamp); over the tab z ≥ 15 − 1e-8; XY rapids at safe Z.
- `an eligible mask emptied by region composition warns for both generators` :168 → 0 moves; `finishSlopeEmpty` (or `constantScallopEmpty`).

**T/finishSurfaceSlopeGuitar.test.ts (94)** — `original #697 guitar top: 0–30 degree filter excludes steep CL cells, including segment interiors` :28 → guitar mesh cell 1, Ø6 ball, stepover from 0.02 scallop; independent centred-difference slope oracle on the CL surface with a 3×3-cell allowance and `≤ 30 + 1e-6`; unfiltered `rejected > 0`; filtered `rejected === 0`; XY rapids at safe Z. Heavy (315k triangles).

**T/finishSurfaceSlopeParity.test.ts (192)** — `${name}: omitted slope and scallop settings preserve pre-change moves and G-code` :168 for the three `.camj` files → move counts and SHA-256 of motion and posted G-code per `file/opId/pattern` (table :59–:110; e.g. block parallel 3990, block waterline 3323, cone parallel 28245, cone waterline 5481, pocket parallel 786, pocket waterline 3836). Byte-parity with the TS implementation: **not portable as-is**; the move counts are a rough sanity reference only.

**T/finishSurfaceWaterlineBudget.test.ts (294)** — hills fixture `{spanX 60, spanY 45, cell 1.2, plateauZ 10, stepdown 1}`; flat = slope < 5°.
- `testFinerSpacingNeverLosesCoverage` :153 → finer micro-stepover never increases `flatNeverCut` (+1e-9); unrefined > 0.02.
- `testRefinementIsNotSpentTopDown` :217 → bottom-band share: coarse > 0.05; fine ≥ 0.75 × coarse.
- `testBudgetIsSilentWhenItDoesNotBind` :236 → no `waterlineRefinementCoarsened` / `…Truncated`.
- `testOverBudgetCoarseningIsProportionalAndAnnounced` :259 → effective > requested; ratio 0.5 ± 0.05.

**T/finishSurfaceWaterlineDecimation.test.ts (554)** — relief tube R 40, Ø1.5875 tool, stepdown 0.5.
- `test_thinned_surface_stays_within_tolerance` :311 → vertex count < half; same path count; gouge area 0 and ridge area 0 outside tolerance; 2·tolerance ≤ 0.01 mm.
- `test_a_coarse_cross_section_is_untouched` :343 → box tube: deviation 0, ≥5 points, relative area change < 1e-9, no `surface3dMeshTooDense`.
- `test_only_a_reachable_floor_earns_a_level` :374; `test_float_noise_on_one_plane_merges` :428 (1 level).
- `test_the_budget_refuses_a_mesh_it_cannot_bound` :465 → 13 000-point mesh: `surface3dMeshTooDense`, 0 moves, params vertices > budget.
- `test_decimation_cost_ratio` :517 **[perf]** → ratio < 0.5.

**T/finishSurfaceWaterlineEnvelope.test.ts (107)** — `testEnvelopeIsNotBuiltWithoutAReader` :76, `testEnvelopeIsBuiltForAProtectedFeature` :81, `testProtectedFootprintsCallTheEnvelopeOnlyForACandidate` :86 → debug-line / call-count checks on a lazy internal. Implementation-specific, low port value.

**T/finishSurfaceWaterlinePlateau.test.ts (197)** — mesa fixture, Ø3 ball.
- `testReachablePlateauTopIsMachined` :151 → topHalf 4: inside samples > 0; inside Z in (topZ − 0.05, topZ + 1e-6]; swept coverage > 0.99.
- `testUnreachablePlateauTopIsLeftAlone` :175 → topHalf 1.2 (5.76 mm² < π·1.5²): not critical; 0 inside samples.

**T/roughSurface.test.ts (2007)** — 43 tests; frustum 12×8×6, tool Ø0.5 flat, stepdown 1, stepover 0.5, offset, `level_first`, stock thickness 6.
- Basics: `testRoughSurfaceGeneratesChangingZCuts` :689 (≥3 Z levels); `…HelixEntryUsesModelSafeRegions` :702; `…RegionMaskAllowsEntry` :721; `…DefaultEntryMatchesExplicitPlunge` :733 (JSON-identical); `…FindsModelWhenRegionIsFirst` :741; `…DefaultsLegacyModelFormatToStl` :750.
- Geometry: `…CutsVerticalPocketAndOutsideWall` :759; `…KeepsEveryGenuineFloorLevel` :790; `…KeepsOuterWallEnvelopeTight` :812; `…ProtectsOverhangingModelShadow` :830 (inverted frustum: 0 lower-level cuts inside the upper shadow); `…ProtectsOpenMeshSlicesConservatively` :848 (0 cuts inside open-slice silhouette); `…UsesClosedSectionAlongsideOpenChains` :869.
- Add/subtract: `…AvoidsSurroundingAddFeature` :889; `…IgnoresContainingBaseFeature` :907; `…UsesContainingAddTopAsEmbeddedModelFloor` :917 (min Z ≥ 3 − 1e-9; Z=4 bounds X within 1.749..10.251); `…IgnoresTightBaseWhenPocketLimitsEnvelope` :958; `…RespectsContainingPocketDepth` :969 (≥ 3 − 1e-9); `…ExtendsContainingPocketAboveItsTop` :981; `…KeepsTheModelEnvelopeInsideThePocket` :998 (X 1.749..10.251 per level); `…ClearsOverTheModelLowerParts` :1021; `…RespectsSplitPocketDepths` :1040 (≥ 2 − 1e-9).
- Patterns/linking: `…LinksOffsetRingsAtZ` :1059 (≥4 closed loops at a Z; plunges·2 ≤ loops); `…GenerationMatrix` :1253 (seeded_offset ≥3 full circles, offset 0); `…ParallelStaysInClearableRegions` :1380, `…SeededStaysInClearableRegions` :1385 (≥50 segments checked); `…RasterNeverLinksAcrossStandingStrip` :1390; `…SplicesTangentLinksOn{Offset,SeededOffset}` :1743/:1762; `…ParallelSplicesNothing` :1781; `…TangentLinksContainment` :1796.
- Feed: `…ReducesSlotFeed` :1413; `…EngagementTelemetry` :1441.
- Order: `…MachiningOrderFeatureFirst` :1541 (last cut of A before first of B); `…LevelFirst` :1577; `…SingleFeatureIdentical` :1604; `…TelemetrySurvives` :1618; `…MixedTargetDoesNotSplitAwayTheMesh` :1681.
- Entry helper: `testTransitionToCutEntryPlungesAtAlignedXY` :1646 (exactly 1 plunge, z 5 → 2, position (5,7,2)); `…RetractsAcrossDifferentXY` :1658 (rapid + plunge).
- Wall cleanup: `…WallCleanupRecoversCoverage` :1835 (on-distance < off-distance and ≤ toolRadius + 0.01); `…OffStateIdentity` :1875; `…StaysInClearableRegions` :1909; `…RespectsStockToLeave` :1958.

**T/roughSurfaceNeighbours.test.ts (237)** — top-level blocks. Tool Ø2, TOLERANCE 0.01, stock top 8. TOP (0..20², z 2..8), BINDING (0..20 × 20..24, z 0..5), RAISED_ADD (21..26 × 4..16, z 3..8). Both `level_first` and `feature_first` (:~185): gouge ≤ 0.01 into either; stock above the binding cleared at z = 6; binding outer wall roughed to its bottom. Binding alone; top alone; top beside the raised add: gouge ≤ 0.01.

**T/scallopHeight.test.ts (99)** — `node:test`, pure maths.
- `scallop height and spacing round-trip across the usable ball radius` :29 → r 3, heights 0.0001 / 0.01 / 0.25 / 1 / 2.999, round trip ≤ 1e-12.
- `invalid conversion domains return null instead of NaN` :40 → height ∈ {NaN, ∞, −1, 0, 3} and spacing ∈ {NaN, ∞, −1, 6} return null.
- `a stored scallop height is inactive for a flat endmill` :49.
- `waterline derives its coarse Z increment from the steep threshold` :55 → step = spacing·sin(DEFAULT_WATERLINE_STEEP_SLOPE_DEGREES) and spacing·sin 45° when `finishSlopeMin = 45` (1e-12).
- `new ball-endmill finish operations store the tool default spacing as a rounded cusp` :77 **[UI/store]** (3 dp mm, 4 dp inch).

**T/surfaceOperationValidation.test.ts (410)** — `testConeFinishStrategies` :287, `testHardEdgeOperationMatrix` :343. See L4.

**T/surfaceRetainedMaterial.test.ts (383)** — `node:test`. Tool Ø6, TOLERANCE 1e-3, sample spacing 0.1; dome `6·max(0, 1 − r²/64)` on `slopeTestMesh(…, 40, 24, 0.5)`.
- `finish ${pattern}: the ball stays out of ${shape}` :224 (3 patterns × 3 shapes: plate under the model; pocket whose walls the silhouette crosses; L-shaped pocket) → 0 sampled positions below the required tip Z (ball: `top − R + sqrt(R² − d²)`; flat: `top`), and cut length above the dome threshold > 20.
- `rough: a flat cutter stays out of ${shape}` :231; `cleanup: a flat cutter stays out of ${shape}` :239 (stepover 0.4).
- `finish parallel at 45 degrees: a keep-down link does not cut across a standing inside corner` :251.
- `${label} reaches the top of ${plate} at Z ${top}, and no further` :286 → > 20 mm cut at the plate top (tops 2 and 2.5; rough and cleanup).
- `a pocket sunk into a block is the block below the floor and the frame above it` :325.
- `a ball clears a wall top at top - r + sqrt(r^2 - d^2), and stock to leave lifts that by exactly itself` :340 (1e-9).
- `a clear pass comes back as its own only run, and a pass into a wall stops a radius short of it` :353 → run start x in [3 + R − 1e-3, 3 + R + R/16].
- `a closed ring broken by a wall rejoins across its seam into one open run` :370.

**T/surfaceStepdown3dDecimation.test.ts (648)**
- `test_ring_simplifier_bounds_deviation` :305 → kept < ¼ of vertices, ≥4, closed to 1e-12; worst ≤ reported deviation + 1e-12 ≤ tolerance; spiky ring and rectangle untouched (deviation 0); sliver keeps non-zero area.
- `test_coarse_mesh_pays_no_margin` :391 → `decimationTolerance < 1e-9`, ≥2 levels.
- `test_decimation_thins_slice_contours` :466 → 0 < tolerance < 0.02 + 1e-12; kept < raw/4.
- `test_decimated_keep_out_contains_the_true_slice` :488 → true slice area > 1000; leak ≤ 1e-3; ≥2 levels checked.
- `test_slice_vertex_budget_refuses_a_mesh_it_cannot_bound` :524 → 30 000 points: not ok, 0 moves, exactly 1 warning with vertices > budget.
- `test_decimation_cost_ratio` :553 **[perf]** → 4000 points, ratio < 0.042.

**T/surfaceStepdown3dFloorLevels.test.ts (456)** — tool Ø3.175; threshold square side `sqrt(π)·r` = 2.8135; block 40², top 5, recess floor 2.9, stepdown 2.07.
- `test_plateau_under_the_tool_disc_earns_no_level` :329; `test_plateau_over_the_tool_disc_keeps_its_level` :345 (level and critical Z at 2.9 ± 1e-6).
- `test_the_bound_tracks_stock_to_leave_radial` :365 → bound is `π(r + leave)²`.
- `test_a_plateau_split_below_z_tolerance_counts_once` :387.
- `test_quantized_depth_map_collapses_to_the_stepdown` :401 → 144 distinct flat Zs: levels ≤ plain stepdown levels; exactly one critical Z at 0 (1e-6).

**T/camOperationSmoke.test.ts (1776)** — mesh cases only: `rough_surface: generates toolpath + posts` :1725, `finish_surface: generates toolpath + posts` :1735 (`3d-imported-block-test3.camj`), `finish_surface_cleanup: generates toolpath + posts` :1745 (`model-in-pocket.camj`) → moves > 0 and G-code includes `M30`; `assertEntrySafe` :319 requires the program to open with a rapid.

**T/pocketModelProtection.test.ts (260)** — tool from `makeTool` :37; capped model inside a pocket, floor Z 1, stock 6.
- `testPocketProtectsCumulativeModelShadow` :208 → for rough offset / rough parallel / finish: floor cuts exist at z = 1 (1e-9); nearest floor cut to cap centre (5,4) ≥ r − 1e-6; nearest to exposed cavity centre (7,4) ≤ r + 1e-6.
- `testPocketFallsBackForAnOpenModelSlice` :243 → `surface3dOpenMesh`; no cut moves.

### L2. Procedural mesh builders

| Builder | file:line | Shape / formula | Defaults, triangles |
|---|---|---|---|
| `slopeTestMesh(surface, width=60, height=24, cell=1)` | F/surfaceSlopeFixtures.ts:25 | Closed heightfield `z = surface(x,y)` on a regular grid from (0,0); skirt down to z = −4; fan bottom | 60×24: 2880 top + 336 skirt + 166 bottom = 3382 |
| `surfaceTestProject(mesh, diameter=2)` | F/surfaceSlopeFixtures.ts:55 | Wraps a mesh as model id `hills-model`, asset `slope-mesh`, ball tool, parallel finish, stepover 0.25, stock = mesh XY rect, thickness = maxZ | — |
| `mixedSlopeHeight(x)` | F/surfaceSlopeFixtures.ts:83 | `2 + min(x,20)·tan10° + clamp(x−20, 0, 20) + max(0, x−40)·tan10°` | — |
| `buildGuitarMesh({cell=1, ledge=5, shoulderRise=11, shoulderWidth=62, domeRise=3, rimHeight=6})` | F/guitarTopFixture.ts:122 | 332×470 mask = (LOWER ∪ UPPER discs) − waists − cutaway (:49–:53); `carveHeight` :78 = rim + shoulderRise·smoothstep(u/62) + domeRise·smoothstep(u/170), u = chamfer distance inward − ledge; outside mask z = 0; skirt to −4 | cell 1: 312 080 + 3208 + 2 = 315 290 |
| `hillsStlDataUrl({spanX=80, spanY=60, cell=0.4, baseZ=2, plateauZ=10})` | F/waterlineHillsFixture.ts:131 | `hillsHeight` :96: max of five raised-cosine domes `base + h/2·(1 + cos(πd/r))` (table :77), clipped at plateauZ, plus a ramp rising 4 for x > 0.725·spanX; skirt and bottom at z = 0; ASCII STL data URL | 60 000 + 1400 + 2 = 61 402 |
| `hillsWaterlineProject(opts)` | F/waterlineHillsFixture.ts:239 | Ø3 ball (default), waterline, stepdown 0.5, stepover 0.1, feed 1000, stock rect (−5,−5, span+10), thickness plateauZ | — |
| `mesaStlDataUrl({span=40, baseZ=2, topZ=8, topHalf=4, wallSlope=0.5})` | F/waterlineMesaFixture.ts:120 | Square truncated pyramid: top square half 4 at z 8, foot half = topHalf + wallSlope·(topZ − baseZ) = 7 at z 2, surrounded by base quads | 2 + 8 + base quads (≈18; underside not checked) |
| `projectWithFeatures` / `replaceProjectFeatures` / `resolvedFeature` / `asSketchFeature` | F/projectFixtures.ts:51/:56/:68/:79 | Project assembly helpers, not meshes | — |
| `makeAsciiStlBase64` / `makeWedgeObjBase64` | E/importedMesh.test.ts:52/:75 | One triangle (0,0,0),(2,0,0),(0,3,4) | 1 |
| `makeCubeMesh(ox,oy,oz,side)` / `makeUnweldedCubeMesh` / `concatMeshes` | E/importedMesh.test.ts:477/:594/:506 | Indexed cube (8 verts) / per-face duplicated verts | 12 |
| `makeBoxMesh()` / `offsetBoxMesh(dx,dy,dz)` | E/importedModelTransform.test.ts:44; E/modelOrientation.test.ts:56/:69 | Box 2×1×3 at origin | 12 |
| `makeFrustumStlBase64()` (exported) / `makeFrustumObjBase64` | src/import/stl.test.ts:40; obj.test.ts:39 | Base 12×8 at z 0, top (4..8)×(2..6) at z 6 | 12 |
| `makeTwoCubesStlBase64` / `makeArtifactStlBase64` | src/import/stl.test.ts:162/:75 | Cubes side 10 at x 0 and 20; artifact mesh not read in detail | 24 / — |
| `appendBox` / `makeBoxes([[minX,maxX,minY,maxY,minZ,maxZ]…])` | T/meshSlicing.test.ts:58/:94 | Axis-aligned boxes | 12 each |
| `appendVerticalQuad(v, i, a, b)` / `ringColumns(count, radius, span)` / `wallMesh(columns, closed)` | T/meshSlicing.test.ts:106/:140/:150 | Vertical wall quads between XY columns; open or closed ring | 2 per quad |
| `makeSteppedStlDataUrl` | T/finishSurface.test.ts:131 | Box (0,0,0)–(20,10,1) plus boss (8,3,1)–(12,7,4) | 24 (two `addBoxFaces`) |
| `makeTaperedStlDataUrl` | T/finishSurface.test.ts:139 | Frustum base 20×10, top (8..12)×(3..7) at z 4 | 12 |
| `makeConeStlDataUrl` | T/finishSurface.test.ts:174 | Cone centre (10,5), r 5, base z 0, apex z 4, 64 segments | 128 |
| `makeUnevenTwinConeStlDataUrl` | T/finishSurface.test.ts:206 | Cones at (8.8,5) r 4 apex 3 and (11.2,5) r 4 apex 4, overlapping | 256 |
| `makePocketBlockStlDataUrl` | T/finishSurface.test.ts:236 | Block 20×10×4 with open pocket (6..14)×(3..7), floor z 2 | 14 quads = 28 |
| `makeOffsetFrustumStlDataUrl(ox, oy, inverted=false)` | T/roughSurface.test.ts:41 | Same 12×8×6 frustum; `inverted` swaps base and top (overhang) | 12 |
| `appendMeshBox`, `makePocketBlockProject`, `makeOpenSliceProject`, `makeMixedSliceProject` | T/roughSurface.test.ts:393/:463/:541/:596 | Box meshes; pocket block; open wall; closed + open mix | not counted |
| `makeFrustumStlDataUrl`, `makePocketBlockProject`, `makeSolidBlockProject`, `makeOpenSliceProject` | T/finishSurfaceCleanup.test.ts:39/:252/:344/:412 | As above for cleanup | not counted |
| `boxMesh(box)` | T/finishSurfaceCliffs.test.ts:111; finishSurfaceNeighbours.test.ts:69; roughSurfaceNeighbours.test.ts:65 | Box from `{x0,y0,x1,y1,bottom,top}` via `serializeImportedMesh` | 12 |
| `step`, `cone`, `coneWithCavity` | T/finishSurfaceCliffs.test.ts:89–:91 | `x<20 ? 3 : 8`; `8 − 0.15·hypot(x−20, y−20)`; cavity z 2 in (22..30)×(14..26); on `slopeTestMesh(…, 40, 40, 0.25)` | 51 200 top |
| `ramp(deg)`, `dome` | T/finishSurfaceConstantScallop.test.ts:~82 | `2 + y·tan(deg)`; `2 + 8·max(0, 1 − ((x−30)/30)² − ((y−12)/12)²)` | 60×40 cell 1 |
| `domeAt(cx, cy)` | T/surfaceRetainedMaterial.test.ts:55 | `6·max(0, 1 − r²/64)` | 40×24 cell 0.5 |
| `buildReliefMesh(pointCount, sawtooth)` | T/surfaceStepdown3dDecimation.test.ts:100; finishSurfaceWaterlineDecimation.test.ts:135 (`buildTube` :102) | Open tube, radius `40 + 3·sin 8θ + 0.4·sin 37θ (± 0.1 sawtooth)`, bottom ring scaled ×1.05 at z 0, top at z 3 | 2 × pointCount |
| `makeRecessedFloorProject(side, leave, eps)` / `makeQuantizedDepthMapProject` | T/surfaceStepdown3dFloorLevels.test.ts:188/:271 | 40² block top 5 with square recess at 2.9; 12×12 grid of 2 mm cells each at `1 + k·0.02` | not counted |
| `makeCappedModelPocket(openSlice=false)` | T/pocketModelProtection.test.ts:147 | Four boxes z 0..2 forming a ring (2..10 × 1..7) plus cap (4..6 × 3..5, z 2..6); open variant is one vertical quad | 60 / 2 |
| `planeMap(deg, rotation, scale)` | T/finishSurfaceSlope.test.ts:~30 | 20×16 height map of a tilted plane (not a mesh) | — |

### L3. `.camj` fixtures containing imported meshes

Common: JSON, units **inch**, stock rect 4×3, origin `{x:0, y:3, z:0.75}`. Mesh lives in top-level `modelAssets[<meshAssetId>]` = `{storage:"mesh-v1", sourceFormat:"stl", vertexCount, triangleCount, positions, indices, bounds}`; `positions` = base64 of little-endian Float32 xyz, `indices` = base64 of little-endian Uint32 (verified by decoding; decoded bounds equal the `bounds` field). Positions are already in project space and units. The feature's `stl` block holds `{format, scale:1, axisSwap:"none", meshAssetId, silhouettePaths, topViewDataUrl}` (PNG data URL, most of the file size); no `fileData`, no `orientation`.

**E/test-fixtures/3d-imported-block-test3.camj** — 98 012 bytes, format version 1.0 (features carry geometry inline, no `featureDefinitions`), stock thickness 0.75.
- Features: `stl` / `model`, z 0..0.7 (maxZ 0.699999988); `polygon` / `add` "Rect 2", z 0..0.75, bbox x 2.5..3.98, y 0.11..1.5 (overlaps the model corner).
- Mesh: 2388 vertices, 1828 triangles, bounds x 0.5..3.5, y 0.75..2.5, z 0..0.7.
- Tool: 1/8" flat endmill, Ø0.125, maxCutDepth 0.75.
- Ops (all stepdown 0.05, stepover 0.32, feed 18, plunge 8, 18000 rpm, conventional, `feature_first`): `rough_surface` offset, stock-to-leave radial 0.04 / axial 0.04; `finish_surface` parallel angle 0, stock 0; `finish_surface` waterline, stock 0.
- Loaded by: T/finishSurface.test.ts, finishSurfaceCleanup.test.ts, finishSurfaceSlopeParity.test.ts, surfaceOperationValidation.test.ts, camOperationSmoke.test.ts, pocketPatterns.test.ts, clearingControlEffects.test.ts, parityCorpus.ts; src/app/toolpathCacheGuards.test.ts, src/app/toolpathGeneration/moveTransport.test.ts, E/operations/camPlan/createCamPlan.test.ts; e2e camOperations / camSurfaceFinish specs.

**E/test-fixtures/model-in-pocket.camj** — 61 786 bytes, version 1.0, stock thickness 0.75.
- Features: `stl` / `model`, z 0..0.75; `rect` / `add`, z 0..0.75, x 0.125..3.875, y 0.125..2.875; `rect` / `subtract`, z 0.5..0.75, x 0.25..3.75, y 0.25..2.75 (pocket floor at 0.5).
- Mesh: 1104 vertices, 732 triangles, bounds x 0.5..3.5, y 0.5..2.5, z 0..0.75.
- Tool: 1/8" flat endmill Ø0.125.
- Ops: `rough_surface` offset, stepdown 0.05, stepover 0.32, stock 0.04 / 0.04; `finish_surface_cleanup` (stored pattern parallel), stepdown 0.03937 (1 mm), stepover 0.32, stock 0, finishWalls and finishFloor true.
- Loaded by: T/finishSurfaceCleanup.test.ts (and finishSurfaceCleanup.ts comment), finishSurfaceDepthClamp.test.ts, finishSurfaceSlopeParity.test.ts, camOperationSmoke.test.ts, pocketPatterns.test.ts, clearingControlEffects.test.ts, parityCorpus.ts; src/app/toolpathCacheGuards.test.ts.

**E/test-fixtures/issue-401-cone-finish.camj** — 355 988 bytes, version 3.0 (`featureDefinitions` + instance `transform`), stock thickness 2.
- Feature: `stl` / `model` "cone", z 0..1.75, instance transform translate (2, 1.5); silhouette profile has 136 segments.
- Mesh: 192 vertices, 94 triangles (unwelded), bounds x,y ±1.49496, z 0..1.75 (local frame; the transform places it).
- Tool: 6 mm ball endmill, Ø0.23622, maxCutDepth 0.70866.
- Ops (stepdown 0.023622 = 0.6 mm, stepover 0.067, feed 23.622, plunge 8.661, 16000 rpm, `arcFittingEnabled` true, `waterlineAdaptiveRefinement` true, `waterlineMicroStepover` 0.015827, threshold 0, max rings 0, tip stepdown 0): `finish_surface` parallel; `finish_surface` waterline.
- Loaded by: T/surfaceOperationValidation.test.ts, finishSurfaceSlopeParity.test.ts; src/app/toolpathCacheGuards.test.ts.

Other: `ldman-splash-final.camj` is only mentioned in comments (T/finishSurfaceConstantScallop.test.ts:55, finishSurfaceWaterlineDecimation.test.ts); the file is not in the repo.
`public/examples/`: badge.camj (66 999 bytes) no mesh; purecutcnc.camj (19 316) no mesh; t-style-body.camj (60 269) no mesh. No other `test-fixtures/*.camj` has `modelAssets`.

### L4. The oracle in surfaceOperationValidation.test.ts

Two halves, only the first is independent of the product:
1. **Target surface, independent rasterisation** (`rasterizeTargetTopSurface` :85). Takes the transformed target mesh (`loadSTLTransformedGeometry`). For each triangle with |2D determinant| > 1e-15, visits every grid cell whose *centre* `(origin + (i + 0.5)·cell)` falls in the triangle's XY bbox, computes barycentric (u, v) with a −1e-9 / 1 + 1e-9 inclusion margin, interpolates z, and keeps the **maximum** per cell. Cells no triangle covers stay −∞. It does not use the generator's height map.
2. **Swept cutter** (`validateSweptSurface` :164) calls the product simulator `simulateOperationHeightfield(project, operation, result, {targetLongAxisCells: 300})` (E/simulation/replay.ts:206) and requires 0 simulation warnings. Grid: origin = stock bounds min, cell = longest stock axis / 300, `topZ` initialised to stock top (E/simulation/grid.ts). `applyMoveToGrid` (replay.ts:43) processes cut / plunge / lead-in / lead-out moves: for each cell centre within `r + 1e-9` of the XY segment, takes the closest-point parameter t, tool z = `z0 + t·dz`, and cut z = flat: tool z; ball: `z + r − sqrt(r² − d²)`; V-bit: `z + d / tan(angle/2)`; clamps to stock bottom and lowers `topZ` when lower by > 1e-9. This is exact per cell centre (analytic closest point), not sampled along the move. A Rust port needs its own equivalent or the comparison is circular.

Comparison: tolerance = **1.5 × cell size**. A cell is "stable interior" when it is ≥2 cells from the grid edge and every cell in its 5×5 neighbourhood is finite and within tolerance of it (this drops a two-cell band at every vertical wall, which a heightfield cannot represent). Per stable cell: gouge = target − simulated > tolerance; residual = simulated − target > tolerance. Peak = cell with the highest target z.

Assertions:
- `testConeFinishStrategies` :287 (cone fixture, parallel and waterline): stable cells > 0; **0 gouges**; **0 residuals** for both; waterline emits `projectedBand` and `projectedCap` moves; |simulated − target| at the peak ≤ tolerance for both; some `projectedCap` endpoint within one cell of the peak XY; regeneration is JSON-identical.
- `testHardEdgeOperationMatrix` :343 (block fixture; rough, parallel, waterline, plus a cleanup op synthesised from rough via `makeCleanupOperation` :271 with pattern offset, stock 0): 0 stable gouges, > 0 cuts, JSON-identical repeat for all four; rough peak stock `(simulated − target)` = `stockToLeaveAxial` (0.04 in) ± tolerance; parallel and cleanup peak within tolerance; waterline has `projectedBand` cuts; cleanup cuts at ≥4 distinct Z levels (6 dp).
With a 4 in stock, cell = 0.01333 in and tolerance = 0.02 in (0.508 mm) for both fixtures.

Related lighter oracles worth porting alongside: analytic-surface footprint probe `deepestCut` (T/finishSurfaceCliffs.test.ts:159, ≤ 0.05); box-body gouge `deepestGouge` (T/finishSurfaceNeighbours.test.ts, ≤ 0.01); retained-material `intrusions` (T/surfaceRetainedMaterial.test.ts:168, 1e-3); centred-difference slope oracle (T/finishSurfaceSlopeGuitar.test.ts:47).

### L5. Y-down notes

- **Import flips plan Y.** `flipImportedMeshPlanY` (E/importedMesh.ts:273, doc :209–:272) negates Y and reverses triangle winding when no axis swap ran; model export negates again (E/modelExport/assemble.ts:35, :113). DreamCarve (Y-up) should not flip. The assertion that encodes it: E/modelOrientation.test.ts:352–:353 `exportBounds.minY == −bounds.maxY`, `maxY == −bounds.minY`. `loadStlTriangleMesh` / `extractStlProfileAndBounds` tests themselves do not flip (bounds stay positive), and the fixtures above store project-space (already Y-down) positions, so a `.camj` mesh reused in DreamCarve is mirrored in Y relative to the source STL.
- **Rotation handedness** (modelOrientation §1 :143): rx=90 +Y→+Z, ry=90 +Z→+X, rz=90 +X→+Y are right-handed in the stored mesh frame. In PureCutCNC that frame is Y-down project space, so on screen the rotations appear mirrored; re-derive which frame DreamCarve applies orientation in before copying the expected signs. §4 expectations (Y −1..2 after X90 about the bounds centre) are frame-neutral given the same matrix.
- **Winding / climb-conventional**: `isClockwise` = `signedArea < 0` using the standard shoelace (T/geometry.ts:212), and the test comments call that "CCW (Y-up math convention)" (T/finishSurface.test.ts:2096). Numerically it is the mathematical convention, but in Y-down machine space a "CCW" loop is physically clockwise. Affected assertions: `testApplyContourDirectionBySide*` :2117–:2178 (tool-inside: conventional keeps CCW outer / CW hole, climb reverses; tool-outside "around" role is the opposite), `testWaterlineClimbWindsCorrectlyOnBothSides` :2225 (climb: outer wall loop not clockwise, pocket loop clockwise), `testWaterlineConventionalWindsOppositeOfClimb` :2266. Since G-code export negates Y, the physical direction is the mirror of these signs: re-derive climb vs conventional from spindle direction rather than copying.
- `climb and conventional wind the same contours in opposite directions` (T/finishSurfaceConstantScallop.test.ts:268) only asserts the two signed areas cancel, so it is sign-agnostic and safe to port.
- **Preview axis mapping** (E/importedModelTransform.test.ts:158–:166, modelOrientation.test.ts:277–:286): three.js world (x, y, z) = (model X, model Z, model Y). Renderer-specific.
- **`Matrix2D` cases** (importedModelTransform.test.ts:135): `rotated {a:0,b:1,c:−1,d:0}` is +90° mathematically but appears clockwise on a Y-down canvas. Bounds-only assertions are unaffected.
- **Origin** in all three fixtures is `{x:0, y:3}` on a 4×3 stock: in Y-down that is the stock's front-left corner as machined. A Y-up port of the fixtures needs y → 3 − y (or −y) for features, silhouettes, mesh and origin together.
- Sign-independent (safe verbatim): all Z assertions, slope tests (x-only bands), neighbours / cliffs / retained-material boxes (bounds only), meshSlicing areas (`polygonArea` takes `Math.abs`, T/meshSlicing.test.ts:34), scallop maths.

## M. Y-down-specific items to re-derive for a Y-up port

PureCutCNC stores and computes in a Y-down project frame and mirrors Y once at export (`dy = origin.y - point.y`, `E/gcode/utils.ts:33-34`). All of its geometry code uses the ordinary shoelace sign (`signedArea`, `isClockwise = signedArea < 0`, `T/geometry.ts:200-214`), so its "clockwise" is numeric in project space and is the opposite turn on the machine. DreamCarve is Y-up with no mirror at export, so anything expressed as a numeric winding or a rotation sign that reaches the machine is mirrored relative to PureCutCNC.

| # | Item | Where | PureCutCNC rule | Y-up port |
|---|---|---|---|---|
| 1 | Mesh import Y negation | `E/importedMesh.ts:220-280` | `y = -y` on import; export negates again | Do not negate. The stored mesh is the file's own frame. |
| 2 | Winding after axis swap | `importedMesh.ts:273-280` | Reverse triangle winding only when `axisSwap === 'none'` (the negation is the mirror; one swap cancels it) | Inverted: with no negation, **a swap alone is a mirror**, so reverse winding when a swap is applied and not otherwise. |
| 3 | Mirrored instance transform | `E/csg.ts:303-369` | Index copied unchanged for any `Matrix2D` | Decide explicitly: reverse winding when `a*d - b*c < 0`. Matters for anything that reads face orientation (top-view shading; the height map and slicer do not). |
| 4 | Orientation rotation signs | `E/importedModelTransform.ts:127-149` | Right-handed `Rz*Ry*Rx` in the stored (Y-negated) frame | Same matrix in a Y-up frame turns the model the other way as seen by the user. Choose the DreamCarve frame first, then derive expected values; do not copy `modelOrientation.test.ts` signs blind. |
| 5 | Stock alignment at import | `importModelFile.ts:~140-150` | `dy = stock.maxY - maxY` (front edge in Y-down) | Re-derive which stock edge is "front". |
| 6 | Climb vs conventional table | `T/geometry.ts:229-238, 263-325` | conventional = Clipper's natural output unchanged; table: tool-inside + climb -> CW, tool-inside + conventional -> CCW, tool-outside + climb -> CCW, tool-outside + conventional -> CW (numeric) | Mirror every entry, or better derive from first principles: with a clockwise spindle (M3) climb milling keeps the material on the cutter's right. Check against the existing DreamCarve 2.5D rule and the golden corpus. |
| 7 | Waterline ring direction | `T/finishSurfaceWaterline.ts:2284-2346` | Tool side found geometrically (7x7 samples against the slice), then item 6 | The side test is frame-free; only the final winding choice flips. |
| 8 | Constant-scallop direction | `T/finishSurfaceConstantScallop.ts:163-214` | Containment-depth parity gives the side, then item 6 | As item 7. Open fragments may be reversed afterwards, so direction is not guaranteed on them in either frame. |
| 9 | Rough and cleanup ring direction | `T/roughSurface.ts`, `T/finishSurfaceCleanup.ts` via `applyContourDirection` | conventional = as Clipper returns, climb = reversed; outer and island loops are reversed alike | Flips with item 6. |
| 10 | Helix entry rotation | `T/entry.ts:223-232` | "Positive project-space rotation becomes clockwise after the Y-down to machine transform"; climb -> -1 internal, +1 external | Sign inverts. |
| 11 | Raster angle | `T/finishSurfaceParallel.ts:720-743`, `T/pocket.ts` `buildPocketParallelSegments` | `pocketAngle` rotates by the standard matrix in project space | The same number is the mirrored angle on the machine: `+30` in PureCutCNC cuts at `-30` in machine space. Define the DreamCarve angle as counter-clockwise from machine +X and negate when comparing with PureCutCNC output. |
| 12 | Raster start edge and order | `finishSurfaceParallel.ts:750-754` | First scanline at the smallest rotated Y, first chunk at the smallest rotated X | Numeric min Y is the far edge in PureCutCNC's machine frame and the near edge in Y-up. Affects deterministic order and golden comparisons, not correctness. |
| 13 | Constant-scallop piece order | `T/constantScallopField.ts:345-363` | Sort by (level, minY, minX, ...) | Same remark as item 12. |
| 14 | Silhouette winding conventions | `T/modelSection.ts:81-89, 140-144`; `finishSurfaceParallel.ts:593-600` | Silhouettes clockwise for direct offsetting, counter-clockwise (reversed) for cumulative non-zero unions; slices `normalizeWinding(.., false)` | Keep the **sign** convention consistent inside the port; the words clockwise and counter-clockwise swap meaning. Mixed orientations cancel under non-zero fill. |
| 15 | Clipper `Area > 0` as "outer ring" | `finishSurfaceWaterline.ts:1137-1138, 740` | Sign of Clipper area | Flips only if the port mirrors Y before clipping; a native Y-up port keeps it. |
| 16 | Fixture meshes | `E/test-fixtures/*.camj` | Positions and silhouettes are already Y-negated project space; origin `{x: 0, y: 3}` on a 4 x 3 stock | Converting a fixture needs `y -> -y` (or `3 - y`) on mesh, silhouettes, features and origin together, plus triangle winding reversal. |

Frame-free and safe to port as written: mesh slicing (B), the height map and drop-cutter kernel (C), all Z rules (levels, depth clamp, axial leave, shadow accumulation), the slope filter (absolute differences), the geodesic field, retained-material and neighbour tests (containment and distance), scallop maths (G), offsets by signed delta on consistently wound paths.

## Findings that the design spec should decide on

1. **Feeds on descending 3D moves** (D, E, F): surface-following `cut` moves and keep-down links run at full cut feed whatever their slope; only vertical `plunge` moves take the plunge feed. A plunge-limited `feedScale` exists for ramp entries and is not applied to surface moves. DreamCarve's safety rule on plunge rates needs an explicit decision here.
2. **Safe Z ignores the model top** (K): stock thickness plus clearance only.
3. **Roughing clears only a one-pass ring outside the silhouette** (H), not the surrounding stock; and never clears under an overhang.
4. **Slices exactly on a flat face are empty**; every caller samples a hair above (B).
5. **Height-map kernel tests cell centres only**, with no half-cell allowance, and has formulas for ball, V and flat only (C). Tapered ball nose and bull nose fall into the flat branch.
6. **Parallel finish does no point simplification** and ignores cut direction (D).
7. **Radial stock to leave does nothing to a parallel finish surface**; only axial leave lifts it (C, D). Waterline is the reverse: radial leave offsets the rings, axial leave only raises the bottom level (E).
8. **Waterline adaptive refinement is off whenever a region feature is present** (E).
9. **Open meshes**: open chains are counted, never closed; with no closed section at a level the whole stored silhouette is protected and `surface3dOpenMesh` is raised (B, H, J.6).
10. **Budgets refuse rather than degrade**: 50 000 contour vertices per rough level, 12 000 per waterline slice, both ending in zero moves; the height map instead coarsens to 1 000 000 cells with a warning.
11. **Silhouette holes are filled** by consumers, and the silhouette is an import-time approximation (96 slices by default) that the outer-wall band and the parallel coverage both depend on (A, H, D).
12. **Third-party dependencies in the path**: `manifold-3d` (silhouette projection, with a slicing fallback that needs none), three.js `STLLoader` and vertex merge, and Clipper for every 2D boolean and offset.
