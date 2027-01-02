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

#[test]
fn gpu_tile_tests_case() {
    let original = RgbaImage::from_fn(6, 1, |x, _| {
        image::Rgba(match x {
            0 => [245, 245, 245, 101],
            1 => [20, 20, 20, 255],
            2 => [241, 241, 241, 0],
            3 => [120, 80, 80, 230],
            4 => [239, 239, 239, 127],
            _ => [240, 240, 240, 128],
        })
    });
    let survey = || ScanSurvey {
        width_px: 6,
        height_px: 1,
        dpi: None,
        colored_fraction: 1.0 / 6.0,
        cleaned: false,
    };
    let mut expected = original.clone();
    let mut cpu = survey();
    paint_with_device(&mut cpu, &mut expected, true, Some(240), 8, |_, _| None);
    assert!(cpu.cleaned);
    assert_eq!(expected.get_pixel(0, 0).0, [255, 255, 255, 101]);
    assert_eq!(expected.get_pixel(4, 0).0, [239, 239, 239, 127]);
    for failure in [0, 1, 3] {
        let mut actual = original.clone();
        let mut info = survey();
        let mut calls = 0;
        paint_with_device(&mut info, &mut actual, true, Some(240), 8, |input, mode| {
            let slot = calls;
            calls += 1;
            assert_eq!(mode, 240);
            if slot >= failure {
                return None;
            }
            let expected_tile = &expected.as_raw()[slot * 8..slot * 8 + input.len()];
            let changed = usize::from(input != expected_tile);
            input.copy_from_slice(expected_tile);
            Some(changed)
        });
        assert_eq!(calls, 3);
        assert_eq!(
            actual, expected,
            "readback failure after {failure} successful tiles"
        );
        assert_eq!(info, cpu);
    }
}

#[test]
fn gpu_tile_tests_control() {
    let composite = |tile: &mut [u8]| {
        for pixel in tile.as_chunks_mut::<4>().0 {
            let alpha = u32::from(pixel[3]);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
            }
            pixel[3] = 255;
        }
    };
    let source = [
        20, 40, 60, 128, 10, 10, 10, 255, 100, 50, 40, 0, 239, 240, 241, 127,
    ];
    let mut expected = source;
    composite(&mut expected);
    for failure in [0, 1, 2] {
        let mut actual = source;
        let mut calls = 0;
        let outcome = crate::compute::run_tiles(&mut actual, 8, |tile| {
            let slot = calls;
            calls += 1;
            if slot == failure {
                return None;
            }
            composite(tile);
            Some(0)
        });
        assert_eq!(outcome.is_none(), failure < 2);
        let committed = failure * 8;
        assert_eq!(actual[..committed], expected[..committed]);
        assert_eq!(actual[committed..], source[committed..]);
        composite(&mut actual);
        assert_eq!(actual, expected);
    }
}

#[test]
fn scan_guide_case() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let input = temp.path().join("page.png");
    let original = RgbaImage::from_fn(100, 1, |x, _| {
        image::Rgba(match x {
            0 => [200, 40, 100, 255],
            1 => [245, 245, 245, 96],
            2 => [25, 25, 25, 255],
            3 => [245, 245, 245, 0],
            _ => [255; 4],
        })
    });
    original.save(&input)?;
    for (name, threshold, pale) in [("default", None, 255), ("raised", Some(250), 245)] {
        let output = temp.path().join(format!("{name}.png"));
        let report = clean(&input, &output, false, threshold)?;
        assert!(report.cleaned);
        assert_eq!(
            image::guess_format(&std::fs::read(&output)?)?,
            ImageFormat::Png
        );
        let rendered = image::open(&output)?.to_rgba8();
        assert_eq!(rendered.get_pixel(0, 0).0, [255; 4]);
        assert_eq!(rendered.get_pixel(1, 0).0, [pale, pale, pale, 96]);
        for x in [2, 3] {
            assert_eq!(rendered.get_pixel(x, 0), original.get_pixel(x, 0));
        }
    }
    assert_eq!(image::open(input)?.to_rgba8(), original);
    Ok(())
}

#[test]
fn scan_guide_ignores_transparent_padding() -> Result<(), Box<dyn std::error::Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    for (name, visible, fraction, auto_cleaned) in [
        ("padded", 5, 1.0, false),
        ("partial-alpha", 5, 1.0, false),
        ("opaque", 100, 0.05, true),
        ("transparent", 0, 0.0, false),
    ] {
        let original = RgbaImage::from_fn(100, 1, |x, _| {
            image::Rgba(if x >= visible {
                [99, 40, 80, 0]
            } else if x < 5 {
                [200, 40, 100, if name == "partial-alpha" { 96 } else { 255 }]
            } else {
                [255; 4]
            })
        });
        let input = temp.path().join(format!("{name}.png"));
        original.save(&input)?;
        assert_eq!(survey(&input)?.colored_fraction, fraction);
        for force in [false, true] {
            let output = temp.path().join(format!("{name}-{force}.png"));
            let report = clean(&input, &output, force, None)?;
            let expected_cleaned = auto_cleaned || (force && visible > 0);
            assert_eq!(report.colored_fraction, fraction);
            assert_eq!(report.cleaned, expected_cleaned);
            let rendered = image::open(output)?.to_rgba8();
            for (x, (source, actual)) in original.pixels().zip(rendered.pixels()).enumerate() {
                let expected = if expected_cleaned && x < 5 {
                    image::Rgba([255, 255, 255, source.0[3]])
                } else {
                    *source
                };
                assert_eq!(*actual, expected);
            }
        }
        assert_eq!(image::open(input)?.to_rgba8(), original);
    }
    Ok(())
}

#[test]
fn scan_guide_control() {
    for (fraction, threshold) in [(0.0, None), (0.20, Some(240))] {
        let mut info = ScanSurvey {
            width_px: 5,
            height_px: 1,
            dpi: None,
            colored_fraction: fraction,
            cleaned: false,
        };
        let original = RgbaImage::from_fn(5, 1, |x, _| {
            image::Rgba(match x {
                0 if fraction > 0.0 => [200, 40, 100, 255],
                1 => [25, 25, 25, 255],
                _ => [245, 245, 245, 255],
            })
        });
        let mut image = original.clone();
        paint(&mut info, &mut image, false, threshold);
        assert!(!info.cleaned);
        assert_eq!(image, original);
    }
}
