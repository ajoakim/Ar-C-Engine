// Histogram reduction (Phase 27, GRADE-02): the mean log2 luminance between two percentiles as a
// luminance, one invocation (64 bins). CPU twin: `engine_render::histogram_mean_luminance`.
// Result: x metered luminance, y 1 when enough of the frame was lit, z total count.

struct P {
  grid: vec4<u32>,
  range: vec4<f32>,
  pct: vec4<f32>,
};
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var<storage, read> bins: array<u32, 64>;
@group(0) @binding(2) var<storage, read_write> res: array<vec4<f32>, 1>;

@compute @workgroup_size(1)
fn main() {
  var total = 0.0;
  for (var i = 0u; i < 64u; i = i + 1u) {
    total = total + f32(bins[i]);
  }
  var out = vec4<f32>(0.0);
  if (total > 0.0 && total >= p.range.w * p.pct.z) {
    let lo = total * p.pct.x;
    let hi = total * p.pct.y;
    let step = (p.range.y - p.range.x) / 64.0;
    var acc = 0.0;
    var ws = 0.0;
    var es = 0.0;
    for (var i = 0u; i < 64u; i = i + 1u) {
      let c = f32(bins[i]);
      let a = acc;
      let b = acc + c;
      let w = max(min(b, hi) - max(a, lo), 0.0);
      ws = ws + w;
      es = es + w * (p.range.x + (f32(i) + 0.5) * step);
      acc = b;
    }
    if (ws > 0.0) {
      out = vec4<f32>(exp2(es / ws), 1.0, total, 0.0);
    }
  }
  res[0] = out;
}
