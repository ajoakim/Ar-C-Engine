//! Prints every adapter's ray-tracing capabilities.
//! `cargo run --release -p engine-render-wgpu --features raytracing --example rt_probe`
fn main() {
    for r in engine_render_wgpu::rt::probe_adapters() {
        println!("{r:#?}");
    }
}
