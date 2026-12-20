//! Atmosphere description and the CPU reference of its precomputed tables (no GPU types).
//!
//! The model is the single-plus-multiple scattering atmosphere of Bruneton and Neyret,
//! "Precomputed Atmospheric Scattering" (2008), with the parameterisation and the
//! multiple-scattering approximation of Hillaire, "A Scalable and Production Ready Sky and
//! Atmosphere Rendering Technique" (2020): Rayleigh and Mie scattering with exponential density
//! profiles, ozone absorption with a tent profile, a transmittance table over (height, view
//! zenith) and a small multiple-scattering table over (height, sun zenith). The GPU builds the
//! tables from the same formulas (`shaders/atmosphere.wgsl`); this module is the reference the
//! tests check them against.
//!
//! Lengths in [`AtmosphereSettings`] are metres and coefficients are per metre; the reference
//! functions below work in kilometres like the shader (f32 keeps full precision at planet scale
//! that way).

use std::sync::Arc;

use crate::error::RenderError;

/// Number of table texels (width, height) of the transmittance table.
pub const TRANSMITTANCE_SIZE: (u32, u32) = (256, 64);
/// Number of table texels of the multiple-scattering table.
pub const MULTISCATTER_SIZE: (u32, u32) = (32, 32);

/// Cloud march quality: the base number of steps per ray segment (grazing rays get more).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CloudQuality {
    /// 8 steps.
    Low,
    /// 14 steps.
    #[default]
    Medium,
    /// 24 steps.
    High,
}

impl CloudQuality {
    /// Base steps per ray segment.
    pub fn steps(self) -> f32 {
        match self {
            Self::Low => 8.0,
            Self::Medium => 14.0,
            Self::High => 24.0,
        }
    }
}

/// A real or authored cloud cover map: equirectangular (longitude from -180 to 180 left to
/// right, latitude from 90 to -90 top to bottom), one byte of cover per texel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CloudMap {
    /// Width in texels.
    pub width: u32,
    /// Height in texels.
    pub height: u32,
    /// `width * height` cover bytes (0 clear, 255 overcast), row 0 at the north pole.
    pub data: Vec<u8>,
}

impl CloudMap {
    /// Check the dimensions match the data and are in a sane range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = (16..=8192).contains(&self.width)
            && (8..=4096).contains(&self.height)
            && self.data.len() == self.width as usize * self.height as usize;
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("cloud map size out of range"))
        }
    }
}

/// A global cloud layer in the atmosphere (plan 15-04): a shell between `base_m` and `top_m`
/// above the ground, cover from a map (procedural on the GPU unless `map` is given), shaded per
/// pixel and casting shadows on the surface.
#[derive(Debug, Clone, PartialEq)]
pub struct CloudSettings {
    /// Height of the layer's base above the ground in metres.
    pub base_m: f32,
    /// Height of the layer's top above the ground in metres.
    pub top_m: f32,
    /// Multiplier on the map's cover (1 keeps it).
    pub coverage: f32,
    /// Extinction at full density per kilometre.
    pub extinction_per_km: f32,
    /// Brightness multiplier of the cloud shading (multiple scattering energy not modelled by
    /// the octave approximation).
    pub gain: f32,
    /// March quality.
    pub quality: CloudQuality,
    /// Animation time in seconds; the cover drifts about the polar axis with it.
    pub time_s: f32,
    /// Drift of the layer in radians per second about the polar axis.
    pub drift_rad_per_s: f32,
    /// Uploaded cover map; `None` generates one procedurally.
    pub map: Option<Arc<CloudMap>>,
    /// Tilt of the cover map's polar axis away from the world's +Y, in radians. A ground scene
    /// puts the planet centre straight below the camera, so the point overhead is the map's pole
    /// where an equirectangular map degenerates (every longitude collapses into one texel and the
    /// sky above holds a single value, in practice no cloud at all). A tilt moves the overhead
    /// point to latitude 90 degrees minus the tilt. 0 keeps the map as it is.
    pub map_tilt_rad: f32,
    /// Shape the layer as discrete cumulus (v1.23, ADR-0132): crisp edged towers whose height
    /// grows with the cover, instead of the planet map's soft sheets.
    pub cumulus: bool,
    /// Strength (0 off, up to 1) of a second, higher deck of patchy altocumulus at 6.2 km that
    /// drifts faster than the lower layer (v1.27, ADR-0140): a camera that moves sees the two decks
    /// slide over each other. One thin slab, so it costs one sample per ray.
    pub upper_deck: f32,
    /// Side in kilometres of the window, centred on the camera and seen along the sun, over which
    /// the cloud layer's shadow is computed once per frame and read by the forward lit shader
    /// (v1.29, ADR-0142); 0 turns ground cloud shadows off (the default).
    pub ground_shadow_km: f32,
}

impl CloudSettings {
    /// Earth-like cumulus and stratus layer: 1 to 6.5 km (low and mid cloud) with a thin cirrus slab at 9.5 km.
    pub fn earth_like() -> Self {
        Self {
            base_m: 1_000.0,
            top_m: 6_500.0,
            coverage: 1.0,
            extinction_per_km: 2.4,
            gain: 3.2,
            quality: CloudQuality::Medium,
            time_s: 0.0,
            drift_rad_per_s: 2.0e-6,
            map: None,
            map_tilt_rad: 0.0,
            cumulus: false,
            upper_deck: 0.0,
            ground_shadow_km: 0.0,
        }
    }

    /// Check every value is finite and in range.
    pub fn validate(&self) -> Result<(), RenderError> {
        let ok = self.base_m.is_finite()
            && self.top_m.is_finite()
            && self.base_m >= 0.0
            && self.top_m > self.base_m + 100.0
            && self.coverage.is_finite()
            && (0.0..=2.0).contains(&self.coverage)
            && self.extinction_per_km.is_finite()
            && (0.1..=500.0).contains(&self.extinction_per_km)
            && self.gain.is_finite()
            && (0.0..=16.0).contains(&self.gain)
            && self.time_s.is_finite()
            && self.drift_rad_per_s.is_finite()
            && self.map_tilt_rad.is_finite()
            && self.upper_deck.is_finite()
            && (0.0..=1.0).contains(&self.upper_deck)
            && self.ground_shadow_km.is_finite()
            && (0.0..=50.0).contains(&self.ground_shadow_km)
            && self.map.as_ref().is_none_or(|m| m.validate().is_ok());
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("cloud setting out of range"))
        }
    }
}

/// CPU twin of `cumulus_density` in `cloud_shape.wgsl`: the density in `[0, 1]` of a cumulus cloud
/// from the map's `cover`, the height fraction `hf` in the layer, an erosion noise `ef` and a
/// billow noise `bn` (both in `[0, 1]`).
#[must_use]
pub fn cumulus_density(cover: f32, hf: f32, ef: f32, bn: f32) -> f32 {
    let s = cover * (0.55 + 0.9 * bn);
    let rise = 0.12 + 0.62 * hf;
    let bite = (0.5 - ef) * 0.36 * (0.25 + hf);
    let x = ((s - rise + bite) / 0.14).clamp(0.0, 1.0);
    let base = (hf / 0.05).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x) * (base * base * (3.0 - 2.0 * base))
}

/// CPU twin of `alto_density` in `cloud_shape.wgsl`: the density in `[0, 1]` of the upper deck of
/// patchy altocumulus from the map's `cover`, an erosion noise `en` and a billow noise `bn` (both in
/// `[0, 1]`): rounded puffs with clear sky between them where the cover is thin.
#[must_use]
pub fn alto_density(cover: f32, en: f32, bn: f32) -> f32 {
    let s = cover * (0.6 + 0.8 * bn) + (en - 0.5) * 0.3;
    let x = ((s - 0.45) / 0.2).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// CPU twin of `cumulus_shear` in `cloud_shape.wgsl`: the factor on the layer's drift at height
/// fraction `hf` (1 at the base, 1.4 from 0.7 of the way up).
#[must_use]
pub fn cumulus_shear(hf: f32) -> f32 {
    let k = (hf / 0.7).clamp(0.0, 1.0);
    1.0 + 0.4 * k * k * (3.0 - 2.0 * k)
}

/// Texels along one side of the ground cloud shadow mask.
pub const CLOUD_SHADOW_RES: u32 = 256;
/// Share of the sun that still reaches the ground under the thickest cloud (forward-scattered
/// light fills in: a cloud shadow is never black).
pub const CLOUD_SHADOW_FLOOR: f32 = 0.12;

/// The two unit vectors that span the plane across the sun's rays, for the ground cloud shadow
/// mask (v1.29, ADR-0142): `sun` is the unit vector towards the sun in the camera-relative world
/// frame. The mask is an orthographic view along the sun, so a point's mask coordinates do not
/// depend on its height. `e1` runs horizontally.
#[must_use]
pub fn cloud_shadow_basis(sun: [f32; 3]) -> ([f32; 3], [f32; 3]) {
    // Horizontal axis across the sun's azimuth; straight overhead has no azimuth, take +x.
    let (mut x, mut z) = (-sun[2], sun[0]);
    let l = (x * x + z * z).sqrt();
    if l < 1.0e-4 {
        (x, z) = (1.0, 0.0);
    } else {
        (x, z) = (x / l, z / l);
    }
    let e1 = [x, 0.0, z];
    let e2 = [
        sun[1] * e1[2] - sun[2] * e1[1],
        sun[2] * e1[0] - sun[0] * e1[2],
        sun[0] * e1[1] - sun[1] * e1[0],
    ];
    (e1, e2)
}

/// CPU twin of `cloud_shadow_uv` in `cloud_shadow.wgsl`: where the camera-relative point `rel`
/// falls in the mask (`0..1` inside the window), `inv_extent` the reciprocal of the window side in
/// metres.
#[must_use]
pub fn cloud_shadow_uv(rel: [f32; 3], e1: [f32; 3], e2: [f32; 3], inv_extent: f32) -> [f32; 2] {
    let d = |a: [f32; 3]| rel[0] * a[0] + rel[1] * a[1] + rel[2] * a[2];
    [d(e1) * inv_extent + 0.5, d(e2) * inv_extent + 0.5]
}

/// CPU twin of `cloud_shadow_edge` in `cloud_shadow.wgsl`: 1 inside the window, falling to 0 over
/// its outer fifth, so the shadow fades out instead of ending at a line.
#[must_use]
pub fn cloud_shadow_edge(uv: [f32; 2]) -> f32 {
    let d = ((uv[0] - 0.5).abs().max((uv[1] - 0.5).abs())) * 2.0;
    let t = ((d - 0.8) / 0.2).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// CPU twin of `cloud_shadow_transmit` in `cloud_shadow.wgsl`: the share of the sun that gets
/// through a cloud column of optical depth `tau`.
#[must_use]
pub fn cloud_shadow_transmit(tau: f32) -> f32 {
    CLOUD_SHADOW_FLOOR + (1.0 - CLOUD_SHADOW_FLOOR) * (-0.5 * tau).exp()
}

/// Share of the ambient light kept in full cloud shadow (v1.30): the shadowed sky is a little
/// darker too, as the cloud over the valley takes part of the skylight.
pub const CLOUD_SHADOW_AMBIENT_DIM: f32 = 0.3;

/// CPU twin of `cloud_shadow_ambient` in `cloud_shadow.wgsl`: the factor on the ambient term where
/// the sun's share is `s` (1 in the open, exactly 1 for a scene without cloud shadows).
#[must_use]
pub fn cloud_shadow_ambient(s: f32) -> f32 {
    1.0 - CLOUD_SHADOW_AMBIENT_DIM * (1.0 - s)
}

/// A planet atmosphere and where the sun and the planet are for one frame.
#[derive(Debug, Clone, PartialEq)]
pub struct AtmosphereSettings {
    /// Ground (sea level) radius in metres.
    pub planet_radius_m: f32,
    /// Height of the top of the atmosphere above the ground in metres.
    pub atmosphere_height_m: f32,
    /// Rayleigh scattering coefficient per metre (rgb).
    pub rayleigh_scattering: [f32; 3],
    /// Rayleigh density scale height in metres.
    pub rayleigh_scale_height_m: f32,
    /// Mie scattering coefficient per metre.
    pub mie_scattering: f32,
    /// Mie absorption coefficient per metre.
    pub mie_absorption: f32,
    /// Mie density scale height in metres.
    pub mie_scale_height_m: f32,
    /// Mie phase asymmetry (Cornette-Shanks).
    pub mie_g: f32,
    /// Ozone absorption coefficient per metre (rgb) at the density peak.
    pub ozone_absorption: [f32; 3],
    /// Height of the ozone density peak in metres.
    pub ozone_center_m: f32,
    /// Half width of the ozone tent profile in metres.
    pub ozone_half_width_m: f32,
    /// Albedo of the ground seen by the multiple-scattering table.
    pub ground_albedo: [f32; 3],
    /// Unit vector towards the sun in the camera-relative world frame.
    pub sun_direction: [f32; 3],
    /// Solar irradiance in the scene-referred units of the frame (a white Lambertian surface
    /// facing the sun reads `sun_irradiance / pi`).
    pub sun_irradiance: f32,
    /// Angular radius of the sun disc in radians (about 0.00465 for the real sun).
    pub sun_angular_radius: f32,
    /// Planet centre relative to the camera in the camera-relative world frame (metres); the app
    /// refreshes it every frame.
    pub planet_center: [f32; 3],
    /// Wind speed over the sea in metres per second; sets the width of the sun glint (Cox and
    /// Munk slope variance `0.003 + 0.00512 W`).
    pub ocean_wind_mps: f32,
    /// Cloud layer (plan 15-04); `None` draws a clear sky.
    pub clouds: Option<CloudSettings>,
    /// The moon as a sky-layer disc (ADR-0027); `None` draws none.
    pub moon: Option<MoonSettings>,
    /// Greenwich sidereal angle in radians: the star field turns with it, so the stars agree with
    /// the sun and the moon over time. 0 keeps the stars fixed in world axes.
    pub sidereal_angle: f32,
    /// Multiplier on the camera-to-surface distance of scene geometry when the aerial perspective
    /// is applied (1 = physical). A stylisation for scenes a few hundred metres across; the sky
    /// itself is never scaled.
    pub aerial_distance_scale: f32,
    /// Factor on the light scattered into the view between the camera and scene geometry (1 =
    /// physical). A scene that brightens its sky by raising `sun_irradiance` for looks sets this to
    /// the reciprocal so the haze over the land stays physical while the sky and clouds keep the
    /// boost; the planetary renderer leaves it at 1.
    pub aerial_inscatter_gain: f32,
    /// Build the transmittance and multiple-scattering tables with compute kernels when the
    /// device supports them (ADR-0042); the fragment-built tables are used otherwise.
    pub compute_tables: bool,
}

/// The moon for one frame: a disc at infinity (the parallax across the camera positions of one
/// frame is nil), lit by the sun, with a faint moonlight on the night side of the planet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MoonSettings {
    /// Unit vector towards the moon centre from the camera, in the camera-relative world frame.
    pub direction: [f32; 3],
    /// Angular radius of the disc in radians (about 0.0045 for the real moon).
    pub angular_radius: f32,
    /// Mean albedo of the surface (about 0.12 for the real moon).
    pub albedo: f32,
    /// Strength of the moonlight added to the night-side ambient of lit surfaces (scene units,
    /// 0 for none); the caller scales it by the illuminated fraction.
    pub moonlight: f32,
}

impl AtmosphereSettings {
    /// Earth-like atmosphere: the coefficients of Hillaire (2020) table 1 (Rayleigh
    /// 5.802, 13.558, 33.1 per megametre, Mie 3.996 scattering and 4.4 absorption, ozone 0.65,
    /// 1.881, 0.085), scale heights 8 km and 1.2 km, ground 6371 km, atmosphere 100 km.
    pub fn earth_like() -> Self {
        Self {
            planet_radius_m: 6_371_000.0,
            atmosphere_height_m: 100_000.0,
            rayleigh_scattering: [5.802e-6, 13.558e-6, 33.1e-6],
            rayleigh_scale_height_m: 8_000.0,
            mie_scattering: 3.996e-6,
            mie_absorption: 4.4e-6,
            mie_scale_height_m: 1_200.0,
            mie_g: 0.8,
            ozone_absorption: [0.650e-6, 1.881e-6, 0.085e-6],
            ozone_center_m: 25_000.0,
            ozone_half_width_m: 15_000.0,
            ground_albedo: [0.3, 0.3, 0.3],
            sun_direction: [0.0, 1.0, 0.0],
            sun_irradiance: std::f32::consts::PI,
            sun_angular_radius: 0.004_65,
            planet_center: [0.0, -6_371_000.0, 0.0],
            ocean_wind_mps: 3.0,
            clouds: None,
            moon: None,
            sidereal_angle: 0.0,
            aerial_distance_scale: 1.0,
            aerial_inscatter_gain: 1.0,
            compute_tables: false,
        }
    }

    /// Check every value is finite and physically sensible.
    pub fn validate(&self) -> Result<(), RenderError> {
        let pos = |v: f32| v.is_finite() && v > 0.0;
        let nonneg = |v: f32| v.is_finite() && v >= 0.0;
        let ok = pos(self.planet_radius_m)
            && pos(self.atmosphere_height_m)
            && self.atmosphere_height_m < self.planet_radius_m
            && self.rayleigh_scattering.iter().all(|v| nonneg(*v))
            && pos(self.rayleigh_scale_height_m)
            && nonneg(self.mie_scattering)
            && nonneg(self.mie_absorption)
            && pos(self.mie_scale_height_m)
            && self.mie_g.is_finite()
            && self.mie_g.abs() < 1.0
            && self.ozone_absorption.iter().all(|v| nonneg(*v))
            && nonneg(self.ozone_center_m)
            && pos(self.ozone_half_width_m)
            && self.ground_albedo.iter().all(|v| (0.0..=1.0).contains(v))
            && self.sun_direction.iter().all(|v| v.is_finite())
            && self.sun_direction.iter().map(|v| v * v).sum::<f32>() > 0.5
            && nonneg(self.sun_irradiance)
            && self.sun_irradiance <= 1.0e3
            && pos(self.sun_angular_radius)
            && self.sun_angular_radius < 0.2
            && self.planet_center.iter().all(|v| v.is_finite())
            && nonneg(self.ocean_wind_mps)
            && self.ocean_wind_mps <= 60.0
            && self.sidereal_angle.is_finite()
            && self.aerial_distance_scale.is_finite()
            && (0.0..=1.0e4).contains(&self.aerial_distance_scale)
            && self.aerial_inscatter_gain.is_finite()
            && (0.0..=1.0e4).contains(&self.aerial_inscatter_gain)
            && self.moon.is_none_or(|m| {
                m.direction.iter().all(|v| v.is_finite())
                    && (m.direction.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 0.01
                    && m.angular_radius > 0.0
                    && m.angular_radius < 0.2
                    && (0.0..=1.0).contains(&m.albedo)
                    && m.moonlight.is_finite()
                    && (0.0..=1.0).contains(&m.moonlight)
            })
            && self.clouds.as_ref().is_none_or(|c| c.validate().is_ok());
        if ok {
            Ok(())
        } else {
            Err(RenderError::InvalidLight("atmosphere setting out of range"))
        }
    }

    /// The part of the settings the precomputed tables depend on (everything except the
    /// per-frame sun and planet placement); the backend rebuilds the tables when it changes.
    pub fn table_key(&self) -> Vec<f32> {
        let mut k = vec![
            self.planet_radius_m,
            self.atmosphere_height_m,
            self.rayleigh_scale_height_m,
            self.mie_scattering,
            self.mie_absorption,
            self.mie_scale_height_m,
            self.ozone_center_m,
            self.ozone_half_width_m,
        ];
        k.extend_from_slice(&self.rayleigh_scattering);
        k.extend_from_slice(&self.ozone_absorption);
        k.extend_from_slice(&self.ground_albedo);
        k.push(f32::from(u8::from(self.compute_tables)));
        k
    }
}

/// Extinction (rgb, per km), Rayleigh scattering (rgb, per km) and Mie scattering (per km) at
/// `h_km` above the ground (reference of the shader's `sample_medium`).
pub fn medium(a: &AtmosphereSettings, h_km: f32) -> ([f32; 3], [f32; 3], f32) {
    let h = h_km.max(0.0);
    let dr = (-h * 1000.0 / a.rayleigh_scale_height_m).exp();
    let dm = (-h * 1000.0 / a.mie_scale_height_m).exp();
    let doz = (1.0 - (h * 1000.0 - a.ozone_center_m).abs() / a.ozone_half_width_m).max(0.0);
    let sr = a.rayleigh_scattering.map(|v| v * 1000.0 * dr);
    let sm = a.mie_scattering * 1000.0 * dm;
    let am = a.mie_absorption * 1000.0 * dm;
    let ext = [
        sr[0] + sm + am + a.ozone_absorption[0] * 1000.0 * doz,
        sr[1] + sm + am + a.ozone_absorption[1] * 1000.0 * doz,
        sr[2] + sm + am + a.ozone_absorption[2] * 1000.0 * doz,
    ];
    (ext, sr, sm)
}

/// Distance in km from height `r` (km from the planet centre) along a ray with zenith cosine
/// `mu` to the top of the atmosphere (`top` km from the centre).
pub fn distance_to_top(r: f32, mu: f32, top: f32) -> f32 {
    let disc = r * r * mu * mu - r * r + top * top;
    (-r * mu + disc.max(0.0).sqrt()).max(0.0)
}

/// Transmittance (rgb) from radius `r` km along zenith cosine `mu` to the top of the atmosphere,
/// by midpoint integration with `steps` samples (reference of the shader's table).
pub fn transmittance_to_top(a: &AtmosphereSettings, r: f32, mu: f32, steps: u32) -> [f32; 3] {
    let bot = a.planet_radius_m / 1000.0;
    let top = bot + a.atmosphere_height_m / 1000.0;
    let d = distance_to_top(r, mu, top);
    let ds = d / steps as f32;
    let mut tau = [0.0f32; 3];
    for i in 0..steps {
        let t = (i as f32 + 0.5) * ds;
        let ri = (t * t + 2.0 * r * mu * t + r * r).max(0.0).sqrt();
        let (ext, _, _) = medium(a, ri - bot);
        for k in 0..3 {
            tau[k] += ext[k] * ds;
        }
    }
    tau.map(|v| (-v).exp())
}

/// Transmittance table coordinates `(x_mu, x_r)` in `[0, 1]` for a radius and zenith cosine
/// (Bruneton and Neyret 2008 section 4, as used by Hillaire 2020).
pub fn transmittance_uv(bot: f32, top: f32, r: f32, mu: f32) -> (f32, f32) {
    let h = (top * top - bot * bot).sqrt();
    let rho = (r * r - bot * bot).max(0.0).sqrt();
    let d = distance_to_top(r, mu, top);
    let d_min = top - r;
    let d_max = rho + h;
    (
        ((d - d_min) / (d_max - d_min)).clamp(0.0, 1.0),
        (rho / h).clamp(0.0, 1.0),
    )
}

/// Inverse of [`transmittance_uv`]: `(r, mu)` for table coordinates.
pub fn transmittance_params(bot: f32, top: f32, x_mu: f32, x_r: f32) -> (f32, f32) {
    let h = (top * top - bot * bot).sqrt();
    let rho = h * x_r;
    let r = (rho * rho + bot * bot).sqrt();
    let d_min = top - r;
    let d_max = rho + h;
    let d = d_min + x_mu * (d_max - d_min);
    let mu = if d <= 0.0 {
        1.0
    } else {
        ((h * h - rho * rho - d * d) / (2.0 * r * d)).clamp(-1.0, 1.0)
    };
    (r, mu)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn earth() -> AtmosphereSettings {
        AtmosphereSettings::earth_like()
    }

    #[test]
    fn cloud_settings_validate_and_map_sizes_are_checked() {
        let mut a = earth();
        a.clouds = Some(CloudSettings::earth_like());
        assert!(a.validate().is_ok());
        let mut c = CloudSettings::earth_like();
        c.top_m = c.base_m;
        a.clouds = Some(c);
        assert!(a.validate().is_err());
        let mut c = CloudSettings::earth_like();
        c.coverage = f32::NAN;
        assert!(c.validate().is_err());
        let ok = CloudMap {
            width: 16,
            height: 8,
            data: vec![0; 128],
        };
        assert!(ok.validate().is_ok());
        let bad = CloudMap {
            width: 16,
            height: 8,
            data: vec![0; 127],
        };
        assert!(bad.validate().is_err());
        assert!(CloudQuality::Low.steps() < CloudQuality::Medium.steps());
        assert!(CloudQuality::Medium.steps() < CloudQuality::High.steps());
    }

    #[test]
    fn earth_settings_validate_and_garbage_does_not() {
        assert!(earth().validate().is_ok());
        let mut a = earth();
        a.mie_g = 1.0;
        assert!(a.validate().is_err());
        a = earth();
        a.atmosphere_height_m = f32::NAN;
        assert!(a.validate().is_err());
        a = earth();
        a.sun_direction = [0.0; 3];
        assert!(a.validate().is_err());
        a = earth();
        a.ground_albedo = [2.0, 0.0, 0.0];
        assert!(a.validate().is_err());
    }

    #[test]
    fn table_key_ignores_the_per_frame_placement() {
        let a = earth();
        let mut b = earth();
        b.sun_direction = [1.0, 0.0, 0.0];
        b.planet_center = [1.0, 2.0, 3.0];
        b.sun_irradiance = 2.0;
        assert_eq!(a.table_key(), b.table_key());
        b.rayleigh_scattering[0] *= 2.0;
        assert_ne!(a.table_key(), b.table_key());
    }

    #[test]
    fn medium_decays_with_height_and_ozone_peaks_at_its_centre() {
        let a = earth();
        let mut last = f32::INFINITY;
        for h in [0.0, 1.0, 5.0, 10.0, 30.0, 60.0, 100.0] {
            let (ext, sr, sm) = medium(&a, h);
            let total = sr[0] + sm;
            assert!(ext.iter().all(|v| v.is_finite() && *v > 0.0), "{h}");
            assert!(total <= last + 1e-9, "{h}");
            last = total;
        }
        // Sea-level Rayleigh blue coefficient per km (Hillaire 2020: 33.1 per Mm).
        let (_, sr, _) = medium(&a, 0.0);
        assert!((sr[2] - 0.0331).abs() < 1e-6);
        // Ozone absorption of the red channel is largest at its centre.
        let (e_c, _, _) = medium(&a, 25.0);
        let (e_lo, _, _) = medium(&a, 5.0);
        let (e_hi, _, _) = medium(&a, 50.0);
        let oz = |e: [f32; 3], h: f32| {
            let (_, sr, sm) = medium(&a, h);
            e[0] - sr[0] - sm - a.mie_absorption * 1000.0 * (-h * 1000.0 / 1200.0).exp()
        };
        assert!(oz(e_c, 25.0) > oz(e_lo, 5.0) && oz(e_c, 25.0) > oz(e_hi, 50.0));
    }

    #[test]
    fn the_in_scatter_gain_defaults_to_one_and_must_be_sane() {
        let mut a = earth();
        assert_eq!(a.aerial_inscatter_gain, 1.0);
        a.aerial_inscatter_gain = 0.5;
        assert!(a.validate().is_ok());
        a.aerial_inscatter_gain = -0.1;
        assert!(a.validate().is_err());
        a.aerial_inscatter_gain = f32::NAN;
        assert!(a.validate().is_err());
    }

    #[test]
    fn transmittance_is_in_unit_interval_and_monotone_in_path_length() {
        let a = earth();
        let bot = a.planet_radius_m / 1000.0;
        let top = bot + a.atmosphere_height_m / 1000.0;
        // Looking up from the ground: more slant (lower mu) means a longer path and less light.
        let mut last = [1.0f32; 3];
        for i in 0..=20 {
            let mu = 1.0 - i as f32 * 0.0475; // 1.0 down to 0.05
            let t = transmittance_to_top(&a, bot, mu, 200);
            for k in 0..3 {
                assert!(t[k] > 0.0 && t[k] <= 1.0 && t[k].is_finite(), "{mu}");
                assert!(t[k] <= last[k] + 1e-6, "not monotone at mu {mu}");
            }
            last = t;
        }
        // Blue is scattered out more than red.
        let t = transmittance_to_top(&a, bot, 0.3, 200);
        assert!(t[0] > t[1] && t[1] > t[2], "{t:?}");
        // From the top of the atmosphere looking out: nothing in the way.
        assert_eq!(transmittance_to_top(&a, top, 1.0, 50), [1.0; 3]);
        // The zenith column of Earth is mostly transparent (about 0.9 in red, 0.55..0.8 blue
        // with the ozone and Mie terms of the table).
        let z = transmittance_to_top(&a, bot, 1.0, 400);
        assert!(
            z[0] > 0.85 && z[0] < 0.99 && z[2] > 0.5 && z[2] < 0.9,
            "{z:?}"
        );
    }

    #[test]
    fn transmittance_decreases_when_a_ray_starts_lower() {
        let a = earth();
        let bot = a.planet_radius_m / 1000.0;
        let mut last = [0.0f32; 3];
        for h in [60.0, 30.0, 15.0, 5.0, 0.0] {
            let t = transmittance_to_top(&a, bot + h, 0.5, 200);
            // Lower start = longer, denser path = smaller transmittance, so walk upward and
            // expect the values to be reversed: collect and compare after the loop.
            if h < 60.0 {
                for k in 0..3 {
                    assert!(t[k] <= last[k] + 1e-6, "h {h}");
                }
            }
            last = t;
        }
    }

    #[test]
    fn table_parameterisation_round_trips() {
        let a = earth();
        let bot = a.planet_radius_m / 1000.0;
        let top = bot + a.atmosphere_height_m / 1000.0;
        for ir in 0..=10 {
            for im in 1..10 {
                let (x_mu, x_r) = (im as f32 / 10.0, ir as f32 / 10.0);
                let (r, mu) = transmittance_params(bot, top, x_mu, x_r);
                assert!(r >= bot - 1e-3 && r <= top + 1e-3, "{r}");
                assert!((-1.0..=1.0).contains(&mu));
                let (u2, v2) = transmittance_uv(bot, top, r, mu);
                assert!((u2 - x_mu).abs() < 2e-3, "{x_mu} {x_r} -> {u2}");
                assert!((v2 - x_r).abs() < 2e-3, "{x_mu} {x_r} -> {v2}");
            }
        }
    }

    #[test]
    fn distance_to_top_matches_the_pythagorean_cases() {
        // Straight up from radius r reaches the top after top - r.
        assert!((distance_to_top(6371.0, 1.0, 6471.0) - 100.0).abs() < 1e-3);
        // A horizontal ray from the ground (mu = 0) exits at sqrt(top^2 - r^2).
        let d = distance_to_top(6371.0, 0.0, 6471.0);
        assert!((d - (6471.0f32 * 6471.0 - 6371.0 * 6371.0).sqrt()).abs() < 1e-2);
    }

    #[test]
    fn the_ground_cloud_shadow_is_off_by_default_and_bounded() {
        let mut c = CloudSettings::earth_like();
        assert_eq!(c.ground_shadow_km, 0.0);
        assert!(c.validate().is_ok());
        c.ground_shadow_km = 6.0;
        assert!(c.validate().is_ok());
        for bad in [-1.0, 51.0, f32::NAN] {
            c.ground_shadow_km = bad;
            assert!(c.validate().is_err(), "{bad}");
        }
    }

    #[test]
    fn the_shadow_basis_is_orthonormal_across_the_sun_and_height_does_not_move_a_point() {
        for sun in [
            [0.6f32, 0.64, 0.48],
            [0.0, 1.0, 0.0],
            [-0.3, 0.05, 0.95],
            [0.0, -0.2, -0.98],
        ] {
            let n = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
            let sun = sun.map(|v| v / n);
            let (e1, e2) = cloud_shadow_basis(sun);
            let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            assert!((dot(e1, e1) - 1.0).abs() < 1e-5 && (dot(e2, e2) - 1.0).abs() < 1e-5);
            assert!(
                dot(e1, e2).abs() < 1e-5 && dot(e1, sun).abs() < 1e-5 && dot(e2, sun).abs() < 1e-5
            );
            // Sliding a point along the sun's ray keeps its mask coordinates.
            let p = [12.0, -3.0, 40.0];
            let q = [
                p[0] + sun[0] * 500.0,
                p[1] + sun[1] * 500.0,
                p[2] + sun[2] * 500.0,
            ];
            let (a, b) = (
                cloud_shadow_uv(p, e1, e2, 1e-3),
                cloud_shadow_uv(q, e1, e2, 1e-3),
            );
            assert!((a[0] - b[0]).abs() < 1e-5 && (a[1] - b[1]).abs() < 1e-5);
        }
    }

    #[test]
    fn the_shadow_window_fades_at_its_edge_and_a_cloud_never_blackens_the_ground() {
        assert_eq!(cloud_shadow_edge([0.5, 0.5]), 1.0);
        assert_eq!(cloud_shadow_edge([0.9, 0.5]), 1.0);
        assert_eq!(cloud_shadow_edge([1.0, 0.5]), 0.0);
        assert!(cloud_shadow_edge([0.95, 0.5]) > 0.0 && cloud_shadow_edge([0.95, 0.5]) < 1.0);
        assert!((cloud_shadow_transmit(0.0) - 1.0).abs() < 1e-6);
        assert!(cloud_shadow_transmit(40.0) >= CLOUD_SHADOW_FLOOR);
        assert!(cloud_shadow_transmit(1.0) > cloud_shadow_transmit(2.0));
        assert_eq!(cloud_shadow_ambient(1.0), 1.0);
        assert!((cloud_shadow_ambient(CLOUD_SHADOW_FLOOR) - 0.736).abs() < 1e-6);
        assert!(
            cloud_shadow_ambient(0.5) < 1.0
                && cloud_shadow_ambient(0.5) > cloud_shadow_ambient(0.2)
        );
    }
}
