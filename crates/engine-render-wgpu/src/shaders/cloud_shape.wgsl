// Cumulus shaping (v1.23, ADR-0132): the density of a cumulus cloud from the map's cover, the
// height in the layer, an erosion noise and a billow noise (both in [0, 1]). Only + - * / so the
// CPU twin `engine_render::cumulus_density` follows it exactly. A cloud of strength `s` reaches
// as high as the rising threshold lets it: weak cover makes a flat puff with a flat base, strong
// cover a tower, and the erosion bites harder with height so the tops are cauliflower, not haze.
// Wind shear (v1.26, ADR-0138): the factor on the layer's drift at height fraction `hf`. The air
// near the base drifts at the layer's rate and the tops faster, so the towers lean downwind and
// the high billows slide over the low ones (parallax between the levels of one layer).
fn cumulus_shear(hf: f32) -> f32 {
  let k = clamp(hf / 0.7, 0.0, 1.0);
  return 1.0 + 0.4 * k * k * (3.0 - 2.0 * k);
}
// The upper deck (v1.27, ADR-0140): patchy altocumulus from the map's cover, an erosion noise and
// a billow noise; rounded puffs with clear sky between them. Only + - * / and clamp, so the CPU
// twin `engine_render::alto_density` follows it.
fn alto_density(cover: f32, en: f32, bn: f32) -> f32 {
  let s = cover * (0.6 + 0.8 * bn) + (en - 0.5) * 0.3;
  let x = clamp((s - 0.45) / 0.2, 0.0, 1.0);
  return x * x * (3.0 - 2.0 * x);
}
fn cumulus_density(cover: f32, hf: f32, ef: f32, bn: f32) -> f32 {
  let s = cover * (0.55 + 0.9 * bn);
  let rise = 0.12 + 0.62 * hf;
  let bite = (0.5 - ef) * 0.36 * (0.25 + hf);
  let x = clamp((s - rise + bite) / 0.14, 0.0, 1.0);
  let base = clamp(hf / 0.05, 0.0, 1.0);
  return x * x * (3.0 - 2.0 * x) * (base * base * (3.0 - 2.0 * base));
}
