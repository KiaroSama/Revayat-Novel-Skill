use super::*;

#[test]
fn jpeg_density_distinguishes_inches_centimeters_and_relative_units() {
    let mut header = [
        0xff, 0xd8, 0xff, 0xe0, 0, 16, b'J', b'F', b'I', b'F', 0, 1, 1, 1, 0, 120, 0, 240, 0, 0,
    ];
    assert_eq!(density(&header, ImageFormat::Jpeg), Some([120.0, 240.0]));
    header[13] = 2;
    let reported = density(&header, ImageFormat::Jpeg);
    assert!(reported.is_some_and(|[x, y]| (x - 304.8).abs() < 0.001 && (y - 609.6).abs() < 0.001));
    header[13] = 0;
    assert_eq!(density(&header, ImageFormat::Jpeg), None);
    assert_eq!(density(&header[..11], ImageFormat::Jpeg), None);
}

#[test]
fn bmp_density_requires_real_pixel_density_and_sane_header() {
    let mut header = [0; 54];
    header[14..18].copy_from_slice(&40u32.to_le_bytes());
    header[38..42].copy_from_slice(&4000i32.to_le_bytes());
    header[42..46].copy_from_slice(&8000i32.to_le_bytes());
    assert!(
        density(&header, ImageFormat::Bmp)
            .is_some_and(|[x, y]| (x - 101.6).abs() < 0.001 && (y - 203.2).abs() < 0.001)
    );
    header[38..42].copy_from_slice(&(-1i32).to_le_bytes());
    assert_eq!(density(&header, ImageFormat::Bmp), None);
    assert_eq!(density(&header[..15], ImageFormat::Bmp), None);
}

#[test]
fn ghost_cleanup_preserves_opacity_and_dark_ink() {
    let mut image = RgbaImage::from_fn(4, 1, |x, _| {
        image::Rgba(match x {
            0 => [245, 245, 245, 96],
            1 => [25, 25, 25, 255],
            2 => [245, 245, 245, 0],
            _ => [255; 4],
        })
    });
    let mut info = ScanSurvey {
        width_px: 4,
        height_px: 1,
        dpi: None,
        colored_fraction: 0.0,
        cleaned: false,
    };
    paint(&mut info, &mut image, false, Some(240));
    assert!(info.cleaned);
    assert_eq!(image.get_pixel(0, 0).0, [255, 255, 255, 96]);
    assert_eq!(image.get_pixel(1, 0).0, [25, 25, 25, 255]);
    assert_eq!(image.get_pixel(2, 0).0, [245, 245, 245, 0]);
}
