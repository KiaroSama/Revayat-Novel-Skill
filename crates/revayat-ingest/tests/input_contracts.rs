use std::{collections::BTreeSet, error::Error, fs, io::Write, path::Path};

use image::{Rgb, RgbImage};
use lopdf::{
    Document, Object, Stream,
    content::{Content, Operation},
    dictionary,
};
use revayat_core::{Block, sha256_bytes};
use revayat_ingest::{
    IngestError, clean, import_html_files, import_mineru, inspect_pdf, locate_tesseract,
    locate_tool, parse_html_chapter, parse_tesseract_tsv, read_epub, read_pdf,
    read_pdf_with_reviewed_ocr, render_pdf_selection, run_tesseract_tsv, split_source_pages,
    stage_pdf_source, survey, verify_reviewed_ocr_page,
};
use serde_json::json;
use zip::{ZipWriter, write::SimpleFileOptions};

type TestResult = Result<(), Box<dyn Error>>;

const TSV: &str = "level\tpage_num\tblock_num\tpar_num\tline_num\tword_num\tleft\ttop\twidth\theight\tconf\ttext\n";

#[test]
fn tsv_keeps_authored_word_order_and_refuses_invalid_coordinates() -> TestResult {
    let header = "1\t1\t0\t0\t0\t0\t0\t0\t120\t60\t-1\t";
    let word = "5\t1\t1\t1\t2\t1\t12\t10\t21\t8\t84.5\tWord";
    let text = format!("\u{feff}{TSV}{header}\n\n{word}\n");
    let page = parse_tesseract_tsv(&text)?;
    assert_eq!(page.tokens[0].line_number, 2);
    assert_eq!(page.tokens[0].bbox_px, [12, 10, 33, 18]);
    assert!(page.tokens[0].uncertain && !page.tokens[0].low_confidence);
    for suffix in [
        word.replace("\t84.5\t", "\tunknown\t"),
        word.replace("\t84.5\t", "\tNaN\t"),
        word.replace("\t84.5\t", "\t110\t"),
        word.replace("\t12\t10\t", "\t120\t10\t"),
        word.replace("\t12\t10\t", "\t4294967295\t10\t"),
        word.replace("\t12\t10\t", "\t12\t4294967295\t"),
        word.replacen("5\t1", "5\t2", 1),
        word.replacen("5\t1", "unknown\t1", 1),
        word.replacen("5\t1", "6\t1", 1),
        word.replacen("5\t1", "5\t0", 1),
        header.to_owned(),
        "5\t1\tshort".into(),
    ] {
        assert!(
            matches!(
                parse_tesseract_tsv(&format!("{TSV}{header}\n{suffix}\n")),
                Err(IngestError::Invalid {
                    format: "Tesseract TSV",
                    ..
                })
            ),
            "{suffix}"
        );
    }
    assert!(parse_tesseract_tsv(TSV).is_err());
    let without_page = parse_tesseract_tsv(&format!("{TSV}{word}\n"))?;
    assert_eq!((without_page.width_px, without_page.height_px), (33, 18));
    Ok(())
}

#[test]
fn ocr_refuses_invalid_tool_arguments_before_spawn() -> TestResult {
    let dir = tempfile::tempdir()?;
    let missing = dir.path().join("missing.png");
    for lang in ["", "eng+", "eng+fas+", "eng -l fas", "🙃"] {
        assert!(matches!(
            run_tesseract_tsv(&missing, lang, 2),
            Err(IngestError::Invalid {
                format: "OCR language",
                ..
            })
        ));
    }
    assert!(matches!(
        run_tesseract_tsv(&missing, "eng+fas", 0),
        Err(IngestError::Timeout("tesseract"))
    ));
    assert_eq!(locate_tool(&["../not-a-command", ""]), None);
    if locate_tesseract().is_some() {
        assert!(matches!(
            run_tesseract_tsv(&missing, "eng", 2),
            Err(IngestError::Io {
                action: "resolve",
                ..
            })
        ));
        let malformed = dir.path().join("malformed.png");
        fs::write(&malformed, b"Not PNG")?;
        assert!(matches!(
            run_tesseract_tsv(&malformed, "eng", 2),
            Err(IngestError::Image(_))
        ));
        let authentic = dir.path().join("authentic.png");
        RgbImage::from_pixel(32, 16, Rgb([255, 255, 255])).save(&authentic)?;
        assert!(matches!(
            run_tesseract_tsv(&authentic, "revayat_fixture_missing_language", 4),
            Err(IngestError::ToolFailed {
                tool: "tesseract",
                ..
            })
        ));
    } else {
        assert!(matches!(
            run_tesseract_tsv(&missing, "eng", 2),
            Err(IngestError::ToolMissing("tesseract"))
        ));
    }
    Ok(())
}

#[test]
fn mineru_directory_lookup_requires_one_readable_content_list() -> TestResult {
    let dir = tempfile::tempdir()?;
    let extracted = dir.path().join("nested/auto");
    fs::create_dir_all(&extracted)?;
    assert!(matches!(
        import_mineru(dir.path()),
        Err(IngestError::Invalid {
            format: "MinerU",
            ..
        })
    ));
    let output = extracted.join("book_content_list.json");
    fs::write(&output, br#"[{"type":"table","page_idx":0,"table_body":"<table><caption>Measurements</caption><tr><th>A</th><td>B</td></tr></table>","table_caption":["Table caption"],"table_footnote":["Recorded note"]}]"#)?;
    let book = import_mineru(dir.path())?;
    assert!(
        book.chapters[0]
            .blocks
            .iter()
            .any(|block| matches!(block, Block::Table { .. }))
    );
    let text: Vec<_> = book.chapters[0]
        .blocks
        .iter()
        .flat_map(Block::runs)
        .map(|run| run.text.as_str())
        .collect();
    assert_eq!(text, ["Measurements", "Table caption", "Recorded note"]);
    fs::write(dir.path().join("another_content_list.json"), b"[]")?;
    assert!(matches!(
        import_mineru(dir.path()),
        Err(IngestError::Invalid {
            format: "MinerU",
            ..
        })
    ));
    fs::write(&output, br#"[{"type":"image","page_idx":20000}]"#)?;
    assert!(matches!(
        import_mineru(&output),
        Err(IngestError::Limit("MinerU page count"))
    ));
    fs::write(&output, b"[]")?;
    assert!(matches!(
        import_mineru(&output),
        Err(IngestError::Invalid {
            format: "MinerU",
            ..
        })
    ));
    Ok(())
}

#[test]
fn html_intake_keeps_distinct_file_provenance_and_stable_images() -> TestResult {
    let dir = tempfile::tempdir()?;
    let first = dir.path().join("first.html");
    let second = dir.path().join("second.html");
    RgbImage::from_pixel(5, 3, Rgb([255, 30, 7])).save(dir.path().join("same image.png"))?;
    let one = "<article><h1>First</h1><p><img id='illustration' src='same%20image.png?edition=first' alt='Art'></p></article>";
    let two = "<article><h1>Second</h1><p><img src='same%20image.png' alt='Again'><img src='https://example.invalid/art.png' alt='Alternate text'></p></article>";
    fs::write(&first, one)?;
    fs::write(&second, two)?;
    let assets = dir.path().join("assets");
    let book = import_html_files(&[first, second], &assets)?;
    assert_eq!(book.assets.len(), 1);
    assert_eq!(
        book.source_sha256,
        sha256_bytes(
            format!(
                "{}{}",
                sha256_bytes(one.as_bytes()),
                sha256_bytes(two.as_bytes())
            )
            .as_bytes()
        )
    );
    let locators: Vec<_> = book
        .chapters
        .iter()
        .filter_map(|chapter| chapter.provenance.as_ref()?.source_locator.as_deref())
        .collect();
    assert_eq!(locators, ["first.html", "second.html"]);
    assert!(
        book.chapters[1]
            .blocks
            .iter()
            .flat_map(Block::runs)
            .any(|run| run.text == "Alternate text")
    );
    let count = fs::read_dir(&assets)?.collect::<Result<Vec<_>, _>>()?.len();
    assert_eq!(count, 1);
    assert!(import_html_files(&[], &assets).is_err());
    Ok(())
}

#[test]
fn html_semantic_edges_refuse_unsupported_nesting_and_links() -> TestResult {
    for html in [
        "<article><p><a role='doc-noteref' href='#outer'></a></p><aside id='outer' role='doc-footnote'><p><a role='doc-noteref' href='#inner'></a></p></aside><aside id='inner' role='doc-footnote'><p>Note</p></aside></article>",
        "<article><ol type='a'><li>Ordinal</li></ol></article>",
        "<article><ol start='na'><li>Ordinal</li></ol></article>",
        "<article><p><a href='#missing'>Missing</a></p></article>",
        "<article><p><a role='doc-noteref' href='#empty'></a></p><aside id='empty' role='doc-footnote'> </aside></article>",
        "<article><p><a role='doc-noteref' href='#duplicate'></a></p><p id='duplicate'>A</p><p id='duplicate'>B</p></article>",
    ] {
        assert!(parse_html_chapter(html, None, None).is_err(), "{html}");
    }
    let doc = parse_html_chapter(
        "<figure><svg hidden></svg><figcaption>Caption</figcaption></figure>",
        None,
        None,
    )?;
    assert!(
        matches!(&doc.blocks[0], Block::Paragraph { style: Some(style), .. } if style == "Caption")
    );
    Ok(())
}

fn write_epub(path: &Path, chapter: &[u8], manifest: &str, extra: &[(&str, &[u8])]) -> TestResult {
    let mut zip = ZipWriter::new(fs::File::create(path)?);
    for (name, body) in [
        ("mimetype", b"application/epub+zip".as_slice()),
        (
            "META-INF/container.xml",
            b"<container><rootfiles><rootfile full-path='OPS/book.opf'/></rootfiles></container>"
                .as_slice(),
        ),
        ("OPS/book.opf", manifest.as_bytes()),
        ("OPS/chapter.xhtml", chapter),
    ]
    .into_iter()
    .chain(extra.iter().copied())
    {
        zip.start_file(name, SimpleFileOptions::default())?;
        zip.write_all(body)?;
    }
    zip.finish()?;
    Ok(())
}

const EPUB: &str = "<package><metadata><title>Book</title></metadata><manifest><item id='chapter' href='chapter.xhtml' media-type='application/xhtml+xml'/></manifest><spine><itemref idref='chapter'/></spine></package>";

#[test]
fn epub_validates_xml_encodings_note_targets_and_missing_members() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("book.epub");
    let assets = dir.path().join("assets");
    let title = "<html><body><h1>فصل یک</h1><p>Text</p></body></html>";
    let mut encoded = vec![0xff, 0xfe];
    encoded.extend(title.encode_utf16().flat_map(u16::to_le_bytes));
    write_epub(&path, &encoded, EPUB, &[])?;
    assert_eq!(read_epub(&path, &assets)?.chapters[0].title, "فصل یک");
    for html in [
        b"\xff invalid encoding".as_slice(),
        b"<p><a role='doc-noteref' href='#lost'>Lost note</a></p>",
        b"<p><a role='doc-noteref'>No destination</a></p>",
        b"<p><a role='doc-noteref' href='chapter.xhtml'>No fragment</a></p>",
        b"<p><a href='missing.xhtml#lost'>Broken link</a></p>",
        b"<figure><img src='lost.png' alt='Missing'></figure>",
    ] {
        write_epub(&path, html, EPUB, &[])?;
        assert!(read_epub(&path, &assets).is_err());
    }
    write_epub(
        &path,
        b"<p>Good</p>",
        &EPUB.replace("idref='chapter'", "idref='missing'"),
        &[],
    )?;
    assert!(matches!(
        read_epub(&path, &assets),
        Err(IngestError::Invalid { format: "EPUB", .. })
    ));
    Ok(())
}

fn raster_pdf(path: &Path) -> TestResult {
    let mut document = Document::with_version("1.5");
    let pages = document.new_object_id();
    let rgb = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Image", "Width" => 2, "Height" => 1,
            "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8,
        },
        vec![255, 0, 0, 0, 0, 255],
    ));
    let operations = Content {
        operations: vec![
            Operation::new("q", vec![]),
            Operation::new(
                "cm",
                vec![
                    180.into(),
                    0.into(),
                    0.into(),
                    90.into(),
                    0.into(),
                    0.into(),
                ],
            ),
            Operation::new("Do", vec!["Scan".into()]),
            Operation::new("Q", vec![]),
        ],
    }
    .encode()?;
    let records: Vec<_> = (0..2)
        .map(|_| {
            let data = document.add_object(Stream::new(dictionary! {}, operations.clone()));
            Object::Reference(document.add_object(
                dictionary! { "Type" => "Page", "Parent" => pages, "Contents" => data },
            ))
        })
        .collect();
    document.objects.insert(
        pages,
        dictionary! {
            "Type" => "Pages", "Kids" => records, "Count" => 2,
            "Resources" => dictionary! { "XObject" => dictionary! { "Scan" => rgb } },
            "MediaBox" => vec![0.into(), 0.into(), 180.into(), 90.into()],
        }
        .into(),
    );
    let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    let info =
        document.add_object(dictionary! { "Title" => Object::string_literal("Reviewed scans") });
    document.trailer.set("Root", root);
    document.trailer.set("Info", info);
    document.save(path)?;
    Ok(())
}

#[test]
fn pdf_stage_and_selection_refuse_wrong_source_or_page() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("screen.pdf");
    raster_pdf(&path)?;
    let good = fs::read(&path)?;
    let digest = sha256_bytes(&good);
    let work = dir.path().join("work");
    assert!(stage_pdf_source(&path, &work, "different").is_err());
    assert!(!work.exists());
    stage_pdf_source(&path, &work, &digest)?;
    assert_eq!(fs::read(work.join("source.pdf"))?, good);
    assert!(split_source_pages(&dir.path().join("missing.pdf"), &digest, &work).is_err());
    assert!(split_source_pages(&path, "different", &work).is_err());
    assert!(render_pdf_selection(&path, &work, 96.0, Some(&BTreeSet::from([3]))).is_err());
    assert!(render_pdf_selection(&path, &work, f32::NAN, None).is_err());
    let rendered = render_pdf_selection(&path, &work, 120.0, Some(&BTreeSet::from([2])))?;
    assert_eq!(rendered, [work.join("page-0002.png")]);
    let book = read_pdf(&path, &work.join("assets"))?;
    assert_eq!(book.title, "Reviewed scans");
    assert_eq!(book.assets.len(), 1);
    let summary = inspect_pdf(&path)?;
    assert_eq!(summary.scanned_pages, [1, 2], "{summary:?}");
    let malformed = dir.path().join("malformed.pdf");
    fs::write(&malformed, b"Not a PDF")?;
    assert!(matches!(
        inspect_pdf(&malformed),
        Err(IngestError::Invalid { format: "PDF", .. })
    ));
    Ok(())
}

#[test]
fn pdf_outline_creates_chapters_without_reassigning_page_provenance() -> TestResult {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("outline.pdf");
    raster_pdf(&source)?;
    let mut document = Document::load(&source)?;
    for (index, page) in document.get_pages() {
        document.add_bookmark(
            lopdf::Bookmark::new(format!("Section {index}"), [0.0; 3], 0, page),
            None,
        );
    }
    let outline = document.build_outline().ok_or("missing fixture outline")?;
    let root = document.trailer.get(b"Root")?.as_reference()?;
    document
        .get_object_mut(root)?
        .as_dict_mut()?
        .set("Outlines", outline);
    document.save(&source)?;
    let book = read_pdf(&source, &dir.path().join("assets"))?;
    assert_eq!(
        book.chapters
            .iter()
            .map(|chapter| chapter.title.as_str())
            .collect::<Vec<_>>(),
        ["Section 1", "Section 2"]
    );
    for (index, chapter) in book.chapters.iter().enumerate() {
        let provenance = chapter
            .provenance
            .as_ref()
            .ok_or("missing source ownership metadata")?;
        assert_eq!(provenance.pages.len(), 1);
        assert_eq!(provenance.pages[0].page_number, index as u32 + 1);
        assert_eq!(provenance.pages[0].source_sha256, book.source_sha256);
        assert!(matches!(chapter.blocks.as_slice(), [Block::Image { .. }]));
    }
    Ok(())
}

#[test]
fn pdf_split_preserves_clip_and_transparency_rendering() -> TestResult {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("layer.pdf");
    let bounds = || vec![0.into(), 0.into(), 180.into(), 90.into()];
    let mut document = Document::with_version("1.5");
    let pages = document.new_object_id();
    let form = document.add_object(Stream::new(
        dictionary! {
            "Type" => "XObject", "Subtype" => "Form", "BBox" => bounds(),
            "Group" => dictionary! { "S" => "Transparency", "I" => true },
        },
        b"1 0 0 rg\n0 0 180 90 re\nf\n".to_vec(),
    ));
    let content = document.add_object(Stream::new(
        dictionary! {},
        b"q\n0 0 90 90 re\nW\nn\n/Layer Do\nQ\n".to_vec(),
    ));
    let page = document.add_object(dictionary! {
        "Type" => "Page", "Parent" => pages, "Contents" => content,
        "Resources" => dictionary! { "XObject" => dictionary! { "Layer" => form } },
        "MediaBox" => bounds(),
    });
    document.objects.insert(
        pages,
        dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page)], "Count" => 1 }
            .into(),
    );
    let root = document.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
    document.trailer.set("Root", root);
    document.save(&path)?;
    let summary = inspect_pdf(&path)?;
    assert_eq!(summary.page_count, 1);
    assert!(!summary.pages[0].scanned);
    let expected = render_pdf_selection(&path, &dir.path().join("before"), 72.0, None)?;
    let image = image::open(&expected[0])?.to_rgb8();
    assert_eq!(image.get_pixel(25, 50).0, [255, 0, 0]);
    assert_eq!(image.get_pixel(125, 50).0, [255, 255, 255]);
    let digest = revayat_core::sha256_file(&path)?;
    let split = dir.path().join("split").join("source");
    let relative = split_source_pages(&path, &digest, &split)?;
    let actual = render_pdf_selection(
        &dir.path().join("split").join(&relative[0].relative_pdf),
        &dir.path().join("after"),
        72.0,
        None,
    )?;
    assert_eq!(fs::read(&expected[0])?, fs::read(&actual[0])?);
    Ok(())
}

#[test]
fn reviewed_ocr_requires_current_decisions_and_reuses_only_relevant_assets() -> TestResult {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.pdf");
    raster_pdf(&source)?;
    let hash = revayat_core::sha256_file(&source)?;
    let sidecar = dir.path().join("recognition.json");
    let review = dir.path().join("review.json");
    let work = dir.path().join("adoption");
    let evidence = serde_json::to_vec(
        &json!({ "schema":"revayat-novel/ocr-sidecar@1", "recognition":"tesseract-tsv", "source_sha256":hash, "language":"eng", "raster_dpi":144, "pages":[{"page_number":1,"width_px":360,"height_px":180,"tokens":[]}, {"page_number":2,"width_px":360,"height_px":180,"tokens":[]}] }),
    )?;
    let evidence_hash = sha256_bytes(&evidence);
    fs::write(&sidecar, &evidence)?;
    let one = json!({"page_number":1,"content":{"role":"prose_only","paragraphs":["Verified first scan"]}});
    let two = json!({"page_number":2,"content":{"role":"plate"}});
    for pages in [
        json!([one.clone()]),
        json!([one.clone(), one.clone()]),
        json!([{"page_number":1,"content":{"role":"prose_only","paragraphs":[" "]}}, two.clone()]),
    ] {
        fs::write(
            &review,
            serde_json::to_vec(
                &json!({"source_sha256":hash,"ocr_sidecar_sha256":evidence_hash,"pages":pages}),
            )?,
        )?;
        assert!(read_pdf_with_reviewed_ocr(&source, &work, &sidecar, &review).is_err());
        assert!(!work.join("ocr_review.json").exists());
    }
    let approved = serde_json::to_vec(
        &json!({"source_sha256":hash,"ocr_sidecar_sha256":evidence_hash,"pages":[one,two]}),
    )?;
    fs::write(&review, &approved)?;
    let book = read_pdf_with_reviewed_ocr(&source, &work, &sidecar, &review)?;
    assert!(
        matches!(&book.chapters[0].blocks[0], Block::Paragraph { runs, .. } if runs[0].text == "Verified first scan")
    );
    assert_eq!(book.assets.len(), 1);
    assert_eq!(
        verify_reviewed_ocr_page(&work, &hash, 1, true)?,
        sha256_bytes(&approved)
    );
    assert_eq!(
        verify_reviewed_ocr_page(&work, &hash, 2, false)?,
        sha256_bytes(&approved)
    );
    assert!(verify_reviewed_ocr_page(&work, &hash, 1, false).is_err());
    assert!(verify_reviewed_ocr_page(&work, &hash, 3, false).is_err());
    assert!(verify_reviewed_ocr_page(&work, "different", 2, false).is_err());
    assert_eq!(fs::read(&sidecar)?, evidence);
    Ok(())
}

#[test]
fn scan_clean_requires_force_for_colored_pages_and_refuses_replacement() -> TestResult {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("colored.bmp");
    RgbImage::from_pixel(7, 3, Rgb([230, 50, 100])).save(&input)?;
    let pixels = fs::read(&input)?;
    let protective = dir.path().join("protected.png");
    let forced = dir.path().join("forced.png");
    assert!(survey(&input)?.colored_fraction > 0.99);
    assert!(!clean(&input, &protective, false, None)?.cleaned);
    assert!(clean(&input, &forced, true, None)?.cleaned);
    assert_eq!(
        image::open(&forced)?.to_rgb8().get_pixel(0, 0).0,
        [255, 255, 255]
    );
    assert!(clean(&input, &protective, true, None).is_err());
    assert!(clean(&input, &dir.path().join("bad.jpeg"), true, None).is_err());
    assert_eq!(fs::read(input)?, pixels);
    Ok(())
}
