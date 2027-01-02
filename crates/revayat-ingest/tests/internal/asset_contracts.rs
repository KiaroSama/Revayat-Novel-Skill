use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn writes_are_idempotent_and_never_replace_owned_bytes() -> TestResult {
    let dir = tempfile::tempdir()?;
    let target = dir.path().join("nested/output.bin");
    write_new(&target, b"first")?;
    write_new(&target, b"first")?;
    assert!(matches!(
        write_new(&target, b"second"),
        Err(IngestError::Io {
            action: "publish without overwriting",
            ..
        })
    ));
    assert_eq!(read_file(&target, 5)?, b"first");
    assert!(matches!(
        read_file(&target, 4),
        Err(IngestError::Limit("file size"))
    ));
    assert!(matches!(
        write_new(&target.join("impossible"), b"data"),
        Err(IngestError::Io {
            action: "create",
            ..
        })
    ));
    let missing = dir.path().join("missing");
    assert!(matches!(
        read_file(&missing, 10),
        Err(IngestError::Io { action: "open", .. })
    ));
    Ok(())
}

#[cfg(unix)]
#[test]
fn non_regular_source_is_refused_before_blocking_open() -> TestResult {
    let dir = tempfile::tempdir()?;
    let fifo = dir.path().join("source.fifo");
    assert!(
        std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()?
            .success()
    );
    let regular = dir.path().join("source.txt");
    fs::write(&regular, b"ordinary")?;
    let alias = dir.path().join("alias.txt");
    std::os::unix::fs::symlink(&regular, &alias)?;
    assert_eq!(read_file(&alias, 8)?, b"ordinary");
    let (tx, rx) = std::sync::mpsc::channel();
    // A regression must fail promptly even without a writer opening the FIFO.
    let worker = std::thread::spawn(move || {
        let rejected = matches!(read_file(&fifo, 8), Err(IngestError::UnsafePath(_)));
        let _ = tx.send(rejected);
    });
    assert!(rx.recv_timeout(std::time::Duration::from_secs(2))?);
    worker.join().map_err(|_| "source read panicked")?;
    Ok(())
}

#[test]
fn image_store_tracks_exact_identity_and_derivation() -> TestResult {
    let dir = tempfile::tempdir()?;
    let mut records = BTreeMap::new();
    for format in [
        ImageFormat::Bmp,
        ImageFormat::Gif,
        ImageFormat::Jpeg,
        ImageFormat::Png,
        ImageFormat::Tiff,
        ImageFormat::WebP,
    ] {
        let pixels = image::RgbImage::from_pixel(4, 3, image::Rgb([60, 90, 120]));
        let mut image = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(pixels).write_to(&mut image, format)?;
        let bytes = image.into_inner();
        let first = store_image(dir.path(), &mut records, &bytes, true)?;
        let derived = store_image(dir.path(), &mut records, &bytes, false)?;
        assert_eq!((first.width_px, first.height_px), (4, 3));
        assert_eq!(first.media_type, format.to_mime_type());
        assert_eq!(first.id, derived.id);
        assert!(first.original_bytes_preserved && !derived.original_bytes_preserved);
        assert_eq!(fs::read(dir.path().join(first.rel_path))?, bytes);
    }
    assert_eq!(records.len(), 6);
    assert!(dimensions(b"not an image").is_err());
    assert!(check_pixels(0, 12).is_err());
    assert!(check_pixels(u32::MAX, u32::MAX).is_err());
    Ok(())
}

#[test]
fn source_paths_resolve_only_inside_the_selected_root() -> TestResult {
    let dir = tempfile::tempdir()?;
    let root = dir.path().join("root");
    fs::create_dir(&root)?;
    let allowed = root.join("named image.png");
    fs::write(&allowed, b"image")?;
    let unrelated = dir.path().join("unrelated.txt");
    fs::write(&unrelated, b"independent")?;
    assert_eq!(
        canonical_local(&root.canonicalize()?, &allowed)?,
        allowed.canonicalize()?
    );
    assert!(matches!(
        canonical_local(&root.canonicalize()?, &unrelated),
        Err(IngestError::UnsafePath(_))
    ));
    assert!(matches!(
        canonical_local(&root.canonicalize()?, &root.join("absent")),
        Err(IngestError::Io {
            action: "resolve",
            ..
        })
    ));
    assert_eq!(source_title(&allowed), "named image");
    assert_eq!(uri_part("named%20image.png")?, "named image.png");
    for input in ["bad%", "bad%zz", "%ff", "name\t"] {
        assert!(matches!(uri_part(input), Err(IngestError::UnsafePath(_))));
    }
    Ok(())
}
