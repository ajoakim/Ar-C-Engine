// Luminance histogram (Phase 27, GRADE-02): one invocation per cell of a fixed sampling grid puts
// the log2 luminance of its pixel into one of 64 bins (workgroup-local counts merged with 64
// global atomics). CPU twin: `engine_render::build_histogram` (the same integer sampling grid,
// the same bin arithmetic).

struct P {
  grid: vec4<u32>,   // gx, gy, width, height
  range: vec4<f32>,  // min ev, max ev, black luminance, sample count
  pct: vec4<f32>,    // low percentile, high percentile, minimum lit fraction
};
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var src: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> bins: array<atomic<u32>, 64>;
var<workgroup> local: array<atomic<u32>, 64>;

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) gid: vec3<u32>, @builtin(local_invocation_index) li: u32) {
  if (li < 64u) {
    atomicStore(&local[li], 0u);
  }
  workgroupBarrier();
  if (gid.x < p.grid.x && gid.y < p.grid.y) {
    let px = vec2<u32>(((gid.x * 2u + 1u) * p.grid.z) / (p.grid.x * 2u), ((gid.y * 2u + 1u) * p.grid.w) / (p.grid.y * 2u));
    let c = textureLoad(src, vec2<i32>(px), 0).rgb;
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    if (l > p.range.z) {
      let t = (log2(max(l, 1.0e-10)) - p.range.x) / (p.range.y - p.range.x);
      let b = u32(clamp(floor(t * 64.0), 0.0, 63.0));
      atomicAdd(&local[b], 1u);
    }
  }
  workgroupBarrier();
  if (li < 64u) {
    atomicAdd(&bins[li], atomicLoad(&local[li]));
  }
}
