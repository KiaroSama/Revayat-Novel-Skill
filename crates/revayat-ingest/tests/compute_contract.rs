use image::{Rgba, RgbaImage};
use revayat_ingest::compute::{composite_white, enable_gpu};

#[test]
fn unavailable_gpu_keeps_cpu_input_and_adapter_can_only_be_selected_once()
-> Result<(), Box<dyn std::error::Error>> {
    let samples = RgbaImage::from_fn(3, 2, |x, y| Rgba([25 * x as u8, 100, 190, 70 * y as u8]));
    let mut pixels = samples.clone();
    assert!(!composite_white(&mut pixels));
    assert_eq!(pixels, samples);
    enable_gpu()?;
    let mut pixels = samples.clone();
    if composite_white(&mut pixels) {
        assert!(pixels.pixels().all(|pixel| pixel[3] == 255));
        assert_eq!(pixels.get_pixel(0, 0).0, [255, 255, 255, 255]);
    } else {
        assert_eq!(pixels, samples);
    }
    assert_eq!(enable_gpu(), Err("device already selected"));
    Ok(())
}

// Revisit SNYK-RUST-NAGA-7251687 before accepting other shader sources.
#[test]
fn embedded_shader_is_the_only_scan_program() {
    let compute = include_str!("../src/compute.rs");
    let shader = include_bytes!("../src/scan.wgsl");
    let expected = r#"device.create_shader_module(w::include_wgsl!("scan.wgsl"))"#;
    let uses_only_scan = |source: &str| {
        source.matches("create_shader_module").count() == 1 && source.contains(expected)
    };
    assert!(uses_only_scan(compute));
    assert!(!uses_only_scan(
        &compute.replace(expected, "device.create_shader_module(other)")
    ));
    assert!(!uses_only_scan(&format!("{compute} {expected}")));
    assert_eq!(
        revayat_core::sha256_bytes(shader),
        "2719e0010f9ad5a52e080a634c88f6e0e166f84a12f088290dc81a3f2400a0d9"
    );
}
