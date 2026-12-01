// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0

/**
 * Write a PureCutCNC project's placed model mesh as a binary STL in
 * DreamCarve's frame, for the surface parity cases (phase 7, slices 10
 * and 11; docs/specs/phase-7/design.md, "Slices").
 *
 *   npx tsx mesh-export.ts --purecutcnc ../purecutcnc \
 *     --project ../purecutcnc/src/engine/test-fixtures/3d-imported-block-test3.camj \
 *     --out ../../tests/fixtures/models/block-test3.stl
 *
 * A surface parity case needs the same model in both programs. This
 * asks PureCutCNC for the mesh its own generators cut, the model as its
 * feature places it (`loadSTLTransformedGeometry`: orientation, scale,
 * the instance transform and the fit to the feature's Z range), and
 * writes it where a DreamCarve project with the same stock has it:
 *
 *   x_mm = (x − origin.x) · scale
 *   y_mm = (origin.y − y) · scale
 *   z_mm = z · scale
 *
 * with `scale` 25.4 for an inch project and 1 for a millimetre one.
 * PureCutCNC's project frame is Y-down, and its post-processor writes
 * `origin.y − y` (`src/engine/gcode/utils.ts`), so this is its machine
 * frame in plan: Y-up, the work origin at (0, 0). Z is kept from the
 * stock's bottom, as DreamCarve has it, whatever the origin's Z. With the
 * origin at a stock corner that is DreamCarve's project space; with it
 * elsewhere the DreamCarve project places the model by the same offset.
 *
 * Negating Y mirrors the mesh, so every triangle's last two corners are
 * exchanged: the faces stay counter-clockwise seen from outside
 * (`docs/research/purecutcnc-surface-digest.md`, M16). Normals are
 * written from the corners as written.
 *
 * `--feature <id>` picks one model; without it every model of the
 * project is written into the one file, in the project's order. The
 * output is byte-identical run to run.
 *
 * Dev-only tool, not part of the Cargo workspace.
 */

import { execFileSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { basename, dirname, join, resolve } from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const repoRoot = resolve(here, '..', '..')

function arg(name: string, fallback?: string): string {
  const i = process.argv.indexOf(`--${name}`)
  if (i !== -1 && process.argv[i + 1]) return process.argv[i + 1]
  if (fallback !== undefined) return fallback
  console.error(`mesh-export: missing --${name}`)
  process.exit(2)
}

function optionalArg(name: string): string | null {
  const i = process.argv.indexOf(`--${name}`)
  return i !== -1 && process.argv[i + 1] ? process.argv[i + 1] : null
}

const checkout = resolve(arg('purecutcnc', join(repoRoot, '..', 'purecutcnc')))
const projectPath = resolve(arg('project'))
const outPath = resolve(arg('out'))
const onlyFeature = optionalArg('feature')

async function load<T>(relativePath: string): Promise<T> {
  return (await import(pathToFileURL(join(checkout, relativePath)).href)) as T
}

type Json = Record<string, unknown>

interface TransformedMesh {
  positions: Float32Array
  index: Uint32Array
}

interface Engine {
  normalizeProject: (input: Json) => Json
  resolvedProjectFeatures: (project: Json) => Json[]
  loadSTLTransformedGeometry: (feature: Json, project: Json) => TransformedMesh | null
}

async function engine(): Promise<Engine> {
  const [format, features, csg] = await Promise.all([
    load<Pick<Engine, 'normalizeProject'>>('src/store/helpers/projectFormat.ts'),
    load<Pick<Engine, 'resolvedProjectFeatures'>>('src/store/helpers/resolveFeatures.ts'),
    load<Pick<Engine, 'loadSTLTransformedGeometry'>>('src/engine/csg.ts'),
  ])
  return { ...format, ...features, ...csg }
}

function upstreamCommit(): string {
  return execFileSync('git', ['-C', checkout, 'rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
}

type Vec3 = [number, number, number]

async function main(): Promise<void> {
  const e = await engine()
  const project = e.normalizeProject(JSON.parse(readFileSync(projectPath, 'utf8')) as Json)
  const units = String((project.meta as Json).units)
  const scale = units === 'inch' ? 25.4 : 1
  const origin = project.origin as { x: number; y: number }

  const models = e
    .resolvedProjectFeatures(project)
    .filter((feature) => feature.kind === 'stl')
    .filter((feature) => onlyFeature === null || feature.id === onlyFeature)
  if (models.length === 0) {
    throw new Error(
      onlyFeature === null
        ? 'mesh-export: the project has no imported model'
        : `mesh-export: the project has no imported model with id ${onlyFeature}`,
    )
  }

  const triangles: Array<[Vec3, Vec3, Vec3]> = []
  for (const feature of models) {
    const mesh = e.loadSTLTransformedGeometry(feature, project)
    if (!mesh) throw new Error(`mesh-export: PureCutCNC has no mesh for model ${String(feature.id)}`)
    const corner = (i: number): Vec3 => [
      (mesh.positions[i * 3] - origin.x) * scale,
      (origin.y - mesh.positions[i * 3 + 1]) * scale,
      mesh.positions[i * 3 + 2] * scale,
    ]
    for (let t = 0; t + 2 < mesh.index.length; t += 3) {
      // Y was negated, which mirrors the mesh: exchange two corners so the
      // face is still counter-clockwise seen from outside.
      triangles.push([corner(mesh.index[t]), corner(mesh.index[t + 2]), corner(mesh.index[t + 1])])
    }
  }

  // Binary STL: an 80-byte header, a count, then 50 bytes a triangle
  // (a normal, three corners, two bytes of nothing), little-endian.
  const bytes = Buffer.alloc(84 + 50 * triangles.length)
  const note = `DreamCarve mesh-export of ${basename(projectPath)}, PureCutCNC ${upstreamCommit().slice(0, 12)}, mm, Y-up`
  bytes.write(note.slice(0, 80), 0, 'ascii')
  bytes.writeUInt32LE(triangles.length, 80)
  const min: Vec3 = [Infinity, Infinity, Infinity]
  const max: Vec3 = [-Infinity, -Infinity, -Infinity]
  triangles.forEach(([a, b, c], index) => {
    const u: Vec3 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    const v: Vec3 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]]
    const n: Vec3 = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
    const length = Math.hypot(n[0], n[1], n[2])
    const normal: Vec3 = length > 0 ? [n[0] / length, n[1] / length, n[2] / length] : [0, 0, 0]
    let at = 84 + 50 * index
    for (const vector of [normal, a, b, c]) {
      for (const value of vector) {
        // `-0` and `0` are different bytes; write one of them.
        bytes.writeFloatLE(value === 0 ? 0 : value, at)
        at += 4
      }
    }
    for (const p of [a, b, c]) {
      for (let axis = 0; axis < 3; axis += 1) {
        min[axis] = Math.min(min[axis], p[axis])
        max[axis] = Math.max(max[axis], p[axis])
      }
    }
  })

  mkdirSync(dirname(outPath), { recursive: true })
  writeFileSync(outPath, bytes)
  const span = (axis: number): string => `${min[axis].toFixed(4)}..${max[axis].toFixed(4)}`
  console.log(
    `mesh-export: wrote ${outPath} (${models.length} model(s), ${triangles.length} triangles, ` +
      `units ${units} × ${scale}; x ${span(0)}, y ${span(1)}, z ${span(2)} mm)`,
  )
}

main().catch((err: unknown) => {
  console.error(err)
  process.exit(1)
})
