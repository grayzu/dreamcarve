// Copyright (c) 2026 SolidCraft contributors
// Copyright 2026 The DreamCarve Contributors
// SPDX-License-Identifier: Apache-2.0
//
// Ported and modified from SolidCraft:
//   crates/io/src/threemf.rs (read_3mf and what it calls), at commit
//   96f8d1b3be26

//! 3MF packages (`docs/specs/phase-7/design.md`, "Reading a mesh";
//! functional 128 and 130, acceptance 161).
//!
//! The format is the 3MF Core Specification, version 1.4.0, of the 3MF
//! Consortium (<https://github.com/3MFConsortium/spec_core>), published
//! as ISO/IEC 25422. Read from it, by section:
//!
//! - **The package** (2.1, appendix C): a zip whose root relationships
//!   (`_rels/.rels`) name the 3D model part by a relationship of the
//!   StartPart type. That part alone is read.
//! - **`<model>`** (3.4): `unit` (micron, millimeter, centimeter, inch,
//!   foot, meter; millimeter when absent) and `requiredextensions`.
//! - **Objects** (chapter 4): `<object>` with a `<mesh>` of `<vertex x y
//!   z>` and `<triangle v1 v2 v3>`, or with `<components>` that place
//!   other objects.
//! - **Build items** (3.4.3): `<item objectid transform>`; only what an
//!   item names is output.
//! - **Transforms** (3.3): twelve numbers `m00 m01 m02 m10 … m32`, the
//!   first three columns of a row-major 4 × 4 matrix whose last column
//!   is 0, 0, 0, 1. A point is a row on the left of it, so
//!   `x′ = x·m00 + y·m10 + z·m20 + m30`, and the last three numbers are
//!   the move, in the model's unit.
//! - **Extensions** (2.3.1, 2.3.3.1): elements and attributes of any
//!   other namespace are passed over.
//!
//! Taken from SolidCraft's reader: the bounded reading of a zip entry,
//! the name a part is looked up by, the transform as twelve numbers with
//! its composition, the walk that flattens components under a triangle
//! budget with a depth bound and a loop check, copying only the vertices
//! an object's triangles name, and reversing a triangle's winding under
//! a transform that mirrors (3.3: the volume must keep its sign).
//!
//! Not taken: the Production extension (objects in other model parts),
//! slicer settings, materials and colours, face tags, and the writer.
//! The XML is read as a tree with `roxmltree`, where SolidCraft reads a
//! stream of events.
//!
//! Where the two differ the specification is followed:
//!
//! - The model part is the one the StartPart relationship names. With no
//!   such relationship the file is not a 3MF package and is refused;
//!   SolidCraft falls back to `3D/3dmodel.model`, and takes any
//!   relationship whose type ends in `/3dmodel`.
//! - Elements are matched in the core namespace, so an extension's
//!   element with a core element's name is not mistaken for it.
//! - Only objects of type `model` are cut (4: supports may be ignored,
//!   and `other` is never output).
//! - A file is refused whole when a build item cannot be placed, where
//!   SolidCraft keeps the items it could place (functional 128).
//!
//! - A required extension that is not supported means a consumer must
//!   not process the file (3.4), and the file is refused naming it
//!   (the maintainer's decision of 2026-12-02). The core is the one
//!   namespace the reader supports: it reads none of an extension, the
//!   Production, Beam Lattice and Slice extensions included. An
//!   extension only declared, not required, is passed over with a note.
//!
//! A package is untrusted. Its entries are counted and a part's stated
//! size is checked before it is inflated, the inflating stops at the
//! allowance whatever the entry states, the XML tree is capped, and a
//! DTD is refused (2.3.2). Vertices are scaled to millimetres and moved
//! by their build item's transform as they are read, so a body is where
//! the file puts it. Nothing is turned for Y-up: 3MF is right-handed
//! with Z up (3.1), as DreamCarve is.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use dc_geometry::{Affine3, MAX_COORDINATE_MM, MAX_TRIANGLES};
use roxmltree::{Document, Node, ParsingOptions};

use super::{MeshBody, MeshFile, MeshUnits, ModelFormat, RawMesh, narrow};
use crate::xml_limits::{Over, over_limits};
use crate::{ImportError, ImportWarning};

/// The most a package's parts may unpack to, bytes, together: 512 MB
/// (design, "Reading a mesh").
pub(super) const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;
/// The most entries a package may have.
const MAX_ENTRIES: usize = 10_000;
/// The most the package's relationships part may unpack to, bytes. One
/// names a handful of parts.
const MAX_RELATIONSHIPS_BYTES: u64 = 1024 * 1024;
/// The most the model part may unpack to, bytes: 96 for each triangle a
/// model may have, 192 MB. A `<triangle>` naming three seven-digit
/// vertices is 50 bytes, and a mesh that shares its vertices has about
/// half as many as triangles, each a `<vertex>` of 55 bytes at nine
/// digits a coordinate: some 80 bytes a triangle, so a mesh at the limit
/// fits and one far over it does not. The part is parsed into a tree
/// that costs several times its size, and `roxmltree` has no bound on
/// attributes, so this, checked from the entry's stated size before
/// anything is inflated, is the bound on what parsing can cost.
const MAX_MODEL_PART_BYTES: u64 = 96 * MAX_TRIANGLES as u64;
/// The most nodes of XML the model part may be: four for each triangle
/// a model may have (itself and, sharing none, its three vertices) and
/// a million for everything else. A tree past this cannot be a mesh
/// within the limit.
const MAX_MODEL_NODES: u32 = 4 * MAX_TRIANGLES_U32 + 1_000_000;
/// [`MAX_TRIANGLES`], which is two million, as the `u32` a node count
/// is.
const MAX_TRIANGLES_U32: u32 = 2_000_000;
const _: () = assert!(MAX_TRIANGLES_U32 as usize == MAX_TRIANGLES);
/// The most attributes one element may have, namespace declarations
/// among them. A core element has under ten, and `roxmltree` compares
/// each attribute of an element with every one before it, so an element
/// of very many would cost their square.
const MAX_ATTRIBUTES: usize = 96;
/// The most namespaces beyond the core's a `<model>` may declare, and
/// the most prefixes `requiredextensions` may list. The published
/// extensions are a handful.
const MAX_EXTENSIONS: usize = 64;
/// How deep components may place components.
const MAX_COMPONENT_DEPTH: usize = 16;
/// How deep the XML's elements may nest. A core model is six deep
/// (`model`, `resources`, `object`, `mesh`, `vertices`, `vertex`), and
/// `roxmltree` reads a document by recursion with no bound of its own,
/// so a part nested deeper is refused before it is parsed.
const MAX_XML_DEPTH: usize = 128;

/// The 3D Model namespace (appendix C.3).
const CORE_NS: &str = "http://schemas.microsoft.com/3dmanufacturing/core/2015/02";
/// The StartPart relationship type (appendix C.2).
const START_PART: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
/// The namespace every XML document has for `xml:` attributes.
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// The extensions known by name, for a note that reads better than a
/// namespace: the 3MF Consortium's published ones.
const EXTENSIONS: [(&str, &str); 6] = [
    (
        "http://schemas.microsoft.com/3dmanufacturing/material/2015/02",
        "materials and properties extension",
    ),
    (
        "http://schemas.microsoft.com/3dmanufacturing/production/2015/06",
        "production extension",
    ),
    (
        "http://schemas.microsoft.com/3dmanufacturing/slice/2015/07",
        "slice extension",
    ),
    (
        "http://schemas.microsoft.com/3dmanufacturing/beamlattice/2017/02",
        "beam lattice extension",
    ),
    (
        "http://schemas.microsoft.com/3dmanufacturing/trianglesets/2021/07",
        "triangle sets extension",
    ),
    (
        "http://schemas.microsoft.com/3dmanufacturing/securecontent/2019/04",
        "secure content extension",
    ),
];

/// An extension as a note names it: its published name, or its namespace.
pub(crate) fn extension_name(namespace: &str) -> String {
    EXTENSIONS
        .iter()
        .find(|(uri, _)| *uri == namespace)
        .map_or_else(
            || format!("extension `{namespace}`"),
            |(_, name)| (*name).to_owned(),
        )
}

fn unreadable(reason: String) -> ImportError {
    ImportError::MeshUnreadable {
        format: ModelFormat::ThreeMf,
        reason,
    }
}

fn at(element: impl Into<String>, reason: impl Into<String>) -> ImportError {
    ImportError::MeshElement {
        element: element.into(),
        reason: reason.into(),
    }
}

const fn too_large() -> ImportError {
    ImportError::MeshTooLarge {
        limit: MAX_TRIANGLES,
    }
}

/// The bodies of a 3MF package: one a build item, in millimetres, where
/// the file puts it.
pub(super) fn read(bytes: &[u8]) -> Result<MeshFile, ImportError> {
    read_within(bytes, MAX_UNPACKED_BYTES)
}

/// [`read`] with the package's allowance given, so a test can pass it
/// without half a gigabyte.
fn read_within(bytes: &[u8], allowance_bytes: u64) -> Result<MeshFile, ImportError> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|e| unreadable(format!("it is not a zip package: {e}")))?;
    if archive.len() > MAX_ENTRIES {
        return Err(unreadable(format!(
            "the package has {} entries, and a 3MF may have {MAX_ENTRIES}",
            archive.len()
        )));
    }
    let relationships = read_part(
        &mut archive,
        "_rels/.rels",
        allowance_bytes.min(MAX_RELATIONSHIPS_BYTES),
    )?
    .ok_or_else(|| {
        unreadable("it is a zip with no `_rels/.rels`, so it is not a 3MF package".to_owned())
    })?;
    let part = start_part(&relationships)?;
    let left =
        allowance_bytes.saturating_sub(u64::try_from(relationships.len()).unwrap_or(u64::MAX));
    let xml = read_part(&mut archive, &part, left.min(MAX_MODEL_PART_BYTES))?.ok_or_else(|| {
        unreadable(format!(
            "its relationships name the model part `{part}`, which is not in the package"
        ))
    })?;
    let text = std::str::from_utf8(&xml).map_err(|e| {
        at(
            format!("model part `{part}`"),
            format!("it is not UTF-8: {e}"),
        )
    })?;
    let model = Model::parse(text)?;
    model.placed()
}

/// The name a part is looked up by: `%XX` escapes decoded, `\` as `/`,
/// no leading `/`, in lower case, since part names are compared without
/// regard to case (SolidCraft's `part_key`).
fn part_key(name: &str) -> String {
    let bytes = name.as_bytes();
    let hex = |k: usize| bytes.get(k).and_then(|h| char::from(*h).to_digit(16));
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&c) = bytes.get(i) {
        match (c, hex(i + 1), hex(i + 2)) {
            (b'%', Some(high), Some(low)) => {
                // Two hex digits are at most 255.
                out.push(u8::try_from(high * 16 + low).unwrap_or(b'%'));
                i += 3;
            }
            (b'\\', ..) => {
                out.push(b'/');
                i += 1;
            }
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out)
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

/// The part called `name`, unpacked; `None` when the package has none.
/// Refused when it would unpack to more than `limit_bytes`: by the size
/// its entry states, before anything is inflated, and again by what does
/// come out, since an entry can state any size.
fn read_part(
    archive: &mut zip::ZipArchive<Cursor<&[u8]>>,
    name: &str,
    limit_bytes: u64,
) -> Result<Option<Vec<u8>>, ImportError> {
    let wanted = part_key(name);
    let Some(index) = (0..archive.len()).find(|i| {
        archive
            .name_for_index(*i)
            .and_then(Result::ok)
            .is_some_and(|n| part_key(&n) == wanted)
    }) else {
        return Ok(None);
    };
    let too_large = || ImportError::MeshPackageTooLarge {
        part: name.to_owned(),
        limit_bytes,
    };
    let mut entry = archive
        .by_index(index)
        .map_err(|e| unreadable(format!("its part `{name}` cannot be opened: {e}")))?;
    if entry.size() > limit_bytes {
        return Err(too_large());
    }
    let mut out = Vec::new();
    (&mut entry)
        .take(limit_bytes.saturating_add(1))
        .read_to_end(&mut out)
        .map_err(|e| unreadable(format!("its part `{name}` cannot be unpacked: {e}")))?;
    if u64::try_from(out.len()).is_ok_and(|n| n <= limit_bytes) {
        Ok(Some(out))
    } else {
        Err(too_large())
    }
}

/// Parses a part's XML, of at most `nodes_limit` nodes. Elements nested
/// more than [`MAX_XML_DEPTH`] deep, an element of more than
/// [`MAX_ATTRIBUTES`] attributes and a document type declaration (2.3.2)
/// are refused, as a message for the caller to put its part's name to.
fn parse_xml(text: &str, nodes_limit: u32) -> Result<Document<'_>, XmlRefusal> {
    match over_limits(text, MAX_XML_DEPTH, MAX_ATTRIBUTES) {
        Some(Over::Depth) => {
            return Err(XmlRefusal::Unreadable(format!(
                "its XML is nested more than {MAX_XML_DEPTH} elements deep"
            )));
        }
        Some(Over::Attributes) => {
            return Err(XmlRefusal::Unreadable(format!(
                "an element of its XML has more than {MAX_ATTRIBUTES} attributes"
            )));
        }
        Some(Over::Declarations) => {
            return Err(XmlRefusal::Unreadable(
                "its XML has a document type declaration (2.3.2)".to_owned(),
            ));
        }
        Some(Over::Malformed { offset }) => {
            return Err(XmlRefusal::Unreadable(format!(
                "it is not XML that can be read: the markup at byte {offset} is not well-formed"
            )));
        }
        None => {}
    }
    let options = ParsingOptions {
        nodes_limit,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => XmlRefusal::TooManyNodes,
        e => XmlRefusal::Unreadable(format!("it is not XML that can be read: {e}")),
    })
}

/// Why [`parse_xml`] gave no document.
enum XmlRefusal {
    /// More nodes than the caller allows.
    TooManyNodes,
    /// Anything else, as a reason.
    Unreadable(String),
}

/// The name of the 3D model part: the target of the package's StartPart
/// relationship (2.1.1). The first, when a package has several payloads.
fn start_part(relationships: &[u8]) -> Result<String, ImportError> {
    let part = "relationships part `_rels/.rels`";
    let text = std::str::from_utf8(relationships)
        .map_err(|e| at(part, format!("it is not UTF-8: {e}")))?;
    let document = parse_xml(text, 100_000).map_err(|e| match e {
        XmlRefusal::TooManyNodes => at(part, "it has more than 100000 XML nodes"),
        XmlRefusal::Unreadable(reason) => at(part, reason),
    })?;
    document
        .root_element()
        .children()
        .filter(|n| n.is_element() && n.tag_name().name() == "Relationship")
        .filter(|n| n.attribute("Type") == Some(START_PART))
        .filter(|n| n.attribute("TargetMode") != Some("External"))
        .find_map(|n| n.attribute("Target"))
        .map(str::to_owned)
        .ok_or_else(|| {
            unreadable(
                "its relationships name no 3D model part, so it is not a 3MF package".to_owned(),
            )
        })
}

/// A transform as 3MF writes it: `[m00 m01 m02 m10 … m32]`, a point a
/// row on its left.
type Xf = [f64; 12];
const IDENTITY: Xf = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0];

/// The `transform` attribute: twelve finite numbers, or the identity
/// when there is none.
fn parse_xf(value: Option<&str>) -> Result<Xf, String> {
    let Some(value) = value else {
        return Ok(IDENTITY);
    };
    let numbers: Vec<f64> = value
        .split_whitespace()
        .map(|t| t.parse::<f64>().ok().filter(|v| v.is_finite()))
        .collect::<Option<_>>()
        .ok_or_else(|| {
            format!("its transform `{value}` has something that is not a finite number")
        })?;
    Xf::try_from(numbers.as_slice()).map_err(|_| {
        format!(
            "its transform has {} numbers, and a transform has 12",
            numbers.len()
        )
    })
}

/// `xf` with its move, given in the model's unit, in millimetres.
fn in_mm(mut xf: Xf, unit_mm: f64) -> Xf {
    for t in xf.iter_mut().skip(9) {
        *t *= unit_mm;
    }
    xf
}

fn apply(m: &Xf, [x, y, z]: [f64; 3]) -> [f64; 3] {
    let [m00, m01, m02, m10, m11, m12, m20, m21, m22, m30, m31, m32] = *m;
    [
        x * m00 + y * m10 + z * m20 + m30,
        x * m01 + y * m11 + z * m21 + m31,
        x * m02 + y * m12 + z * m22 + m32,
    ]
}

/// `a` then `b`.
fn compose(a: &Xf, b: &Xf) -> Xf {
    let [a00, a01, a02, a10, a11, a12, a20, a21, a22, a30, a31, a32] = *a;
    // The turn and scale of `b` alone, for `a`'s rows, which are
    // directions; `a`'s move is a point and takes `b`'s move too.
    let turn = |v: [f64; 3]| {
        let moved = apply(b, v);
        let origin = apply(b, [0.0; 3]);
        [
            moved[0] - origin[0],
            moved[1] - origin[1],
            moved[2] - origin[2],
        ]
    };
    let [x, y, z] = [
        turn([a00, a01, a02]),
        turn([a10, a11, a12]),
        turn([a20, a21, a22]),
    ];
    let t = apply(b, [a30, a31, a32]);
    [
        x[0], x[1], x[2], y[0], y[1], y[2], z[0], z[1], z[2], t[0], t[1], t[2],
    ]
}

fn determinant(m: &Xf) -> f64 {
    let [m00, m01, m02, m10, m11, m12, m20, m21, m22, ..] = *m;
    m00 * (m11 * m22 - m12 * m21) - m01 * (m10 * m22 - m12 * m20) + m02 * (m10 * m21 - m11 * m20)
}

/// The transform as the map DreamCarve places things by, whose rows give
/// each coordinate of the result.
fn affine(m: &Xf) -> Affine3 {
    let [m00, m01, m02, m10, m11, m12, m20, m21, m22, m30, m31, m32] = *m;
    Affine3::from_rows([
        [m00, m10, m20, m30],
        [m01, m11, m21, m31],
        [m02, m12, m22, m32],
    ])
}

/// How many millimetres a unit of the model is (3.4, `ST_Unit`).
fn unit_mm(unit: &str) -> Option<f64> {
    Some(match unit {
        "micron" => 0.001,
        "millimeter" => 1.0,
        "centimeter" => 10.0,
        "inch" => 25.4,
        "foot" => 304.8,
        "meter" => 1000.0,
        _ => return None,
    })
}

/// An object placed by a component or a build item.
struct Placed {
    object: u32,
    /// Its transform, the move in millimetres.
    xf: Xf,
}

/// An object resource.
#[derive(Default)]
struct Object {
    name: Option<String>,
    /// Whether its mesh is cut: type `model`. Supports and `other` are
    /// not.
    cut: bool,
    /// Vertices, in the model's unit.
    vertices: Vec<[f64; 3]>,
    triangles: Vec<[u32; 3]>,
    components: Vec<Placed>,
}

/// A model part as read.
struct Model {
    /// Millimetres a unit.
    unit_mm: f64,
    /// By id, so the walk does not depend on a hash's order.
    objects: BTreeMap<u32, Object>,
    build: Vec<Placed>,
    notes: Vec<ImportWarning>,
}

/// The child elements of `node` called `name` in the core namespace.
fn core_children<'a, 'input>(
    node: Node<'a, 'input>,
    name: &'static str,
) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(move |n| is_core(*n, name))
}

fn is_core(node: Node<'_, '_>, name: &str) -> bool {
    node.is_element()
        && node.tag_name().name() == name
        && node.tag_name().namespace() == Some(CORE_NS)
}

/// The attribute as a whole number that an id or an index can be.
fn whole(node: Node<'_, '_>, name: &str) -> Option<u32> {
    node.attribute(name)?.trim().parse().ok()
}

impl Model {
    fn parse(text: &str) -> Result<Self, ImportError> {
        let document = parse_xml(text, MAX_MODEL_NODES).map_err(|e| match e {
            XmlRefusal::TooManyNodes => too_large(),
            XmlRefusal::Unreadable(reason) => at("model part", reason),
        })?;
        let root = document.root_element();
        if !is_core(root, "model") {
            return Err(at(
                "model",
                format!(
                    "the model part's root is `{}` in the namespace `{}`, not a 3MF `model` in `{CORE_NS}`",
                    root.tag_name().name(),
                    root.tag_name().namespace().unwrap_or_default()
                ),
            ));
        }
        let unit = root.attribute("unit").unwrap_or("millimeter");
        let unit_mm = unit_mm(unit).ok_or_else(|| {
            at(
                "model",
                format!(
                    "its unit is `{unit}`, and a 3MF's is micron, millimeter, centimeter, inch, foot or meter"
                ),
            )
        })?;

        let mut model = Self {
            unit_mm,
            objects: BTreeMap::new(),
            build: Vec::new(),
            notes: extensions(root)?,
        };
        let resources = core_children(root, "resources")
            .next()
            .ok_or_else(|| at("model", "it has no `resources`"))?;
        if core_children(resources, "basematerials").next().is_some() {
            model.notes.push(ImportWarning::MeshMaterialsIgnored);
        }
        let mut triangles = 0usize;
        for (index, node) in core_children(resources, "object").enumerate() {
            let id = whole(node, "id").ok_or_else(|| {
                at(
                    format!("object {}", index + 1),
                    "it has no whole-number `id`",
                )
            })?;
            let object = model.object(node, id, &mut triangles)?;
            if model.objects.insert(id, object).is_some() {
                return Err(at(format!("object {id}"), "the file defines it twice"));
            }
        }
        let build = core_children(root, "build")
            .next()
            .ok_or_else(|| at("model", "it has no `build`"))?;
        for (index, node) in core_children(build, "item").enumerate() {
            let element = format!("build item {}", index + 1);
            let object = whole(node, "objectid")
                .ok_or_else(|| at(&element, "it has no whole-number `objectid`"))?;
            let xf = parse_xf(node.attribute("transform")).map_err(|e| at(&element, e))?;
            model.build.push(Placed {
                object,
                xf: in_mm(xf, unit_mm),
            });
        }
        if model.build.is_empty() {
            return Err(at("build", "it has no items, so the file places nothing"));
        }
        Ok(model)
    }

    /// One `<object>`: its mesh or its components. `triangles` counts
    /// the file's, and stops the reading at the limit.
    fn object(
        &self,
        node: Node<'_, '_>,
        id: u32,
        triangles: &mut usize,
    ) -> Result<Object, ImportError> {
        let mut object = Object {
            name: node
                .attribute("name")
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(str::to_owned),
            cut: node.attribute("type").is_none_or(|t| t == "model"),
            ..Object::default()
        };
        if let Some(mesh) = core_children(node, "mesh").next() {
            let vertices =
                core_children(mesh, "vertices").flat_map(|list| core_children(list, "vertex"));
            for (index, vertex) in vertices.enumerate() {
                let number = |name: &str| {
                    vertex
                        .attribute(name)
                        .and_then(|v| v.trim().parse::<f64>().ok())
                        .filter(|v| v.is_finite())
                };
                let (Some(x), Some(y), Some(z)) = (number("x"), number("y"), number("z")) else {
                    return Err(at(
                        format!("vertex {} of object {id}", index + 1),
                        "it needs `x`, `y` and `z`, each a finite number",
                    ));
                };
                object.vertices.push([x, y, z]);
            }
            let list =
                core_children(mesh, "triangles").flat_map(|list| core_children(list, "triangle"));
            for (index, triangle) in list.enumerate() {
                let corner = |name: &str| {
                    whole(triangle, name).filter(|v| (*v as usize) < object.vertices.len())
                };
                let (Some(a), Some(b), Some(c)) = (corner("v1"), corner("v2"), corner("v3")) else {
                    return Err(at(
                        format!("triangle {} of object {id}", index + 1),
                        format!(
                            "it needs `v1`, `v2` and `v3`, each one of the object's {} vertices, counted from 0",
                            object.vertices.len()
                        ),
                    ));
                };
                *triangles += 1;
                if *triangles > MAX_TRIANGLES {
                    return Err(too_large());
                }
                object.triangles.push([a, b, c]);
            }
        }
        let components =
            core_children(node, "components").flat_map(|list| core_children(list, "component"));
        for (index, component) in components.enumerate() {
            let element = format!("component {} of object {id}", index + 1);
            let target = whole(component, "objectid")
                .ok_or_else(|| at(&element, "it has no whole-number `objectid`"))?;
            let xf = parse_xf(component.attribute("transform")).map_err(|e| at(&element, e))?;
            object.components.push(Placed {
                object: target,
                xf: in_mm(xf, self.unit_mm),
            });
        }
        Ok(object)
    }

    /// The file's bodies: each build item's object, its components
    /// flattened, in millimetres where the item puts it.
    fn placed(self) -> Result<MeshFile, ImportError> {
        let mut bodies = Vec::with_capacity(self.build.len().min(1024));
        let mut notes = self.notes.clone();
        // The triangles placed so far, and one for each placement, so
        // objects that only place objects cannot fan out without end.
        let mut budget = 0usize;
        for (index, item) in self.build.iter().enumerate() {
            let element = format!("build item {}", index + 1);
            let mut body = Body::default();
            self.flatten(
                item,
                &item.xf,
                &element,
                &mut Vec::new(),
                &mut body,
                &mut budget,
            )?;
            if body.triangles.is_empty() {
                notes.push(ImportWarning::MeshBuildItemEmpty { item: index + 1 });
                continue;
            }
            if body
                .positions
                .iter()
                .flatten()
                .any(|v| f64::from(*v).abs() > MAX_COORDINATE_MM)
            {
                return Err(at(
                    element,
                    format!("it reaches beyond {MAX_COORDINATE_MM} mm from the origin"),
                ));
            }
            bodies.push(MeshBody {
                name: self.objects.get(&item.object).and_then(|o| o.name.clone()),
                mesh_f32: RawMesh::new(body.positions, body.triangles)?,
                placement: Some(affine(&item.xf)),
            });
        }
        if bodies.is_empty() {
            return Err(at(
                "build",
                "none of its items has a mesh to cut: each is empty, or supports alone",
            ));
        }
        Ok(MeshFile {
            bodies,
            units: Some(MeshUnits::Mm),
            notes,
        })
    }

    /// Adds the object `placed` names, moved by `xf` (which already
    /// holds `placed`'s own transform), and then its components, to
    /// `body`. `from` is the element that names the object and `stack`
    /// the objects being placed above this one.
    ///
    /// The recursion is as deep as components nest, which
    /// [`MAX_COMPONENT_DEPTH`] bounds.
    fn flatten(
        &self,
        placed: &Placed,
        xf: &Xf,
        from: &str,
        stack: &mut Vec<u32>,
        body: &mut Body,
        budget: &mut usize,
    ) -> Result<(), ImportError> {
        let id = placed.object;
        if stack.contains(&id) {
            return Err(at(from, format!("it places object {id} inside itself")));
        }
        if stack.len() >= MAX_COMPONENT_DEPTH {
            return Err(at(
                from,
                format!("components are nested more than {MAX_COMPONENT_DEPTH} deep"),
            ));
        }
        let object = self.objects.get(&id).ok_or_else(|| {
            at(
                from,
                format!("it names object {id}, which the file does not define"),
            )
        })?;
        let cut = if object.cut {
            object.triangles.as_slice()
        } else {
            &[]
        };
        *budget = budget.saturating_add(cut.len().max(1));
        if *budget > MAX_TRIANGLES {
            return Err(too_large());
        }
        body.add(cut, &object.vertices, xf, self.unit_mm)
            .ok_or_else(|| {
                at(
                    from,
                    format!("object {id} does not fit in single precision"),
                )
            })?;
        stack.push(id);
        for (index, component) in object.components.iter().enumerate() {
            // A component is placed in its object, and then as the
            // object is.
            self.flatten(
                component,
                &compose(&component.xf, xf),
                &format!("component {} of object {id}", index + 1),
                stack,
                body,
                budget,
            )?;
        }
        stack.pop();
        Ok(())
    }
}

/// A build item's mesh as it is gathered.
#[derive(Default)]
struct Body {
    positions: Vec<[f32; 3]>,
    triangles: Vec<[u32; 3]>,
}

impl Body {
    /// Adds `triangles` of `vertices` (the model's unit), moved by `xf`.
    /// Only the vertices the triangles name are copied, so an object of
    /// many vertices and few triangles, placed many times, costs what
    /// its triangles do, and the triangle budget bounds the whole.
    /// `None` when a position is too large for an `f32` or there are
    /// more positions than an index can name.
    fn add(
        &mut self,
        triangles: &[[u32; 3]],
        vertices: &[[f64; 3]],
        xf: &Xf,
        unit_mm: f64,
    ) -> Option<()> {
        let mut used: Vec<u32> = triangles.iter().flatten().copied().collect();
        used.sort_unstable();
        used.dedup();
        let base = u32::try_from(self.positions.len()).ok()?;
        u32::try_from(self.positions.len() + used.len()).ok()?;
        for v in &used {
            let [x, y, z] = *vertices.get(*v as usize)?;
            let moved = apply(xf, [x * unit_mm, y * unit_mm, z * unit_mm]).map(narrow);
            if moved.iter().any(|c| !c.is_finite()) {
                return None;
            }
            self.positions.push(moved);
        }
        // Vertices keep their order, so an object whose triangles name
        // all of them is numbered as it is in the file.
        let moved_to = |v: u32| {
            let place = used.binary_search(&v).ok()?;
            base.checked_add(u32::try_from(place).ok()?)
        };
        // A transform that mirrors turns every face inside out; turning
        // each back keeps the volume's sign (3.3).
        let mirrors = determinant(xf) < 0.0;
        for &[a, b, c] in triangles {
            let (a, b, c) = (moved_to(a)?, moved_to(b)?, moved_to(c)?);
            self.triangles
                .push(if mirrors { [a, c, b] } else { [a, b, c] });
        }
        Some(())
    }
}

/// The extensions of the `<model>` element (3.4). A prefix that
/// `requiredextensions` lists and the model does not declare makes the
/// file invalid, and is refused; a listed prefix of any namespace but the
/// core's is an extension the reader does not support, and the file is
/// refused naming each (the specification: a consumer must not process
/// it; the maintainer's decision of 2026-12-02). Otherwise a note for
/// each namespace declared beyond the core's, once however many prefixes
/// name it. More than [`MAX_EXTENSIONS`] declared namespaces or listed
/// prefixes refuses the file. Membership is by ordered sets, so a long
/// list costs no more than its length.
fn extensions(root: Node<'_, '_>) -> Result<Vec<ImportWarning>, ImportError> {
    const TOO_MANY: ImportError = ImportError::MeshTooManyExtensions {
        limit: MAX_EXTENSIONS,
    };
    let mut required = BTreeSet::new();
    for prefix in root
        .attribute("requiredextensions")
        .unwrap_or_default()
        .split_ascii_whitespace()
    {
        required.insert(prefix);
        if required.len() > MAX_EXTENSIONS {
            return Err(TOO_MANY);
        }
    }
    let mut notes = Vec::new();
    // Each declared prefix's namespace.
    let mut declared: BTreeMap<&str, &str> = BTreeMap::new();
    let mut noted = BTreeSet::new();
    for namespace in root.namespaces() {
        let uri = namespace.uri();
        if let Some(prefix) = namespace.name() {
            declared.insert(prefix, uri);
        }
        if uri == CORE_NS || uri == XML_NS || noted.contains(uri) {
            continue;
        }
        if noted.len() >= MAX_EXTENSIONS {
            return Err(TOO_MANY);
        }
        noted.insert(uri);
        notes.push(ImportWarning::MeshExtensionIgnored {
            namespace: uri.to_owned(),
        });
    }
    if let Some(prefix) = required.iter().find(|p| !declared.contains_key(*p)) {
        return Err(ImportError::MeshRequiredPrefixUndeclared {
            prefix: (*prefix).to_owned(),
        });
    }
    let mut unsupported = Vec::new();
    let mut named = BTreeSet::new();
    for prefix in &required {
        let Some(uri) = declared.get(prefix) else {
            continue;
        };
        if *uri != CORE_NS && named.insert(*uri) {
            unsupported.push(super::RequiredExtension {
                prefix: (*prefix).to_owned(),
                namespace: (*uri).to_owned(),
            });
        }
    }
    if unsupported.is_empty() {
        Ok(notes)
    } else {
        Err(ImportError::MeshExtensionRequired {
            extensions: unsupported,
        })
    }
}

#[cfg(test)]
#[allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::float_cmp,
    reason = "tests fail by panicking, and compare numbers a file gives exactly"
)]
mod tests {
    use super::super::read_mesh;
    use super::super::test_support::{assert_fixture_reads_alike, bounds};
    use super::*;
    use dc_geometry::assert_approx_eq;
    use std::io::Write as _;

    const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
 <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
 <Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/>
</Types>
"#;

    const RELATIONSHIPS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
 <Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/>
</Relationships>
"#;

    /// A zip of `parts`, deflated as a 3MF is.
    fn zip_of(parts: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        let mut writer = zip::ZipWriter::new(&mut bytes);
        for (name, data) in parts {
            writer
                .start_file(
                    *name,
                    zip::write::SimpleFileOptions::default()
                        .compression_method(zip::CompressionMethod::Deflated),
                )
                .expect("the entry starts");
            writer.write_all(data).expect("the entry is written");
        }
        writer.finish().expect("the zip is finished");
        bytes.into_inner()
    }

    /// A 3MF package whose model part is `model`.
    fn package(model: &str) -> Vec<u8> {
        zip_of(&[
            ("[Content_Types].xml", CONTENT_TYPES.as_bytes()),
            ("_rels/.rels", RELATIONSHIPS.as_bytes()),
            ("3D/3dmodel.model", model.as_bytes()),
        ])
    }

    /// The `<mesh>` of a box from the origin to (`x`, `y`, `z`): eight
    /// vertices and twelve triangles, wound counter-clockwise from
    /// outside, as `tests/fixtures/models/quads.obj` winds its faces.
    fn box_mesh(x: f64, y: f64, z: f64) -> String {
        let mut out = String::from("<mesh><vertices>");
        for [a, b, c] in [
            [0.0, 0.0, 0.0],
            [x, 0.0, 0.0],
            [x, y, 0.0],
            [0.0, y, 0.0],
            [0.0, 0.0, z],
            [x, 0.0, z],
            [x, y, z],
            [0.0, y, z],
        ] {
            out.push_str(&format!(r#"<vertex x="{a}" y="{b}" z="{c}"/>"#));
        }
        out.push_str("</vertices><triangles>");
        for [a, b, c, d] in [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [1, 2, 6, 5],
            [2, 3, 7, 6],
            [3, 0, 4, 7],
        ] {
            out.push_str(&format!(
                r#"<triangle v1="{a}" v2="{b}" v3="{c}"/><triangle v1="{a}" v2="{c}" v3="{d}"/>"#
            ));
        }
        out.push_str("</triangles></mesh>");
        out
    }

    /// A model part: `attributes` on `<model>`, then its resources and
    /// build.
    fn model(attributes: &str, resources: &str, build: &str) -> String {
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<model xmlns="{CORE_NS}" xml:lang="en-US" {attributes}>
 <resources>{resources}</resources>
 <build>{build}</build>
</model>
"#
        )
    }

    fn read_model(text: &str) -> Result<MeshFile, ImportError> {
        read_mesh(&package(text), ModelFormat::ThreeMf)
    }

    /// The volume a body encloses, mm³: positive when its faces look out.
    fn volume(mesh: &RawMesh) -> f64 {
        mesh.tri_mesh()
            .unwrap()
            .corners()
            .map(|[a, b, c]| {
                a.x * (b.y * c.z - b.z * c.y) - a.y * (b.x * c.z - b.z * c.x)
                    + a.z * (b.x * c.y - b.y * c.x)
            })
            .sum::<f64>()
            / 6.0
    }

    fn assert_bounds(mesh: &RawMesh, low: [f64; 3], high: [f64; 3]) {
        let (found_low, found_high) = bounds(mesh);
        for axis in 0..3 {
            assert_approx_eq!(f64::from(found_low[axis]), low[axis], 1e-4);
            assert_approx_eq!(f64::from(found_high[axis]), high[axis], 1e-4);
        }
    }

    /// `tests/fixtures/models/two-items-inch.3mf`: a 1 × 2 × 3 inch block
    /// placed twice, as it is and turned a quarter turn about Z and moved
    /// 5 inches along X.
    fn two_items_inch() -> String {
        model(
            r#"unit="inch""#,
            &format!(
                r#"<object id="1" type="model" name="block">{}</object>"#,
                box_mesh(1.0, 2.0, 3.0)
            ),
            r#"<item objectid="1"/><item objectid="1" transform="0 1 0 -1 0 0 0 0 1 5 0 0"/>"#,
        )
    }

    /// Acceptance 161: a file in inches with two build items, one
    /// rotated, is two bodies at the file's placements, 25.4 times its
    /// numbers.
    ///
    /// The second item's transform takes (x, y, z) to (5 − y, x, z)
    /// (3.3: a point is a row on the left, so x′ = x·m00 + y·m10 + m30 =
    /// 5 − y and y′ = x·m01 = x): a quarter turn counter-clockwise about
    /// Z, then 5 inches along X. The block from the origin to (1, 2, 3)
    /// lands from (3, 0, 0) to (5, 1, 3) inches. Were the twelve numbers
    /// read column by column the turn would be the other way, and the
    /// block would land at negative Y.
    #[test]
    fn units_and_build_items_place_two_bodies() {
        let bytes = package(&two_items_inch());
        assert_fixture_reads_alike("two-items-inch.3mf", &bytes, ModelFormat::ThreeMf);
        let file = read_mesh(&bytes, ModelFormat::ThreeMf).unwrap();
        assert_eq!(file.units, Some(MeshUnits::Mm));
        assert!(file.notes.is_empty(), "{:?}", file.notes);
        let [first, second] = file.bodies.as_slice() else {
            panic!("two build items are two bodies: {}", file.bodies.len());
        };
        for body in [first, second] {
            assert_eq!(body.name.as_deref(), Some("block"));
            assert_eq!(body.mesh_f32.triangles().len(), 12);
            assert_eq!(body.mesh_f32.positions().len(), 8);
            // 6 cubic inches, and the faces still look out.
            assert_approx_eq!(volume(&body.mesh_f32), 6.0 * 25.4 * 25.4 * 25.4, 0.05);
        }
        assert_bounds(&first.mesh_f32, [0.0; 3], [25.4, 50.8, 76.2]);
        assert_eq!(first.placement, Some(Affine3::IDENTITY));
        assert_bounds(&second.mesh_f32, [76.2, 0.0, 0.0], [127.0, 25.4, 76.2]);
        // The block's far corner (1, 2, 3) goes to (3, 1, 3) inches: a
        // turn, not a mirror image.
        let corner = second.mesh_f32.positions()[6].map(f64::from);
        assert_approx_eq!(corner[0], 76.2, 1e-4);
        assert_approx_eq!(corner[1], 25.4, 1e-4);
        assert_approx_eq!(corner[2], 76.2, 1e-4);
        assert_eq!(
            second.placement,
            Some(Affine3::from_rows([
                [0.0, -1.0, 0.0, 127.0],
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
            ]))
        );
        // The record is the map that was applied: it takes the object's
        // corner, in millimetres, to where the body has it.
        let placed = second
            .placement
            .unwrap()
            .apply(dc_geometry::Point3::new(25.4, 50.8, 76.2));
        assert_approx_eq!(placed.x, corner[0], 1e-4);
        assert_approx_eq!(placed.y, corner[1], 1e-4);
    }

    /// Every unit of 3.4 scales to millimetres, and no unit is
    /// millimetres.
    #[test]
    fn every_unit_is_read_to_millimetres() {
        let cases = [
            (r#"unit="micron""#, 0.001),
            (r#"unit="millimeter""#, 1.0),
            ("", 1.0),
            (r#"unit="centimeter""#, 10.0),
            (r#"unit="inch""#, 25.4),
            (r#"unit="foot""#, 304.8),
            (r#"unit="meter""#, 1000.0),
        ];
        for (unit, scale) in cases {
            let text = model(
                unit,
                &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 2.0, 3.0)),
                r#"<item objectid="1" transform="1 0 0 0 1 0 0 0 1 1 1 1"/>"#,
            );
            let file = read_model(&text).unwrap();
            assert_bounds(
                &file.bodies[0].mesh_f32,
                [scale; 3],
                [2.0 * scale, 3.0 * scale, 4.0 * scale],
            );
            assert_eq!(file.bodies[0].name, None);
        }
        let err = read_model(&model(r#"unit="furlong""#, "", "")).expect_err("no such unit");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "model"),
            "{err}"
        );
        assert!(err.to_string().contains("furlong"), "{err}");
    }

    /// Components are flattened into their build item's body, each
    /// placed in its object and then as the object is (4.2.1).
    ///
    /// Object 2 holds object 1 (a unit cube) twice: moved 10 along X,
    /// and mirrored in X. Object 3 holds object 2 moved 100 along Y. The
    /// item doubles everything and moves it 1 along X, so a point p of
    /// the first cube lands at 2·(p + (10, 100, 0)) + (1, 0, 0): X from
    /// 21 to 23. Were the item's transform applied first, it would be 11
    /// to 13. The mirrored cube lands at X from −1 to 1, with its faces
    /// turned back to look out, so the volume is two cubes of side 2.
    #[test]
    fn components_are_flattened() {
        let text = model(
            "",
            &format!(
                r#"<object id="1" name="cube">{}</object>
<object id="2"><components>
 <component objectid="1" transform="1 0 0 0 1 0 0 0 1 10 0 0"/>
 <component objectid="1" transform="-1 0 0 0 1 0 0 0 1 0 0 0"/>
</components></object>
<object id="3" name="pair"><components>
 <component objectid="2" transform="1 0 0 0 1 0 0 0 1 0 100 0"/>
</components></object>"#,
                box_mesh(1.0, 1.0, 1.0)
            ),
            r#"<item objectid="3" transform="2 0 0 0 2 0 0 0 2 1 0 0"/>"#,
        );
        let file = read_model(&text).unwrap();
        let [body] = file.bodies.as_slice() else {
            panic!("one build item is one body: {}", file.bodies.len());
        };
        assert_eq!(body.name.as_deref(), Some("pair"));
        assert_eq!(body.mesh_f32.triangles().len(), 24);
        assert_eq!(body.mesh_f32.positions().len(), 16);
        assert_bounds(&body.mesh_f32, [-1.0, 200.0, 0.0], [23.0, 202.0, 2.0]);
        let first: Vec<f32> = body.mesh_f32.positions()[..8]
            .iter()
            .map(|p| p[0])
            .collect();
        assert!(first.iter().all(|x| (21.0..=23.0).contains(x)), "{first:?}");
        assert_approx_eq!(volume(&body.mesh_f32), 16.0, 1e-3);
    }

    #[test]
    fn components_that_cannot_be_placed_refuse_the_file() {
        let cube = box_mesh(1.0, 1.0, 1.0);
        // A loop: 2 places 3 and 3 places 2.
        let looped = model(
            "",
            &format!(
                r#"<object id="1">{cube}</object>
<object id="2"><components><component objectid="3"/></components></object>
<object id="3"><components><component objectid="1"/><component objectid="2"/></components></object>"#
            ),
            r#"<item objectid="2"/>"#,
        );
        let err = read_model(&looped).expect_err("a loop");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "component 2 of object 3"),
            "{err}"
        );

        // Nested past the depth bound: object k places object k − 1.
        let mut chain = format!(r#"<object id="1">{cube}</object>"#);
        for id in 2..=18 {
            chain.push_str(&format!(
                r#"<object id="{id}"><components><component objectid="{}"/></components></object>"#,
                id - 1
            ));
        }
        let deep = read_model(&model("", &chain, r#"<item objectid="18"/>"#)).expect_err("deep");
        assert!(deep.to_string().contains("more than 16 deep"), "{deep}");
        assert!(read_model(&model("", &chain, r#"<item objectid="16"/>"#)).is_ok());

        // An object that is not there, from a build item and a component.
        let missing = read_model(&model(
            "",
            &format!(r#"<object id="1">{cube}</object>"#),
            r#"<item objectid="1"/><item objectid="7"/>"#,
        ))
        .expect_err("no object 7");
        assert!(
            matches!(&missing, ImportError::MeshElement { element, .. } if element == "build item 2"),
            "{missing}"
        );
        assert!(missing.to_string().contains("object 7"), "{missing}");

        // Many placements of a small object are over the triangle limit
        // together, and are refused without being copied out.
        let mut many = format!(r#"<object id="1">{cube}</object><object id="2"><components>"#);
        for _ in 0..500 {
            many.push_str(r#"<component objectid="1"/>"#);
        }
        many.push_str("</components></object><object id=\"3\"><components>");
        for _ in 0..500 {
            many.push_str(r#"<component objectid="2"/>"#);
        }
        many.push_str("</components></object>");
        let err = read_model(&model("", &many, r#"<item objectid="3"/>"#)).expect_err("3M");
        assert!(matches!(err, ImportError::MeshTooLarge { .. }), "{err}");
    }

    /// `tests/fixtures/models/extension.3mf`: a cube in a file that
    /// requires the production extension, uses the materials extension
    /// and a vendor's own, and has base materials.
    fn with_extensions() -> String {
        format!(
            r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xml:lang="en-US" requiredextensions="p"
 xmlns="{CORE_NS}"
 xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06"
 xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02"
 xmlns:v="https://dreamcarve.example/3mf/test-extension">
 <metadata name="Application">DreamCarve test fixture</metadata>
 <resources>
  <basematerials id="5"><base name="Oak" displaycolor="#B08050"/></basematerials>
  <m:colorgroup id="6"><m:color color="#FF0000"/></m:colorgroup>
  <object id="1" type="model" name="cube" pid="5" pindex="0" p:UUID="b0b0c0de-0000-4000-8000-000000000001">
   {}
  </object>
  <v:object id="2"><v:vertex x="nonsense"/></v:object>
 </resources>
 <build p:UUID="b0b0c0de-0000-4000-8000-000000000002">
  <item objectid="1" p:UUID="b0b0c0de-0000-4000-8000-000000000003"/>
  <v:item objectid="99"/>
 </build>
</model>
"##,
            box_mesh(10.0, 10.0, 10.0)
                .replace("<vertices>", r#"<vertices><v:vertex x="1" y="2" z="3"/>"#)
                .replace(
                    "<triangles>",
                    r#"<triangles><v:triangle v1="9" v2="9" v3="9"/>"#
                )
        )
    }

    /// `with_extensions` with nothing required: the same extensions
    /// declared and used, none listed in `requiredextensions`.
    /// `tests/fixtures/models/extensions-declared.3mf`.
    fn with_extensions_declared() -> String {
        with_extensions().replace(r#" requiredextensions="p""#, "")
    }

    /// Acceptance 161: a file that declares and uses extensions
    /// DreamCarve does not read, and requires none, imports, with a note
    /// naming each (functional 128). Elements of other namespaces are
    /// passed over even where they have a core element's name (2.3.3.1).
    #[test]
    fn a_declared_extension_is_noted_and_the_mesh_read() {
        let bytes = package(&with_extensions_declared());
        assert_fixture_reads_alike("extensions-declared.3mf", &bytes, ModelFormat::ThreeMf);
        let file = read_mesh(&bytes, ModelFormat::ThreeMf).unwrap();
        let [body] = file.bodies.as_slice() else {
            panic!("one body: {}", file.bodies.len());
        };
        assert_eq!(body.mesh_f32.triangles().len(), 12);
        assert_eq!(body.mesh_f32.positions().len(), 8);
        assert_bounds(&body.mesh_f32, [0.0; 3], [10.0; 3]);
        let extension = |namespace: &str| ImportWarning::MeshExtensionIgnored {
            namespace: namespace.to_owned(),
        };
        assert_eq!(
            file.notes,
            [
                extension("http://schemas.microsoft.com/3dmanufacturing/production/2015/06"),
                extension("http://schemas.microsoft.com/3dmanufacturing/material/2015/02"),
                extension("https://dreamcarve.example/3mf/test-extension"),
                ImportWarning::MeshMaterialsIgnored,
            ]
        );
        let messages: Vec<String> = file.notes.iter().map(ToString::to_string).collect();
        assert!(
            messages[0].contains("uses the production extension"),
            "{messages:?}"
        );
        assert!(
            messages[1].contains("uses the materials and properties extension"),
            "{messages:?}"
        );
        assert!(
            messages[2].contains("https://dreamcarve.example/3mf/test-extension"),
            "{messages:?}"
        );
        let codes: Vec<&str> = file.notes.iter().map(ImportWarning::code).collect();
        assert_eq!(
            codes,
            [
                "mesh_extension_ignored",
                "mesh_extension_ignored",
                "mesh_extension_ignored",
                "mesh_materials_ignored"
            ]
        );
    }

    /// The maintainer's decision of 2026-12-02, following the core
    /// specification (3.4): a consumer must not process a file that
    /// requires an extension it does not support. The committed
    /// `extension.3mf` requires the production extension under the
    /// prefix `p`: it is refused, naming the extension, its namespace and
    /// the prefix, and nothing is read.
    #[test]
    fn a_required_extension_is_refused_naming_it() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/models/extension.3mf");
        let committed = std::fs::read(path).expect("the fixture");
        let production = "http://schemas.microsoft.com/3dmanufacturing/production/2015/06";
        for bytes in [committed, package(&with_extensions())] {
            let err = read_mesh(&bytes, ModelFormat::ThreeMf).expect_err("refused");
            assert!(
                matches!(&err, ImportError::MeshExtensionRequired { extensions } if *extensions == vec![super::super::RequiredExtension {
                    prefix: "p".to_owned(),
                    namespace: production.to_owned(),
                }]),
                "{err:?}"
            );
            let message = err.to_string();
            for part in ["requires the production extension", production, "`p`"] {
                assert!(message.contains(part), "{part}: {message}");
            }
        }
    }

    /// A prefix in `requiredextensions` that the model never declares
    /// makes the file invalid (3.4: each is a declared namespace's
    /// prefix), so it is refused, naming the prefix.
    #[test]
    fn a_required_prefix_never_declared_is_refused() {
        let err = read_model(&model(
            r#"requiredextensions="s""#,
            &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0)),
            r#"<item objectid="1"/>"#,
        ))
        .expect_err("refused");
        assert!(
            matches!(&err, ImportError::MeshRequiredPrefixUndeclared { prefix } if prefix == "s"),
            "{err:?}"
        );
        assert!(err.to_string().contains("`s`"), "{err}");
    }

    /// The core is the one namespace the reader supports: a file that
    /// lists a prefix of the core namespace as required reads, with no
    /// note.
    #[test]
    fn a_required_core_namespace_is_read() {
        let file = read_model(&model(
            &format!(r#"requiredextensions="c" xmlns:c="{CORE_NS}""#),
            &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0)),
            r#"<item objectid="1"/>"#,
        ))
        .expect("reads");
        assert_eq!(file.bodies.len(), 1);
        assert!(file.notes.is_empty(), "{:?}", file.notes);
    }

    /// Supports and objects of type `other` are not cut (chapter 4), and
    /// an item that places nothing else makes no body, with a note.
    #[test]
    fn supports_are_left_out() {
        let cube = box_mesh(1.0, 1.0, 1.0);
        let resources = format!(
            r#"<object id="1">{cube}</object>
<object id="2" type="support">{cube}</object>
<object id="3" type="other">{cube}</object>
<object id="4"><components><component objectid="1"/><component objectid="2"/></components></object>
<object id="5"/>"#
        );
        let file = read_model(&model(
            "",
            &resources,
            r#"<item objectid="2"/><item objectid="4"/><item objectid="5"/>"#,
        ))
        .unwrap();
        assert_eq!(file.bodies.len(), 1);
        assert_eq!(file.bodies[0].mesh_f32.triangles().len(), 12);
        assert_eq!(
            file.notes,
            [
                ImportWarning::MeshBuildItemEmpty { item: 1 },
                ImportWarning::MeshBuildItemEmpty { item: 3 }
            ]
        );
        assert_eq!(file.notes[0].code(), "mesh_build_item_empty");
        assert!(file.notes[0].to_string().contains("build item 1"));

        let none = read_model(&model("", &resources, r#"<item objectid="3"/>"#))
            .expect_err("nothing to cut");
        assert!(
            matches!(&none, ImportError::MeshElement { element, .. } if element == "build"),
            "{none}"
        );
    }

    /// Acceptance 161: a file that is not a 3MF package is refused, and
    /// says what it lacks.
    #[test]
    fn a_zip_that_is_no_package_is_refused() {
        let good = two_items_inch();
        let cases: [(&str, Vec<u8>, &str); 8] = [
            (
                "no zip",
                b"solid cube\nendsolid cube\n".to_vec(),
                "not a zip package",
            ),
            (
                "a cut zip",
                package(&good)[..200].to_vec(),
                "not a zip package",
            ),
            (
                "another zip",
                zip_of(&[("tools.json", b"{}")]),
                "no `_rels/.rels`",
            ),
            (
                "no start part",
                zip_of(&[
                    (
                        "_rels/.rels",
                        RELATIONSHIPS
                            .replace("2013/01/3dmodel", "2013/01/other")
                            .as_bytes(),
                    ),
                    ("3D/3dmodel.model", good.as_bytes()),
                ]),
                "name no 3D model part",
            ),
            (
                "an external start part",
                zip_of(&[
                    (
                        "_rels/.rels",
                        RELATIONSHIPS
                            .replace("Id=\"rel0\"", "Id=\"rel0\" TargetMode=\"External\"")
                            .as_bytes(),
                    ),
                    ("3D/3dmodel.model", good.as_bytes()),
                ]),
                "name no 3D model part",
            ),
            (
                "a start part that is not there",
                zip_of(&[("_rels/.rels", RELATIONSHIPS.as_bytes())]),
                "`/3D/3dmodel.model`, which is not in the package",
            ),
            (
                "relationships that are not XML",
                zip_of(&[
                    ("_rels/.rels", b"<Relationships"),
                    ("3D/3dmodel.model", b""),
                ]),
                "relationships part",
            ),
            (
                "a model part that is not a model",
                package(r#"<svg xmlns="http://www.w3.org/2000/svg"/>"#),
                "root is `svg`",
            ),
        ];
        for (what, bytes, reason) in cases {
            let err = read_mesh(&bytes, ModelFormat::ThreeMf).expect_err(what);
            assert!(
                matches!(
                    err,
                    ImportError::MeshUnreadable {
                        format: ModelFormat::ThreeMf,
                        ..
                    } | ImportError::MeshElement { .. }
                ),
                "{what}: {err:?}"
            );
            let message = err.to_string();
            assert!(
                message.contains("3MF") && message.contains(reason),
                "{what}: {message}"
            );
        }
    }

    /// A part is found whatever the case of its name, with or without
    /// the leading `/`, and with `%XX` escapes (SolidCraft's `part_key`).
    #[test]
    fn a_part_is_found_by_its_name_without_regard_to_case() {
        let bytes = zip_of(&[
            (
                "_rels/.rels",
                RELATIONSHIPS
                    .replace("/3D/3dmodel.model", "3d/My%20Part.MODEL")
                    .as_bytes(),
            ),
            ("3D/my part.model", two_items_inch().as_bytes()),
        ]);
        assert_eq!(
            read_mesh(&bytes, ModelFormat::ThreeMf)
                .unwrap()
                .bodies
                .len(),
            2
        );
        assert_eq!(part_key("/3D/A%2fb\\C.model"), "3d/a/b/c.model");
        assert_eq!(part_key("100%"), "100%");
    }

    /// A package's parts may unpack to 512 MB and no more. The size an
    /// entry states is checked before anything is inflated, and the
    /// inflating stops at the allowance whatever the entry states.
    #[test]
    fn a_zip_bomb_is_refused() {
        assert_eq!(MAX_UNPACKED_BYTES, 512 * 1024 * 1024);
        const ALLOWANCE: u64 = 1024 * 1024;
        // 3,000,017 bytes of space after a real model: about 3 kB as a
        // zip entry.
        let padded = format!("{}{}", two_items_inch(), " ".repeat(3_000_017));
        let bomb = package(&padded);
        assert!(bomb.len() < 20_000, "{} bytes", bomb.len());
        assert!(read_within(&bomb, 8 * ALLOWANCE).is_ok());
        let err = read_within(&bomb, ALLOWANCE).expect_err("over the allowance");
        assert!(
            matches!(&err, ImportError::MeshPackageTooLarge { part, .. } if part == "/3D/3dmodel.model"),
            "{err}"
        );

        // The same entry stating a size of 1000 bytes, in its own header
        // and in the directory. The stated size passes the first check;
        // `zip` then stops when more than was stated comes out, and the
        // reader's own cap on what it takes stands behind that. Either
        // way no more than the allowance is ever held.
        let stated = u32::try_from(padded.len()).unwrap().to_le_bytes();
        let mut lying = bomb.clone();
        let mut patched = 0;
        for at in 0..lying.len() - 4 {
            if lying[at..at + 4] == stated {
                lying[at..at + 4].copy_from_slice(&1000u32.to_le_bytes());
                patched += 1;
            }
        }
        assert_eq!(patched, 2, "the local header and the directory");
        let err = read_within(&lying, ALLOWANCE).expect_err("a stated size that lies");
        assert!(
            matches!(
                err,
                ImportError::MeshPackageTooLarge { .. } | ImportError::MeshUnreadable { .. }
            ),
            "{err}"
        );
        assert!(err.to_string().contains("/3D/3dmodel.model"), "{err}");

        // The relationships part has an allowance of its own.
        let relationships = format!("{RELATIONSHIPS}{}", " ".repeat(2 * 1024 * 1024));
        let err = read_mesh(
            &zip_of(&[("_rels/.rels", relationships.as_bytes())]),
            ModelFormat::ThreeMf,
        )
        .expect_err("relationships too large");
        assert!(
            matches!(&err, ImportError::MeshPackageTooLarge { part, .. } if part == "_rels/.rels"),
            "{err}"
        );

        // And a package has only so many entries.
        let names: Vec<String> = (0..=MAX_ENTRIES).map(|k| format!("e{k}")).collect();
        let parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        let err = read_mesh(&zip_of(&parts), ModelFormat::ThreeMf).expect_err("too many entries");
        assert!(err.to_string().contains("10001 entries"), "{err}");
    }

    /// A refusal names the element at fault (functional 128).
    #[test]
    fn a_refusal_names_the_element() {
        let good = model(
            "",
            &format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 2.0, 3.0)),
            r#"<item objectid="1" transform="1 0 0 0 1 0 0 0 1 0 0 0"/>"#,
        );
        assert!(read_model(&good).is_ok());
        let cases = [
            (
                r#"<vertex x="1" y="2" z="0"/>"#,
                r#"<vertex x="1" y="2"/>"#,
                "vertex 3 of object 1",
                "`x`, `y` and `z`",
            ),
            (
                r#"<vertex x="1" y="2" z="0"/>"#,
                r#"<vertex x="1" y="NaN" z="0"/>"#,
                "vertex 3 of object 1",
                "finite",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="2" v3="8"/>"#,
                "triangle 2 of object 1",
                "8 vertices",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="2"/>"#,
                "triangle 2 of object 1",
                "`v1`, `v2` and `v3`",
            ),
            (
                r#"<triangle v1="0" v2="2" v3="1"/>"#,
                r#"<triangle v1="0" v2="-2" v3="1"/>"#,
                "triangle 2 of object 1",
                "counted from 0",
            ),
            (r#"<object id="1">"#, r#"<object>"#, "object 1", "`id`"),
            (
                r#"<item objectid="1" "#,
                r#"<item "#,
                "build item 1",
                "`objectid`",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0",
                "build item 1",
                "11 numbers",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0 inf",
                "build item 1",
                "not a finite number",
            ),
            (
                "1 0 0 0 1 0 0 0 1 0 0 0",
                "1 0 0 0 1 0 0 0 1 0 0 5998",
                "build item 1",
                "beyond 6000 mm",
            ),
            (r#"<build>"#, r#"<build><!--"#, "model part", "XML"),
            (r#"<resources>"#, r#"<resource>"#, "model part", "XML"),
            (
                r#"<?xml version="1.0" encoding="UTF-8"?>"#,
                r#"<!DOCTYPE model [<!ENTITY a "aaaa">]>"#,
                "model part",
                "XML",
            ),
        ];
        for (from, to, element, reason) in cases {
            assert!(good.contains(from), "`{from}` is in the model");
            let err = read_model(&good.replacen(from, to, 1)).expect_err(to);
            let ImportError::MeshElement {
                element: found,
                reason: said,
            } = &err
            else {
                panic!("`{to}`: {err:?}");
            };
            assert_eq!(found, element, "`{to}`: {err}");
            assert!(said.contains(reason), "`{to}`: {err}");
        }
        let twice = read_model(&model(
            "",
            r#"<object id="4"/><object id="4"/>"#,
            r#"<item objectid="4"/>"#,
        ))
        .expect_err("defined twice");
        assert!(
            twice
                .to_string()
                .contains("object 4: the file defines it twice"),
            "{twice}"
        );
        for (resources, build, reason) in [
            ("", "", "no items"),
            (r#"<object id="1"/>"#, "", "no items"),
        ] {
            let err = read_model(&model("", resources, build)).expect_err(reason);
            assert!(err.to_string().contains(reason), "{err}");
        }
        let bare = read_model(&format!(r#"<model xmlns="{CORE_NS}"/>"#)).expect_err("empty");
        assert!(bare.to_string().contains("no `resources`"), "{bare}");
        let not_utf8 = read_mesh(
            &zip_of(&[
                ("_rels/.rels", RELATIONSHIPS.as_bytes()),
                ("3D/3dmodel.model", b"<model>\xff</model>"),
            ]),
            ModelFormat::ThreeMf,
        )
        .expect_err("not UTF-8");
        assert!(not_utf8.to_string().contains("not UTF-8"), "{not_utf8}");
    }

    /// `roxmltree` reads nested elements by recursion, with no bound, so
    /// a part nested a hundred thousand deep would run it out of stack
    /// and take the program down. Such a part is refused before it is
    /// parsed, in the model and in the relationships alike; nesting a
    /// real file never has is read.
    #[test]
    fn deeply_nested_xml_is_refused_before_it_is_parsed() {
        let cube = format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0));
        let nest = |depth: usize| format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth));
        let item = r#"<item objectid="1"/>"#;
        let deep = model("", &format!("{}{cube}", nest(100_000)), item);
        let err = read_model(&deep).expect_err("too deep");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "model part"),
            "{err}"
        );
        assert!(
            err.to_string().contains("more than 128 elements deep"),
            "{err}"
        );
        // `model` and `resources` are two levels: 126 more are allowed.
        assert!(read_model(&model("", &format!("{}{cube}", nest(126)), item)).is_ok());
        assert!(read_model(&model("", &format!("{}{cube}", nest(127)), item)).is_err());

        let relationships = format!("<Relationships>{}</Relationships>", nest(100_000));
        let err = read_mesh(
            &zip_of(&[("_rels/.rels", relationships.as_bytes())]),
            ModelFormat::ThreeMf,
        )
        .expect_err("too deep");
        assert!(
            err.to_string().contains("more than 128 elements deep"),
            "{err}"
        );
    }

    /// The scan counts elements and attributes, and nothing that only
    /// looks like one: tags in comments, CDATA and processing
    /// instructions, a `>`, `/>` or `=` inside an attribute value, and
    /// empty elements.
    #[test]
    fn the_scan_counts_elements_and_attributes_alone() {
        let cases = [
            ("", 0, 0),
            ("<a/>", 0, 0),
            ("<a></a>", 1, 0),
            ("<a><b/><b/><c><d/></c></a>", 2, 0),
            ("<a><b></b><b></b><b></b></a>", 2, 0),
            ("<?xml version='1.0'?><a><?pi <x><x><x> ?></a>", 1, 0),
            ("<a><!-- <x y='1' z='2'><x><x> --><b/></a>", 1, 0),
            ("<a><![CDATA[<x y='1'><x><x>]]></a>", 1, 0),
            ("<a t='>' u=\"/>\"><b v=\"'>\"><c/></b></a>", 2, 2),
            ("<a t='/'><b></b></a>", 2, 1),
            ("<a t='a=b=c' u = \"=\"/><b v='1'/>", 0, 2),
            ("<a><b><c><d>", 4, 0),
        ];
        // What the scan cannot read is refused where it starts, not
        // counted (`xml_limits`, which fails closed).
        assert_eq!(
            over_limits("<a><b t='", 9, 9),
            Some(Over::Malformed { offset: 3 })
        );
        for (text, depth, attributes) in cases {
            assert_eq!(over_limits(text, depth, attributes), None, "`{text}`");
            if depth > 0 {
                assert_eq!(
                    over_limits(text, depth - 1, attributes),
                    Some(Over::Depth),
                    "`{text}` is {depth} deep"
                );
            }
            if attributes > 0 {
                assert_eq!(
                    over_limits(text, depth, attributes - 1),
                    Some(Over::Attributes),
                    "`{text}` has an element of {attributes} attributes"
                );
            }
        }
    }

    /// The model part has a byte limit of its own, far under the
    /// package's, tied to the triangle limit: it is parsed into a tree
    /// several times its size. An entry that states more is refused from
    /// its header, before a byte is inflated or parsed.
    #[test]
    fn a_model_part_over_its_byte_limit_is_refused_before_it_is_parsed() {
        assert_eq!(MAX_MODEL_PART_BYTES, 192_000_000);
        assert_eq!(
            MAX_MODEL_PART_BYTES,
            96 * u64::try_from(MAX_TRIANGLES).unwrap()
        );
        const { assert!(MAX_MODEL_PART_BYTES < MAX_UNPACKED_BYTES) };
        assert_eq!(MAX_MODEL_NODES, 9_000_000);
        let text = two_items_inch();
        let mut bytes = package(&text);
        let stated = u32::try_from(text.len()).unwrap().to_le_bytes();
        let over = u32::try_from(MAX_MODEL_PART_BYTES + 1)
            .unwrap()
            .to_le_bytes();
        let mut patched = 0;
        for at in 0..bytes.len() - 4 {
            if bytes[at..at + 4] == stated {
                bytes[at..at + 4].copy_from_slice(&over);
                patched += 1;
            }
        }
        assert_eq!(patched, 2, "the local header and the directory");
        let err = read_mesh(&bytes, ModelFormat::ThreeMf).expect_err("over the part's limit");
        assert!(
            matches!(
                &err,
                ImportError::MeshPackageTooLarge { part, limit_bytes }
                    if part == "/3D/3dmodel.model" && *limit_bytes == MAX_MODEL_PART_BYTES
            ),
            "{err:?}"
        );
        assert!(err.to_string().contains("192000000 bytes"), "{err}");
        // What inflates is held to the same limit, whatever is stated.
        const ALLOWANCE: u64 = 64 * 1024;
        let padded = format!("{text}{}", " ".repeat(100_000));
        assert!(matches!(
            read_within(&package(&padded), ALLOWANCE),
            Err(ImportError::MeshPackageTooLarge { .. })
        ));
    }

    /// An element of very many attributes would cost their square to
    /// parse, so it is refused before it is.
    #[test]
    fn an_element_with_too_many_attributes_is_refused_before_it_is_parsed() {
        let attributes =
            |count: usize| -> String { (0..count).map(|k| format!(r#" a{k}="1""#)).collect() };
        let text = |count: usize| {
            model(
                "",
                &format!(
                    r#"<object id="1"{}>{}</object>"#,
                    attributes(count),
                    box_mesh(1.0, 1.0, 1.0)
                ),
                r#"<item objectid="1"/>"#,
            )
        };
        // The object has its `id` too.
        assert!(read_model(&text(MAX_ATTRIBUTES - 1)).is_ok());
        let err = read_model(&text(MAX_ATTRIBUTES)).expect_err("too many attributes");
        assert!(
            matches!(&err, ImportError::MeshElement { element, .. } if element == "model part"),
            "{err:?}"
        );
        assert!(err.to_string().contains("more than 96 attributes"), "{err}");
        assert!(read_model(&text(200_000)).is_err());
    }

    /// A model may declare 64 namespaces beyond the core's and require
    /// 64 prefixes; one more of either refuses the file.
    #[test]
    fn more_extensions_than_a_file_may_declare_are_refused() {
        let cube = format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0));
        let item = r#"<item objectid="1"/>"#;
        let namespaces = |count: usize| -> String {
            (0..count)
                .map(|k| format!(r#" xmlns:e{k}="https://dreamcarve.example/e{k}""#))
                .collect()
        };
        let file = read_model(&model(&namespaces(MAX_EXTENSIONS), &cube, item)).unwrap();
        assert_eq!(file.notes.len(), MAX_EXTENSIONS);
        let err = read_model(&model(&namespaces(MAX_EXTENSIONS + 1), &cube, item))
            .expect_err("65 namespaces");
        assert!(
            matches!(err, ImportError::MeshTooManyExtensions { limit: 64 }),
            "{err:?}"
        );
        assert!(err.to_string().contains("more than 64 extensions"), "{err}");

        let required = |count: usize| -> String {
            let prefixes: Vec<String> = (0..count).map(|k| format!("r{k}")).collect();
            format!(r#"requiredextensions="{}""#, prefixes.join(" "))
        };
        // 64 undeclared prefixes are refused for what they are, not as
        // too many.
        let err = read_model(&model(&required(MAX_EXTENSIONS), &cube, item))
            .expect_err("64 undeclared prefixes");
        assert!(
            matches!(err, ImportError::MeshRequiredPrefixUndeclared { .. }),
            "{err:?}"
        );
        let err = read_model(&model(&required(MAX_EXTENSIONS + 1), &cube, item))
            .expect_err("65 required prefixes");
        assert!(
            matches!(err, ImportError::MeshTooManyExtensions { limit: 64 }),
            "{err:?}"
        );
    }

    /// A required extension listed many times is named once, and so is
    /// a namespace under two prefixes, by the prefix that requires it; a
    /// hundred thousand undeclared prefixes cost no more than their
    /// length and are refused by the first.
    #[test]
    fn a_required_extension_listed_many_times_is_named_once() {
        let cube = format!(r#"<object id="1">{}</object>"#, box_mesh(1.0, 1.0, 1.0));
        let item = r#"<item objectid="1"/>"#;
        let required = |prefix: &str, namespace: &str| super::super::RequiredExtension {
            prefix: prefix.to_owned(),
            namespace: namespace.to_owned(),
        };
        let err = read_model(&model(
            r#"requiredextensions="p p  p" xmlns:p="https://dreamcarve.example/p" xmlns:q="https://dreamcarve.example/q""#,
            &cube,
            item,
        ))
        .expect_err("refused");
        assert!(
            matches!(&err, ImportError::MeshExtensionRequired { extensions } if *extensions == vec![required("p", "https://dreamcarve.example/p")]),
            "{err:?}"
        );
        let many = format!(r#"requiredextensions="{}""#, "s t ".repeat(100_000));
        let err = read_model(&model(&many, &cube, item)).expect_err("refused");
        assert!(
            matches!(&err, ImportError::MeshRequiredPrefixUndeclared { prefix } if prefix == "s"),
            "{err:?}"
        );
        let twice = read_model(&model(
            r#"requiredextensions="b" xmlns:a="https://dreamcarve.example/p" xmlns:b="https://dreamcarve.example/p""#,
            &cube,
            item,
        ))
        .expect_err("refused");
        assert!(
            matches!(&twice, ImportError::MeshExtensionRequired { extensions } if *extensions == vec![required("b", "https://dreamcarve.example/p")]),
            "{twice:?}"
        );
        let two = read_model(&model(
            r#"requiredextensions="q p" xmlns:p="https://dreamcarve.example/p" xmlns:q="https://dreamcarve.example/q""#,
            &cube,
            item,
        ))
        .expect_err("refused");
        assert!(
            matches!(&two, ImportError::MeshExtensionRequired { extensions } if *extensions == vec![
                required("p", "https://dreamcarve.example/p"),
                required("q", "https://dreamcarve.example/q"),
            ]),
            "{two:?}"
        );
        assert!(
            two.to_string().contains("https://dreamcarve.example/q"),
            "{two}"
        );
    }

    /// The twelve numbers are a point's map as a row on the left of the
    /// matrix (3.3), `compose` is one map after another, and `affine` is
    /// the same map in DreamCarve's form.
    #[test]
    fn a_transform_is_twelve_numbers_row_by_row() {
        let turn: Xf = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 5.0, 0.0, 0.0];
        let grow: Xf = [2.0, 0.0, 0.0, 0.0, 3.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 7.0];
        let p = [1.0, 2.0, 3.0];
        assert_eq!(apply(&turn, p), [3.0, 1.0, 3.0]);
        assert_eq!(apply(&grow, p), [2.0, 6.0, 19.0]);
        assert_eq!(
            apply(&compose(&turn, &grow), p),
            apply(&grow, apply(&turn, p))
        );
        assert_eq!(
            apply(&compose(&grow, &turn), p),
            apply(&turn, apply(&grow, p))
        );
        assert_eq!(apply(&compose(&IDENTITY, &turn), p), apply(&turn, p));
        let moved = affine(&turn).apply(dc_geometry::Point3::new(1.0, 2.0, 3.0));
        assert_eq!([moved.x, moved.y, moved.z], [3.0, 1.0, 3.0]);
        assert_eq!(determinant(&turn), 1.0);
        assert_eq!(determinant(&grow), 24.0);
        assert_eq!(in_mm(turn, 25.4)[9], 127.0);
        assert_eq!(parse_xf(None), Ok(IDENTITY));
        assert_eq!(parse_xf(Some(" 0 1 0  -1 0 0\n0 0 1 5 0 0 ")), Ok(turn));
        assert!(parse_xf(Some("")).is_err());
    }
}
