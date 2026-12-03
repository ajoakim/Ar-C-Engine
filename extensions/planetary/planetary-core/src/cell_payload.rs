//! Topology-agnostic cell payload (version 4; dataset cells with colour use 6): vertices with morph targets, vertex class and height
//! range, no indices (those are shared per [`crate::IndexVariant`]). Little-endian, fully
//! validated. Version 3 (no morph targets) is rejected by the decoder.

use engine_sdk::{DVec3, VertexPosNormalUv};

use crate::heights::VertexColour;
use crate::morph::{MorphVertex, own_slope_byte};
use crate::topology::CellMesh;

/// `b"CELL"` little-endian.
pub const CELL_PAYLOAD_MAGIC: u32 = 0x4C4C_4543;
pub const CELL_PAYLOAD_VERSION: u32 = 4;
/// Version 5 (plan 14-03): v4 plus 8 bytes per vertex of colour (land rgb, water mask, water rgb,
/// one zero byte). Written only for dataset meshes that carry colours; procedural cells stay v4.
pub const CELL_PAYLOAD_VERSION_V5: u32 = 5;
/// Bytes of one v5 vertex.
pub const CELL_VERTEX_BYTES_V5: usize = CELL_VERTEX_BYTES + 8;
/// Version 6 (plan 14-05): v5 plus 8 bytes per vertex: the geomorph colour (land rgb, morph mask,
/// water rgb) and the relief character byte. Written for dataset meshes that carry colours; the
/// decoder still accepts v5 (the morph colour then equals the colour, the character is zero).
pub const CELL_PAYLOAD_VERSION_V6: u32 = 6;
/// Bytes of one v6 vertex.
pub const CELL_VERTEX_BYTES_V6: usize = CELL_VERTEX_BYTES + 16;
/// Version 7 (quick task 16, the shoreline field): v6 plus one byte per vertex, so that the water
/// mask byte of the colour and of the geomorph colour become the high bytes of a 16-bit field
/// (the low bytes are the zero byte of the first block and the added byte). Written for dataset
/// meshes that carry colours; the decoder still accepts v5 and v6, whose mask is 0 or 255.
pub const CELL_PAYLOAD_VERSION_V7: u32 = 7;
/// Bytes of one v7 vertex.
pub const CELL_VERTEX_BYTES_V7: usize = CELL_VERTEX_BYTES + 17;
/// Version 8 (plan 12-03): v4 plus the appearance morph normal (3 x f32) per vertex.
pub const CELL_PAYLOAD_VERSION_V8: u32 = 8;
/// Bytes of one v8 vertex.
pub const CELL_VERTEX_BYTES_V8: usize = CELL_VERTEX_BYTES + 12;
/// Version 9 (plan 12-03, 12-05): v7 plus the morph normal (3 x f32), the morph relief character
/// and the morph slope (one byte each) per vertex.
pub const CELL_PAYLOAD_VERSION_V9: u32 = 9;
/// Bytes of one v9 vertex.
pub const CELL_VERTEX_BYTES_V9: usize = CELL_VERTEX_BYTES_V7 + 14;
/// Version 3 (legacy, 8 floats per vertex); only the doc-hidden v3 encoder writes it.
const CELL_PAYLOAD_VERSION_V3: u32 = 3;
/// Bytes of one v4 vertex: position(3), normal(3), uv(2), morph_position(3), morph_uv(2) as f32.
pub const CELL_VERTEX_BYTES: usize = 52;
/// magic u32, version u32, raw u64, vertex_class u8 + 3 zero bytes, vertex_count u32,
/// origin 3*f64, bound_radius f32, skirt_depth f64, height_min f64, height_max f64.
pub const CELL_HEADER_LEN: usize = 76;

#[derive(Clone, Debug, PartialEq)]
pub enum PayloadError {
    Truncated {
        expected: usize,
        got: usize,
    },
    BadMagic(u32),
    BadVersion(u32),
    IdMismatch {
        expected: u64,
        got: u64,
    },
    CountMismatch {
        vertices: u32,
        indices: u32,
    },
    NonFinite,
    BadRange,
    BadClass(u8),
    BadPadding,
    /// A morph normal is not unit length (tolerance 1e-3).
    BadNormal,
}

impl core::fmt::Display for PayloadError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PayloadError::Truncated { expected, got } => {
                write!(f, "payload length {got}, expected {expected}")
            }
            PayloadError::BadMagic(m) => write!(f, "bad payload magic {m:#x}"),
            PayloadError::BadVersion(v) => write!(f, "unsupported payload version {v}"),
            PayloadError::IdMismatch { expected, got } => {
                write!(f, "payload id {got:#x}, expected {expected:#x}")
            }
            PayloadError::CountMismatch { vertices, indices } => {
                write!(f, "bad counts: {vertices} vertices, {indices} indices")
            }
            PayloadError::NonFinite => write!(f, "non-finite float in payload"),
            PayloadError::BadRange => write!(f, "payload height range min > max"),
            PayloadError::BadClass(c) => write!(f, "unknown vertex class {c}"),
            PayloadError::BadPadding => write!(f, "non-zero reserved payload bytes"),
            PayloadError::BadNormal => write!(f, "morph normal is not unit length"),
        }
    }
}

impl std::error::Error for PayloadError {}

fn write_header(m: &CellMesh, version: u32, vertex_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(CELL_HEADER_LEN + m.vertices.len() * vertex_bytes);
    out.extend_from_slice(&CELL_PAYLOAD_MAGIC.to_le_bytes());
    out.extend_from_slice(&version.to_le_bytes());
    out.extend_from_slice(&m.raw.to_le_bytes());
    out.extend_from_slice(&[m.vertex_class, 0, 0, 0]);
    out.extend_from_slice(&(m.vertices.len() as u32).to_le_bytes());
    out.extend_from_slice(&m.origin.x.to_le_bytes());
    out.extend_from_slice(&m.origin.y.to_le_bytes());
    out.extend_from_slice(&m.origin.z.to_le_bytes());
    out.extend_from_slice(&m.bound_radius.to_le_bytes());
    out.extend_from_slice(&m.skirt_depth.to_le_bytes());
    out.extend_from_slice(&m.height_min.to_le_bytes());
    out.extend_from_slice(&m.height_max.to_le_bytes());
    out
}

/// Serialises `mesh` as a v4 (v7 when coloured) payload: the legacy layout, which drops the
/// appearance morph normal and `morph_rough` (use [`encode_cell_payload_v8`] for a lossless
/// round trip). The vertex count is taken from the mesh; `morph` must have one entry per vertex.
#[must_use]
pub fn encode_cell_payload(m: &CellMesh) -> Vec<u8> {
    encode(m, false)
}

/// Serialises `mesh` as a v8 (v9 when coloured) payload: the legacy bytes of every vertex followed
/// by the morph normal and, when coloured, `morph_rough`.
#[must_use]
pub fn encode_cell_payload_v8(m: &CellMesh) -> Vec<u8> {
    encode(m, true)
}

fn encode(m: &CellMesh, targets: bool) -> Vec<u8> {
    debug_assert_eq!(m.morph.len(), m.vertices.len());
    let coloured = !m.colours.is_empty();
    debug_assert!(!coloured || m.colours.len() == m.vertices.len());
    let mut out = match (coloured, targets) {
        (true, true) => write_header(m, CELL_PAYLOAD_VERSION_V9, CELL_VERTEX_BYTES_V9),
        (true, false) => write_header(m, CELL_PAYLOAD_VERSION_V7, CELL_VERTEX_BYTES_V7),
        (false, true) => write_header(m, CELL_PAYLOAD_VERSION_V8, CELL_VERTEX_BYTES_V8),
        (false, false) => write_header(m, CELL_PAYLOAD_VERSION, CELL_VERTEX_BYTES),
    };
    for (k, (v, t)) in m.vertices.iter().zip(&m.morph).enumerate() {
        for f in v
            .position
            .iter()
            .chain(&v.normal)
            .chain(&v.uv)
            .chain(&t.position)
            .chain(&t.uv)
        {
            out.extend_from_slice(&f.to_le_bytes());
        }
        if coloured {
            let c = m.colours[k];
            out.extend_from_slice(&[c.land[0], c.land[1], c.land[2], c.mask]);
            out.extend_from_slice(&[c.water[0], c.water[1], c.water[2], c.mask_lo]);
            out.extend_from_slice(&[
                c.morph_land[0],
                c.morph_land[1],
                c.morph_land[2],
                c.morph_mask,
            ]);
            out.extend_from_slice(&[
                c.morph_water[0],
                c.morph_water[1],
                c.morph_water[2],
                c.rough,
            ]);
            out.push(c.morph_mask_lo);
        }
        if targets {
            for f in &t.normal {
                out.extend_from_slice(&f.to_le_bytes());
            }
            if coloured {
                out.push(m.colours[k].morph_rough);
                out.push(m.colours[k].morph_slope);
            }
        }
    }
    out
}

/// Legacy v3 encoder (no morph fields). Kept only so the v3 byte goldens stay as `*_v3` tests; the
/// decoder never accepts its output.
#[doc(hidden)]
#[must_use]
pub fn encode_cell_payload_v3(m: &CellMesh) -> Vec<u8> {
    let mut out = write_header(m, CELL_PAYLOAD_VERSION_V3, 32);
    for v in &m.vertices {
        for f in v.position.iter().chain(&v.normal).chain(&v.uv) {
            out.extend_from_slice(&f.to_le_bytes());
        }
    }
    out
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

fn f32_at(b: &[u8], o: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

fn f64_at(b: &[u8], o: usize) -> Option<f64> {
    Some(f64::from_le_bytes(b.get(o..o + 8)?.try_into().ok()?))
}

/// Validates then decodes `bytes` for the cell `expected_raw`. `vertex_count_of_class` returns the
/// exact vertex count of a class, or `None` for an unknown class.
pub fn decode_cell_payload(
    bytes: &[u8],
    expected_raw: u64,
    vertex_count_of_class: &dyn Fn(u8) -> Option<u32>,
) -> Result<CellMesh, PayloadError> {
    let truncated = |expected: usize| PayloadError::Truncated {
        expected,
        got: bytes.len(),
    };
    if bytes.len() < CELL_HEADER_LEN {
        return Err(truncated(CELL_HEADER_LEN));
    }
    let magic = u32_at(bytes, 0).ok_or_else(|| truncated(CELL_HEADER_LEN))?;
    if magic != CELL_PAYLOAD_MAGIC {
        return Err(PayloadError::BadMagic(magic));
    }
    let version = u32_at(bytes, 4).ok_or_else(|| truncated(CELL_HEADER_LEN))?;
    if version != CELL_PAYLOAD_VERSION
        && version != CELL_PAYLOAD_VERSION_V5
        && version != CELL_PAYLOAD_VERSION_V6
        && version != CELL_PAYLOAD_VERSION_V7
        && version != CELL_PAYLOAD_VERSION_V8
        && version != CELL_PAYLOAD_VERSION_V9
    {
        return Err(PayloadError::BadVersion(version));
    }
    let coloured = version != CELL_PAYLOAD_VERSION && version != CELL_PAYLOAD_VERSION_V8;
    let targets = version >= CELL_PAYLOAD_VERSION_V8;
    let v7 = version == CELL_PAYLOAD_VERSION_V7 || version == CELL_PAYLOAD_VERSION_V9;
    let v6 = version == CELL_PAYLOAD_VERSION_V6 || v7;
    let vbytes = match version {
        CELL_PAYLOAD_VERSION_V9 => CELL_VERTEX_BYTES_V9,
        CELL_PAYLOAD_VERSION_V8 => CELL_VERTEX_BYTES_V8,
        CELL_PAYLOAD_VERSION_V7 => CELL_VERTEX_BYTES_V7,
        CELL_PAYLOAD_VERSION_V6 => CELL_VERTEX_BYTES_V6,
        CELL_PAYLOAD_VERSION_V5 => CELL_VERTEX_BYTES_V5,
        _ => CELL_VERTEX_BYTES,
    };
    let raw = u64_at(bytes, 8).ok_or_else(|| truncated(CELL_HEADER_LEN))?;
    if raw != expected_raw {
        return Err(PayloadError::IdMismatch {
            expected: expected_raw,
            got: raw,
        });
    }
    let class = bytes[16];
    if bytes[17..20].iter().any(|b| *b != 0) {
        return Err(PayloadError::BadPadding);
    }
    let want_vc = vertex_count_of_class(class).ok_or(PayloadError::BadClass(class))?;
    let vc = u32_at(bytes, 20).ok_or_else(|| truncated(CELL_HEADER_LEN))?;
    if vc != want_vc {
        return Err(PayloadError::CountMismatch {
            vertices: vc,
            indices: 0,
        });
    }
    let want = CELL_HEADER_LEN + vc as usize * vbytes;
    if bytes.len() != want {
        return Err(truncated(want));
    }
    let rd = |o: usize| f64_at(bytes, o).ok_or(PayloadError::NonFinite);
    let origin = DVec3::new(rd(24)?, rd(32)?, rd(40)?);
    let bound_radius = f32_at(bytes, 48).ok_or(PayloadError::NonFinite)?;
    let skirt_depth = rd(52)?;
    let height_min = rd(60)?;
    let height_max = rd(68)?;
    let header_floats = [
        origin.x,
        origin.y,
        origin.z,
        f64::from(bound_radius),
        skirt_depth,
        height_min,
        height_max,
    ];
    if header_floats.iter().any(|f| !f.is_finite()) {
        return Err(PayloadError::NonFinite);
    }
    if height_min > height_max {
        return Err(PayloadError::BadRange);
    }
    let mut vertices = Vec::with_capacity(vc as usize);
    let mut morph = Vec::with_capacity(vc as usize);
    let mut colours = Vec::with_capacity(if coloured { vc as usize } else { 0 });
    let mut o = CELL_HEADER_LEN;
    for _ in 0..vc {
        let mut f = [0.0f32; 13];
        for slot in &mut f {
            let v = f32_at(bytes, o).ok_or(PayloadError::NonFinite)?;
            if !v.is_finite() {
                return Err(PayloadError::NonFinite);
            }
            *slot = v;
            o += 4;
        }
        vertices.push(VertexPosNormalUv {
            position: [f[0], f[1], f[2]],
            normal: [f[3], f[4], f[5]],
            uv: [f[6], f[7]],
        });
        morph.push(MorphVertex {
            position: [f[8], f[9], f[10]],
            uv: [f[11], f[12]],
            normal: [f[3], f[4], f[5]],
        });
        if coloured {
            let b = bytes.get(o..o + 8).ok_or_else(|| truncated(want))?;
            if (!v7 && b[7] != 0) || (!v7 && b[3] != 0 && b[3] != 255) {
                return Err(PayloadError::BadPadding);
            }
            let mut vc = VertexColour {
                land: [b[0], b[1], b[2]],
                mask: b[3],
                mask_lo: if v7 { b[7] } else { 0 },
                water: [b[4], b[5], b[6]],
                morph_land: [b[0], b[1], b[2]],
                morph_water: [b[4], b[5], b[6]],
                morph_mask: b[3],
                morph_mask_lo: if v7 { b[7] } else { 0 },
                rough: 0,
                morph_rough: 0,
                morph_slope: 0,
            };
            o += 8;
            if v6 {
                let m = bytes.get(o..o + 8).ok_or_else(|| truncated(want))?;
                if !v7 && m[3] != 0 && m[3] != 255 {
                    return Err(PayloadError::BadPadding);
                }
                vc.morph_land = [m[0], m[1], m[2]];
                vc.morph_mask = m[3];
                vc.morph_water = [m[4], m[5], m[6]];
                vc.rough = m[7];
                vc.morph_rough = m[7];
                o += 8;
                if v7 {
                    let lo = *bytes.get(o).ok_or_else(|| truncated(want))?;
                    vc.morph_mask_lo = lo;
                    o += 1;
                }
            }
            if !targets {
                // Legacy payload: the slope target is the vertex's own slope (identity).
                let v = &vertices[vertices.len() - 1];
                vc.morph_slope = own_slope_byte(origin, v.position, v.normal);
            }
            colours.push(vc);
        }
        if targets {
            let mut n = [0.0f32; 3];
            for slot in &mut n {
                let v = f32_at(bytes, o).ok_or(PayloadError::NonFinite)?;
                if !v.is_finite() {
                    return Err(PayloadError::NonFinite);
                }
                *slot = v;
                o += 4;
            }
            let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if (len - 1.0).abs() > 1e-3 {
                return Err(PayloadError::BadNormal);
            }
            if let Some(m) = morph.last_mut() {
                m.normal = n;
            }
            if coloured {
                let r = *bytes.get(o).ok_or_else(|| truncated(want))?;
                o += 1;
                let sl = *bytes.get(o).ok_or_else(|| truncated(want))?;
                o += 1;
                if let Some(c) = colours.last_mut() {
                    c.morph_rough = r;
                    c.morph_slope = sl;
                }
            }
        }
    }
    Ok(CellMesh {
        raw,
        vertex_class: class,
        origin,
        vertices,
        morph,
        colours,
        bound_radius,
        skirt_depth,
        height_min,
        height_max,
    })
}
