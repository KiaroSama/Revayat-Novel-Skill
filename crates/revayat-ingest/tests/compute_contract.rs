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
