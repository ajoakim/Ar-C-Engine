//! GPU-free description of a tile array: a stack of equally sized RGBA8 tiles that an application
//! or extension fills (uploaded, or synthesised by a compute program) and samples (Phase 31,
//! ADR-0046). The engine knows nothing about what the tiles hold.
//!
//! Tile convention: a tile is `size x size` texels, `size` a multiple of 64 (a texel row is then a
//! multiple of 256 bytes, which GPU buffer-to-texture copies need). Texel `i` sits at
//! `(i + 0.5) / size` like any texture; an application that wants neighbouring tiles to agree on a
//! shared edge puts texel centres on the tile border and samples with
//! [`edge_aligned_uv`]. Sampling is bilinear and clamps at the border.

use crate::GpuCapabilities;

/// Why a [`TileArrayDesc`] is unusable.
pub const TILE_SIZE_NOTE: &str = "tile size must be a non-zero multiple of 64";

/// Shape of a tile array.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TileArrayDesc {
    /// Texels per tile edge (a multiple of 64).
    pub size: u32,
    /// Number of tiles (layers).
    pub layers: u32,
}

impl TileArrayDesc {
    /// Bytes of one tile.
    #[must_use]
    pub fn layer_bytes(&self) -> usize {
        self.size as usize * self.size as usize * 4
    }

    /// Bytes of the whole array.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.layer_bytes() as u64 * u64::from(self.layers)
    }

    /// Checks the shape.
    ///
    /// # Errors
    /// Names the problem when the size or the layer count is not usable.
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.size == 0 || !self.size.is_multiple_of(64) {
            return Err(TILE_SIZE_NOTE);
        }
        if self.layers == 0 {
            return Err("a tile array needs at least one layer");
        }
        Ok(())
    }
}

/// Where a compute program writes the tiles it synthesises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TileOutput {
    /// Straight into the tile array as a write-only `Rgba8Unorm` storage texture.
    StorageTexture,
    /// Packed `u32` RGBA8 words in a storage buffer, copied into the array afterwards. Works on
    /// every adapter that can run compute.
    Buffer,
}

/// Picks the output of a synthesising kernel for the negotiated capabilities (COL-03): the
/// storage texture when the adapter supports writing `Rgba8Unorm` storage textures, else the
/// buffer. Both produce the same bytes.
#[must_use]
pub fn choose_tile_output(caps: &GpuCapabilities) -> TileOutput {
    if caps.compute && caps.storage_rgba8 {
        TileOutput::StorageTexture
    } else {
        TileOutput::Buffer
    }
}

/// The texture coordinate for position `t` in `[0, 1]` across an edge-aligned tile: `t = 0` is
/// the centre of the first texel and `t = 1` the centre of the last, so a tile's border texels
/// lie exactly on the border of the area it covers.
#[must_use]
pub fn edge_aligned_uv(t: f32, size: u32) -> f32 {
    (t * (size - 1) as f32 + 0.5) / size as f32
}

/// CPU tile array: the reference the GPU sampling path is tested against, and the fallback
/// storage when there is no GPU.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TileArray {
    desc: TileArrayDesc,
    data: Vec<u8>,
}

impl TileArray {
    /// A zeroed array.
    ///
    /// # Errors
    /// When the description does not validate.
    pub fn new(desc: TileArrayDesc) -> Result<Self, &'static str> {
        desc.validate()?;
        Ok(Self {
            desc,
            data: vec![0; desc.total_bytes() as usize],
        })
    }

    /// The shape.
    #[must_use]
    pub fn desc(&self) -> TileArrayDesc {
        self.desc
    }

    /// Replaces one layer.
    ///
    /// # Errors
    /// When the layer or the byte count is wrong.
    pub fn set_layer(&mut self, layer: u32, rgba8: &[u8]) -> Result<(), &'static str> {
        if layer >= self.desc.layers {
            return Err("layer out of range");
        }
        if rgba8.len() != self.desc.layer_bytes() {
            return Err("layer data has the wrong size");
        }
        let o = layer as usize * self.desc.layer_bytes();
        self.data[o..o + rgba8.len()].copy_from_slice(rgba8);
        Ok(())
    }

    /// One layer's bytes.
    #[must_use]
    pub fn layer(&self, layer: u32) -> &[u8] {
        let n = self.desc.layer_bytes();
        &self.data[layer as usize * n..(layer as usize + 1) * n]
    }

    /// Texel bytes (coordinates clamp to the tile).
    #[must_use]
    pub fn texel(&self, layer: u32, x: i64, y: i64) -> [u8; 4] {
        let s = i64::from(self.desc.size);
        let (x, y) = (x.clamp(0, s - 1) as usize, y.clamp(0, s - 1) as usize);
        let o = layer as usize * self.desc.layer_bytes() + (y * s as usize + x) * 4;
        [
            self.data[o],
            self.data[o + 1],
            self.data[o + 2],
            self.data[o + 3],
        ]
    }

    /// Bilinear sample at `(u, v)` in `[0, 1]` (texel centres at `(i + 0.5) / size`, clamped at
    /// the border), channels in `0..=255` units. The arithmetic order is that of
    /// `tile_array_sample.wgsl`.
    #[must_use]
    pub fn sample(&self, layer: u32, u: f32, v: f32) -> [f32; 4] {
        let s = self.desc.size as f32;
        let fx = u * s - 0.5;
        let fy = v * s - 0.5;
        let (x0f, y0f) = (fx.floor(), fy.floor());
        let (tx, ty) = (fx - x0f, fy - y0f);
        let (x0, y0) = (x0f as i64, y0f as i64);
        let t = [
            self.texel(layer, x0, y0),
            self.texel(layer, x0 + 1, y0),
            self.texel(layer, x0, y0 + 1),
            self.texel(layer, x0 + 1, y0 + 1),
        ];
        let mut out = [0f32; 4];
        for (c, o) in out.iter_mut().enumerate() {
            let a = f32::from(t[0][c]) + (f32::from(t[1][c]) - f32::from(t[0][c])) * tx;
            let b = f32::from(t[2][c]) + (f32::from(t[3][c]) - f32::from(t[2][c])) * tx;
            *o = a + (b - a) * ty;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn checker(size: u32) -> Vec<u8> {
        let mut v = Vec::new();
        for y in 0..size {
            for x in 0..size {
                let on = (x / 8 + y / 8) % 2 == 0;
                v.extend_from_slice(&[if on { 255 } else { 0 }, x as u8, y as u8, 255]);
            }
        }
        v
    }

    #[test]
    fn size_must_be_a_multiple_of_64() {
        assert!(
            TileArrayDesc {
                size: 48,
                layers: 1
            }
            .validate()
            .is_err()
        );
        assert!(
            TileArrayDesc {
                size: 64,
                layers: 0
            }
            .validate()
            .is_err()
        );
        assert!(
            TileArrayDesc {
                size: 64,
                layers: 2
            }
            .validate()
            .is_ok()
        );
    }

    #[test]
    fn output_choice_follows_the_capability_and_falls_back_to_the_buffer() {
        let mut c = GpuCapabilities::default();
        assert_eq!(choose_tile_output(&c), TileOutput::Buffer);
        c.storage_rgba8 = true;
        assert_eq!(
            choose_tile_output(&c),
            TileOutput::Buffer,
            "no compute, no texture output"
        );
        c.compute = true;
        assert_eq!(choose_tile_output(&c), TileOutput::StorageTexture);
        c.storage_rgba8 = false;
        assert_eq!(choose_tile_output(&c), TileOutput::Buffer);
    }

    #[test]
    fn sampling_at_a_texel_centre_returns_the_texel_and_edge_uv_hits_the_border_texels() {
        let d = TileArrayDesc {
            size: 64,
            layers: 2,
        };
        let mut a = TileArray::new(d).unwrap();
        a.set_layer(1, &checker(64)).unwrap();
        let s = a.sample(1, 10.5 / 64.0, 20.5 / 64.0);
        assert_eq!(s, [0.0, 10.0, 20.0, 255.0].map(|v| v));
        assert_eq!(
            a.sample(1, edge_aligned_uv(0.0, 64), edge_aligned_uv(1.0, 64))[1..3],
            [0.0, 63.0]
        );
        assert!(a.set_layer(2, &checker(64)).is_err());
        assert!(a.set_layer(0, &[0; 4]).is_err());
    }
}
