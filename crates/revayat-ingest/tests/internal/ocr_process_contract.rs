use std::{
    error::Error,
    process::Command,
    time::{Duration, Instant},
};

use super::{IngestError, recognize};

type TestResult = Result<(), Box<dyn Error>>;

#[test]
fn ocr_process_roundtrips_valid_output_and_reaps_refused_jobs() -> TestResult {
    let dir = tempfile::tempdir()?;
    let binary = dir
        .path()
        .join(format!("tesseract{}", std::env::consts::EXE_SUFFIX));
    let result = Command::new("rustc")
        .args(["--edition=2024", "tests/fixtures/ocr_tool.rs", "-o"])
        .arg(&binary)
        .output()?;
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    image::RgbImage::from_pixel(10, 10, image::Rgb([255; 3]))
        .save(dir.path().join("sample.png"))?;
    let raster = dir.path().join("sample.png");
    let page = recognize(&binary, &raster, "eng", 4)?;
    assert_eq!((page.width_px, page.height_px), (10, 10));
    assert_eq!(page.tokens[0].text, "Test");
    assert_eq!(page.tokens[0].confidence, Some(97.5));
    assert!(matches!(
        recognize(&binary, &raster, "unknown", 4),
        Err(IngestError::ToolFailed {
            tool: "tesseract",
            ..
        })
    ));
    assert!(matches!(
        recognize(&binary, &raster, "malformed", 4),
        Err(IngestError::Io {
            action: "read OCR output for",
            ..
        })
    ));
    assert!(matches!(
        recognize(&binary, &raster, "oversized", 4),
        Err(IngestError::Limit("OCR output size"))
    ));
    let start = Instant::now();
    assert!(matches!(
        recognize(&binary, &raster, "stalled", 1),
        Err(IngestError::Timeout("tesseract"))
    ));
    assert!(start.elapsed() < Duration::from_secs(10));
    Ok(())
}
