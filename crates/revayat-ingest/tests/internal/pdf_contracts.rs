use super::pdf_image::lossless_png;
use super::*;
use hayro_interpret::{ImageData, LumaData, RgbData};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn luma(data: Vec<u8>, width: u32, height: u32) -> LumaData {
    LumaData {
        data,
        width,
        height,
        interpolate: false,
        scale_factors: (1.0, 1.0),
    }
}

#[test]
fn pdf_raster_decoder_preserves_explicit_grayscale_and_alpha() -> TestResult {
    let upright = Orientation::Upright;
    let alpha = luma(vec![255, 0], 2, 1);
    let gray_data = ImageData::Luma(luma(vec![25, 50], 2, 1));
    let png = lossless_png(gray_data.clone(), None, upright)?;
    assert_eq!(
        image::load_from_memory(&png)?.to_luma8().as_raw(),
        &[25, 50]
    );
    let png = lossless_png(gray_data.clone(), Some(alpha.clone()), upright)?;
    assert_eq!(
        image::load_from_memory(&png)?.to_luma_alpha8().as_raw(),
        &[25, 255, 50, 0]
    );
    let rgb = ImageData::Rgb(RgbData {
        data: vec![10, 20, 30, 100, 110, 120],
        width: 2,
        height: 1,
        interpolate: false,
        scale_factors: (1.0, 1.0),
    });
    let png = lossless_png(rgb, Some(alpha), upright)?;
    assert_eq!(
        image::load_from_memory(&png)?.to_rgba8().as_raw(),
        &[10, 20, 30, 255, 100, 110, 120, 0]
    );
    assert!(matches!(
        lossless_png(gray_data, Some(luma(vec![128], 1, 1)), upright),
        Err(IngestError::Invalid {
            format: "PDF image",
            ..
        })
    ));
    assert!(matches!(
        lossless_png(ImageData::Luma(luma(vec![20], 2, 1)), None, upright),
        Err(IngestError::Invalid {
            format: "PDF image",
            ..
        })
    ));
    Ok(())
}

#[test]
fn text_layout_distinguishes_soft_wrap_tracking_and_new_paragraphs() -> TestResult {
    let position = |horizontal, x, y| Position {
        first: Point::new(x, y),
        last: Point::new(x + 30.0, y),
        end: Point::new(x + 35.0, y),
        size: 10.0,
        horizontal,
    };
    let horizontal = position(true, 5.0, 12.0);
    let continuation = position(true, 5.0, 33.0);
    let before = crate::assets::plain_run("Spelling still");
    let after = [crate::assets::plain_run("continues")];
    assert!(wraps_line(
        horizontal,
        continuation,
        10.0,
        std::slice::from_ref(&before),
        &after
    ));
    for ended in ["Spelling stops.", "Spelling stops!’", "Spelling stops؟»"] {
        assert!(!wraps_line(
            horizontal,
            continuation,
            10.0,
            &[crate::assets::plain_run(ended)],
            &after
        ));
    }
    assert!(!wraps_line(
        horizontal,
        position(true, 25.0, 33.0),
        10.0,
        &[before],
        &after
    ));
    assert_eq!(
        position(false, 5.0, 0.0).line_gap(position(false, 14.0, 20.0)),
        9.0
    );
    let tracked = [0.20, 0.22, 0.24, 0.70]
        .into_iter()
        .enumerate()
        .map(|(index, gap)| (index + 1, gap))
        .collect();
    let spaced = TextLine {
        position: horizontal,
        runs: ["T", "H", "R", "E", "E"]
            .into_iter()
            .map(crate::assets::plain_run)
            .collect(),
        gaps: tracked,
    }
    .take_runs();
    assert_eq!(
        spaced
            .iter()
            .map(|run| run.text.as_str())
            .collect::<String>(),
        "THRE E"
    );
    let page = typeset_geometry(720.0, 648.0, true)?;
    assert_eq!(page.margin_top_twips, 720);
    assert!(typeset_geometry(-0.5, 120.0, false).is_err());
    Ok(())
}
