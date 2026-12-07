//! Versioned quantised tile payload that a compute kernel can decode (ADR-0044).
//!
//! A square grid of `f32` samples is stored as 16-bit quantised values `q` with a per-tile base
//! and scale (`h = base + q * scale`, scale 0 for a constant tile). Two block layouts:
//!
//! * [`TileMode::Absolute`]: `n * n` little-endian `u16`, row-major.
//! * [`TileMode::RowDelta8`]: `n` little-endian `u16` row starts (padded to 4 bytes), then
//!   `n * (n - 1)` signed bytes, the step from the previous sample of the row (row-major).
//!
//! The data is padded to a multiple of 4 bytes so a kernel reads whole `u32` words. All integers
//! are little-endian. This is a payload next to, not instead of, any pack codec: nothing here
//! knows what the samples mean (heights, a sidecar channel, anything). [`decode_tile_payload`] is
//! the CPU twin of `tile_decode.wgsl` and runs the same `f32` arithmetic.

use crate::compute::{ComputeWorkload, GpuCapabilities, Tolerance};

/// First four bytes of every payload.
pub const TILE_MAGIC: [u8; 4] = *b"ATQT";
/// Payload version this module reads and writes. A reader rejects any other version.
pub const TILE_PAYLOAD_VERSION: u16 = 1;
/// Header size in bytes.
pub const TILE_HEADER_BYTES: usize = 24;
/// Smallest and largest nodes per edge.
pub const TILE_MIN_NODES: u32 = 2;
/// See [`TILE_MIN_NODES`].
pub const TILE_MAX_NODES: u32 = 1024;
/// Workgroup size of the decode kernel (one row per invocation).
pub const TILE_DECODE_WORKGROUP: u32 = 64;
const Q_MAX: i32 = 0xffff;

/// Block layout of the data section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileMode {
    /// Absolute 16-bit values.
    Absolute = 0,
    /// Per-row absolute start plus signed 8-bit steps.
    RowDelta8 = 1,
}

/// Why a payload could not be written or read.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TilePayloadError {
    /// Shorter than the header or than the sizes it declares.
    #[error("tile payload truncated")]
    Truncated,
    /// Wrong magic bytes.
    #[error("tile payload has a bad magic")]
    BadMagic,
    /// A version this build does not know (old readers must refuse, not guess).
    #[error("unsupported tile payload version {0}")]
    UnsupportedVersion(u16),
    /// Unknown mode, node count out of range or inconsistent data length.
    #[error("invalid tile payload: {0}")]
    Invalid(&'static str),
    /// A NaN or infinite sample cannot be quantised.
    #[error("non-finite sample")]
    NonFinite,
}

/// Parsed header.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TileHeader {
    /// Block layout.
    pub mode: TileMode,
    /// Nodes per edge.
    pub nodes: u32,
    /// Value of `q == 0`.
    pub base: f32,
    /// Step of one quantisation unit.
    pub scale: f32,
    /// Bytes of the data section (a multiple of 4).
    pub data_bytes: u32,
}

/// Byte size of the data section for `mode` and `nodes`.
#[must_use]
pub fn data_bytes(mode: TileMode, nodes: u32) -> usize {
    let n = nodes as usize;
    let raw = match mode {
        TileMode::Absolute => n * n * 2,
        TileMode::RowDelta8 => (n * 2).next_multiple_of(4) + n * (n - 1),
    };
    raw.next_multiple_of(4)
}

/// How the base and scale are chosen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quant {
    /// Minimum and maximum map to `0` and `65535`: error at most `scale / 2`.
    Auto,
    /// Caller's base and scale (for example `1.0` for integer metres: lossless).
    Fixed {
        /// Value of `q == 0`.
        base: f32,
        /// Step of one unit.
        scale: f32,
    },
}

fn quantise(h: f32, base: f32, inv: f32) -> i32 {
    (((h - base) * inv).round() as i32).clamp(0, Q_MAX)
}

/// Encodes `nodes * nodes` samples. With `prefer_delta` the row-delta layout is used when every
/// step fits a signed byte, otherwise the absolute layout (never an error).
///
/// # Errors
/// Fails on a bad node count or length, or a non-finite sample.
pub fn encode_tile_payload(
    samples: &[f32],
    nodes: u32,
    quant: Quant,
    prefer_delta: bool,
) -> Result<Vec<u8>, TilePayloadError> {
    if !(TILE_MIN_NODES..=TILE_MAX_NODES).contains(&nodes) {
        return Err(TilePayloadError::Invalid("node count out of range"));
    }
    let n = nodes as usize;
    if samples.len() != n * n {
        return Err(TilePayloadError::Invalid(
            "sample count is not nodes squared",
        ));
    }
    if samples.iter().any(|v| !v.is_finite()) {
        return Err(TilePayloadError::NonFinite);
    }
    let (base, scale) = match quant {
        Quant::Fixed { base, scale } => (base, scale),
        Quant::Auto => {
            let lo = samples.iter().copied().fold(f32::INFINITY, f32::min);
            let hi = samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            (lo, (hi - lo) / Q_MAX as f32)
        }
    };
    let inv = if scale > 0.0 { 1.0 / scale } else { 0.0 };
    let q: Vec<i32> = samples.iter().map(|&h| quantise(h, base, inv)).collect();
    let delta_ok = prefer_delta
        && q.chunks(n).all(|row| {
            row.windows(2)
                .all(|w| (-128..=127).contains(&(w[1] - w[0])))
        });
    let mode = if delta_ok {
        TileMode::RowDelta8
    } else {
        TileMode::Absolute
    };
    let len = data_bytes(mode, nodes);
    let mut out = Vec::with_capacity(TILE_HEADER_BYTES + len);
    out.extend_from_slice(&TILE_MAGIC);
    out.extend_from_slice(&TILE_PAYLOAD_VERSION.to_le_bytes());
    out.extend_from_slice(&(mode as u16).to_le_bytes());
    out.extend_from_slice(&nodes.to_le_bytes());
    out.extend_from_slice(&base.to_le_bytes());
    out.extend_from_slice(&scale.to_le_bytes());
    out.extend_from_slice(&(len as u32).to_le_bytes());
    match mode {
        TileMode::Absolute => {
            for v in &q {
                out.extend_from_slice(&(*v as u16).to_le_bytes());
            }
        }
        TileMode::RowDelta8 => {
            for row in q.chunks(n) {
                out.extend_from_slice(&(row[0] as u16).to_le_bytes());
            }
            out.resize(TILE_HEADER_BYTES + (n * 2).next_multiple_of(4), 0);
            for row in q.chunks(n) {
                out.extend(row.windows(2).map(|w| (w[1] - w[0]) as i8 as u8));
            }
        }
    }
    out.resize(TILE_HEADER_BYTES + len, 0);
    Ok(out)
}

/// Parses and validates a payload; returns the header and the data section.
///
/// # Errors
/// Fails on a short or inconsistent payload, a bad magic or an unknown version or mode.
pub fn parse_tile_payload(bytes: &[u8]) -> Result<(TileHeader, &[u8]), TilePayloadError> {
    if bytes.len() < TILE_HEADER_BYTES {
        return Err(TilePayloadError::Truncated);
    }
    if bytes[0..4] != TILE_MAGIC {
        return Err(TilePayloadError::BadMagic);
    }
    let u16_at = |o: usize| u16::from_le_bytes([bytes[o], bytes[o + 1]]);
    let u32_at =
        |o: usize| u32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]);
    let version = u16_at(4);
    if version != TILE_PAYLOAD_VERSION {
        return Err(TilePayloadError::UnsupportedVersion(version));
    }
    let mode = match u16_at(6) {
        0 => TileMode::Absolute,
        1 => TileMode::RowDelta8,
        _ => return Err(TilePayloadError::Invalid("unknown mode")),
    };
    let nodes = u32_at(8);
    if !(TILE_MIN_NODES..=TILE_MAX_NODES).contains(&nodes) {
        return Err(TilePayloadError::Invalid("node count out of range"));
    }
    let base = f32::from_bits(u32_at(12));
    let scale = f32::from_bits(u32_at(16));
    let declared = u32_at(20);
    if declared as usize != data_bytes(mode, nodes) {
        return Err(TilePayloadError::Invalid(
            "data length does not match the layout",
        ));
    }
    if !base.is_finite() || !scale.is_finite() {
        return Err(TilePayloadError::Invalid("non-finite base or scale"));
    }
    let data = bytes
        .get(TILE_HEADER_BYTES..TILE_HEADER_BYTES + declared as usize)
        .ok_or(TilePayloadError::Truncated)?;
    Ok((
        TileHeader {
            mode,
            nodes,
            base,
            scale,
            data_bytes: declared,
        },
        data,
    ))
}

/// CPU twin of the decode kernel: `base + q * scale` per sample, row-major.
///
/// # Errors
/// See [`parse_tile_payload`].
pub fn decode_tile_payload(bytes: &[u8]) -> Result<Vec<f32>, TilePayloadError> {
    let (h, data) = parse_tile_payload(bytes)?;
    let n = h.nodes as usize;
    let mut out = Vec::with_capacity(n * n);
    match h.mode {
        TileMode::Absolute => {
            for c in data[..n * n * 2].as_chunks::<2>().0 {
                out.push(h.base + f32::from(u16::from_le_bytes([c[0], c[1]])) * h.scale);
            }
        }
        TileMode::RowDelta8 => {
            let steps = &data[(n * 2).next_multiple_of(4)..];
            for r in 0..n {
                let mut q = i32::from(u16::from_le_bytes([data[r * 2], data[r * 2 + 1]]));
                out.push(h.base + q as f32 * h.scale);
                for i in 0..n - 1 {
                    q = (q + i32::from(steps[r * (n - 1) + i] as i8)) & Q_MAX;
                    out.push(h.base + q as f32 * h.scale);
                }
            }
        }
    }
    Ok(out)
}

/// The decode parity tolerance for samples of magnitude up to `max_abs`: two `f32` ulps at that
/// magnitude. The CPU computes `base + q * scale` with a rounded product; a GPU may contract it
/// into one fused multiply-add. Integer decoding (`q`) is exact on both sides.
#[must_use]
pub fn tile_decode_tolerance(max_abs: f32) -> Tolerance {
    Tolerance {
        field: "tile_sample",
        abs: f64::from(max_abs) * 2f64.powi(-22),
        rel: 0.0,
        max_bad_fraction: 0.0,
    }
}

/// The decode as a [`ComputeWorkload`]: the CPU twin and the capability test of the GPU kernel.
#[derive(Debug, Clone, Copy, Default)]
pub struct TileDecodeWorkload;

impl TileDecodeWorkload {
    /// Whether the decode kernel can run: compute, three storage buffers, a 64-wide workgroup.
    #[must_use]
    pub fn kernel_supported(caps: &GpuCapabilities) -> bool {
        caps.compute
            && caps.max_storage_buffers_per_stage >= 3
            && caps.max_invocations_per_workgroup >= TILE_DECODE_WORKGROUP
            && caps.max_workgroup_size_x >= TILE_DECODE_WORKGROUP
    }
}

impl ComputeWorkload for TileDecodeWorkload {
    type Input = Vec<Vec<u8>>;
    type Output = Vec<Result<Vec<f32>, TilePayloadError>>;

    fn name(&self) -> &'static str {
        "tile_decode"
    }

    fn supported(&self, caps: &GpuCapabilities) -> bool {
        Self::kernel_supported(caps)
    }

    fn cpu(&self, input: &Self::Input) -> Self::Output {
        input.iter().map(|p| decode_tile_payload(p)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = self.0;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^ (z >> 31)
        }
        fn unit(&mut self) -> f32 {
            (self.next() >> 40) as f32 / (1u64 << 24) as f32
        }
    }

    fn field(rng: &mut Rng, n: usize, smooth: bool) -> Vec<f32> {
        let amp = 10f32.powf(rng.unit() * 4.0);
        let off = (rng.unit() - 0.5) * 20_000.0;
        let mut v = vec![0.0f32; n * n];
        for j in 0..n {
            for i in 0..n {
                v[j * n + i] = off
                    + if smooth {
                        amp * ((i as f32 * 0.07).sin() + (j as f32 * 0.05).cos())
                    } else {
                        amp * (rng.unit() - 0.5)
                    };
            }
        }
        v
    }

    /// Property test (seeded, many cases): encode then CPU decode stays within half a
    /// quantisation step for both layouts, constant tiles are exact, delta falls back safely.
    #[test]
    fn round_trip_is_within_the_quantisation_step() {
        let mut rng = Rng(0x29_0001);
        let mut delta_seen = 0;
        for case in 0..600 {
            let n = 2 + (rng.next() % 40) as usize;
            let smooth = case % 2 == 0;
            let samples = field(&mut rng, n, smooth);
            // Smooth fields get a coarse step (2000 levels) so the 8-bit row deltas fit.
            let lo = samples.iter().copied().fold(f32::INFINITY, f32::min);
            let hi = samples.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let quant = if smooth && hi > lo {
                Quant::Fixed {
                    base: lo,
                    scale: (hi - lo) / 2000.0,
                }
            } else {
                Quant::Auto
            };
            let bytes = encode_tile_payload(&samples, n as u32, quant, true).unwrap();
            let (h, _) = parse_tile_payload(&bytes).unwrap();
            delta_seen += usize::from(h.mode == TileMode::RowDelta8);
            let back = decode_tile_payload(&bytes).unwrap();
            let max_abs = samples.iter().fold(0f32, |m, v| m.max(v.abs()));
            let allow = h.scale * 0.5 * 1.001 + max_abs * 2f32.powi(-21);
            for (a, b) in samples.iter().zip(&back) {
                assert!((a - b).abs() <= allow, "case {case}: {a} vs {b} > {allow}");
            }
            assert_eq!(bytes.len(), TILE_HEADER_BYTES + data_bytes(h.mode, h.nodes));
        }
        assert!(
            delta_seen > 50,
            "the smooth fields must use the delta layout"
        );
        let flat = vec![7.25f32; 25];
        let b = encode_tile_payload(&flat, 5, Quant::Auto, true).unwrap();
        assert_eq!(decode_tile_payload(&b).unwrap(), flat);
    }

    #[test]
    fn integer_metres_with_unit_scale_are_lossless_in_both_layouts() {
        let mut rng = Rng(7);
        for delta in [false, true] {
            let n = 33;
            let samples: Vec<f32> = (0..n * n)
                .map(|i| (-300 + (i % n) * 3 + (rng.next() % 3) as i32) as f32)
                .collect();
            let q = Quant::Fixed {
                base: -300.0,
                scale: 1.0,
            };
            let b = encode_tile_payload(&samples, n as u32, q, delta).unwrap();
            assert_eq!(decode_tile_payload(&b).unwrap(), samples);
            let (h, _) = parse_tile_payload(&b).unwrap();
            assert_eq!(h.mode == TileMode::RowDelta8, delta);
        }
    }

    #[test]
    fn malformed_payloads_are_refused() {
        let good = encode_tile_payload(&[0.0, 1.0, 2.0, 3.0], 2, Quant::Auto, false).unwrap();
        assert!(decode_tile_payload(&good).is_ok());
        assert_eq!(
            decode_tile_payload(&good[..10]),
            Err(TilePayloadError::Truncated)
        );
        let mut v = good.clone();
        v[0] = b'X';
        assert_eq!(decode_tile_payload(&v), Err(TilePayloadError::BadMagic));
        let mut v = good.clone();
        v[4] = 2;
        assert_eq!(
            decode_tile_payload(&v),
            Err(TilePayloadError::UnsupportedVersion(2))
        );
        assert_eq!(
            decode_tile_payload(&good[..good.len() - 4]),
            Err(TilePayloadError::Truncated)
        );
        assert_eq!(
            encode_tile_payload(&[f32::NAN; 4], 2, Quant::Auto, false),
            Err(TilePayloadError::NonFinite)
        );
    }
}
