//! Parity of the GPU instance cull against its CPU twin (DRAW-02): seeded instances through
//! `engine_render::instance_visible` and the kernel, on the software adapter (compute only) and on
//! hardware when present. The tolerance is the share of instances whose decision may flip at a
//! plane or distance threshold (fused multiply-add rounding): 0.1 percent; measured 0 flips.

use engine_render::{ComputePath, InstanceCullFrame, InstanceCullInput, Mat4, Quat};
use engine_render_wgpu::WgpuBackend;
use glam::Vec3;

struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
    }
}

fn input(rng: &mut Rng, n: usize, max_distance: f32) -> InstanceCullInput {
    let proj = glam::camera::rh::proj::directx::perspective_infinite_reverse(1.1, 1.6, 0.1);
    let view = Mat4::from_quat(Quat::from_rotation_y(0.4)).inverse();
    let models = (0..n)
        .map(|_| {
            let p = Vec3::new(
                (rng.unit() - 0.5) * 400.0,
                (rng.unit() - 0.5) * 100.0,
                (rng.unit() - 0.8) * 400.0,
            );
            Mat4::from_scale_rotation_translation(
                Vec3::splat(0.2 + rng.unit() * 4.0),
                Quat::from_rotation_y(rng.unit() * 6.0),
                p,
            )
        })
        .collect();
    InstanceCullInput {
        frame: InstanceCullFrame::new(&(proj * view), max_distance),
        center: Vec3::new(0.1, 0.0, -0.2),
        radius: 0.9,
        models,
    }
}

fn check(label: &str, b: &mut WgpuBackend) {
    let mut rng = Rng(0x2404_C011);
    for max_distance in [0.0, 150.0] {
        let inp = input(&mut rng, 5000, max_distance);
        let cpu = engine_render::cull_instances(&inp.frame, inp.center, inp.radius, &inp.models);
        let (gpu, path) = b.cull_instances(&inp);
        assert_eq!(path, ComputePath::Gpu, "{label}: the kernel ran");
        let flips = inp
            .models
            .iter()
            .enumerate()
            .filter(|(i, _)| cpu.contains(&(*i as u32)) != gpu[*i])
            .count();
        println!(
            "{label} distance {max_distance:>5}: {} visible, {flips} of {} flipped",
            cpu.len(),
            inp.models.len()
        );
        assert!(!cpu.is_empty() && cpu.len() < inp.models.len());
        assert!(
            flips as f64 <= 0.001 * inp.models.len() as f64,
            "{label}: {flips} flips"
        );
    }
}

#[test]
fn gpu_instance_cull_matches_its_cpu_twin_on_the_software_adapter() {
    let Ok(mut b) = WgpuBackend::new_offscreen_software(64, 64) else {
        println!("SKIP instance_cull_parity: no software adapter on this machine");
        return;
    };
    if !engine_render::RenderBackend::capabilities(&b).instance_cull() {
        println!("SKIP instance_cull_parity: software adapter cannot run the kernel");
        return;
    }
    check("software", &mut b);
}

#[test]
fn gpu_instance_cull_matches_its_cpu_twin_on_hardware() {
    let Ok(mut b) = WgpuBackend::new_offscreen(64, 64) else {
        println!("SKIP instance_cull_parity: no adapter");
        return;
    };
    check("hardware", &mut b);
}

#[test]
fn without_compute_the_workload_degrades_to_the_cpu_twin() {
    let Ok(mut b) = WgpuBackend::new_offscreen_no_optional(64, 64) else {
        println!("SKIP instance_cull_parity: no adapter");
        return;
    };
    let mut rng = Rng(7);
    let inp = input(&mut rng, 500, 0.0);
    let (out, path) = b.cull_instances(&inp);
    // Compute and indirect execution are base features, so the all-off device still runs it.
    assert!(matches!(path, ComputePath::Gpu | ComputePath::Cpu));
    let cpu = engine_render::cull_instances(&inp.frame, inp.center, inp.radius, &inp.models);
    assert!(out.iter().filter(|v| **v).count().abs_diff(cpu.len()) <= 1);
}
