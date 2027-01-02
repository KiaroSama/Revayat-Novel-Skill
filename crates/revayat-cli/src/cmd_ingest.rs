use std::{
    collections::BTreeSet,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use revayat_core::{
    BOOK_FILENAME, BOOK_SCHEMA_VERSION, Block, BookDocument, BookLock, Chapter, PageGeometry,
    SourceFormat, TextRun, sha256_bytes,
};
use revayat_ingest::{
    RasterBasis, clean, import_html_files, import_mineru_with_assets, import_mineru_with_source,
    import_url_snapshot, inspect_pdf, preview, read_epub, read_pdf, run_tesseract_tsv, scan_layout,
    survey,
};
use revayat_ooxml::read_docx;
use serde::Serialize;

mod batch_scan;

#[derive(Args)]
pub struct ExtractArgs {
    /// Source file (.docx, .epub, .pdf, .html, .htm, .txt, .md) or directory of HTML chapters in lexical path order
    pub input: PathBuf,
    /// Output working directory (writes book.json and lossless assets/)
    #[arg(long)]
    pub out: PathBuf,
    /// Override the source language, for example ja or zh-Hant. Plain text defaults to en.
    #[arg(long)]
    pub source_lang: Option<String>,
    /// Original recognition sidecar for explicitly reviewed scanned PDF pages
    #[arg(long, requires = "ocr_review")]
    pub ocr_sidecar: Option<PathBuf>,
    /// Source-bound transcript and role decisions for each detected scanned page
    #[arg(long, requires = "ocr_sidecar")]
    pub ocr_review: Option<PathBuf>,
    /// Emit machine-readable JSON summary
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct WebImportArgs {
    /// Canonical public chapter URL
    pub url: String,
    /// Output working directory (writes book.json, source.html, and snapshot metadata)
    #[arg(long)]
    pub out: PathBuf,
    /// HTTP timeout in seconds
    #[arg(long, default_value_t = 30)]
    pub timeout: u64,
    /// Exact additional illustration hostname (repeat for each host)
    #[arg(long = "allow-image-host", value_name = "HOST")]
    pub allowed_image_hosts: Vec<String>,
    /// Emit machine-readable JSON summary
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum CleanScanCmd {
    /// Survey, clean or preview multiple scans in one process. A failed file does not stop later pages
    Batch(batch_scan::BatchArgs),
    /// Inspect scanned raster image dimensions and contrast
    Survey {
        /// Single raster image to survey
        input: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Clean one scan and write a separate PNG
    Run {
        /// Single raster image to clean
        input: PathBuf,
        /// Output raster path ending in .png
        #[arg(long)]
        out: PathBuf,
        /// Allow cleaning above the 6% colored-pixel limit
        #[arg(long)]
        force: bool,
        /// Whiten visible pixels at or above this brightness when cleanup runs
        #[arg(long)]
        threshold: Option<u8>,
        #[arg(long)]
        json: bool,
    },
    /// Generate cleaned preview PNGs
    Preview {
        /// Single raster image to preview
        input: PathBuf,
        /// Output directory for original.png and cleaned.png
        #[arg(long)]
        out: PathBuf,
        /// Allow cleaning above the 6% colored-pixel limit
        #[arg(long)]
        force: bool,
        /// Whiten visible pixels at or above this brightness when cleanup runs
        #[arg(long)]
        threshold: Option<u8>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct OcrSidecarArgs {
    /// Source PDF or raster image to OCR via optional external tesseract
    pub input: PathBuf,
    /// Output working directory
    #[arg(long)]
    pub out: PathBuf,
    /// Tesseract language string (e.g. eng, fas+eng)
    #[arg(long, default_value = "eng")]
    pub lang: String,
    /// Render DPI when rasterizing PDF pages
    #[arg(long, default_value_t = 200.0)]
    pub dpi: f32,
    /// Import an existing MinerU JSON export instead of invoking tesseract
    #[arg(long)]
    pub mineru: Option<PathBuf>,
    /// Source-bound page map for importing MinerU output as a PDF page job
    #[arg(long, requires = "mineru")]
    pub mineru_page_map: Option<PathBuf>,
    #[arg(long)]
    pub json: bool,
}

#[derive(Serialize)]
struct ExtractSummary {
    source_format: SourceFormat,
    book_path: PathBuf,
    chapters: usize,
    footnotes: usize,
    assets: usize,
}

fn prepare_work_dir(path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("create parent directory {}", parent.display()))?;
    }
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(error) if error.kind() == ErrorKind::AlreadyExists && path.is_dir() => return Ok(()),
        Err(error) => {
            return Err(error).with_context(|| format!("create work dir {}", path.display()));
        }
    }
    let absolute = path.canonicalize()?;
    if absolute
        .ancestors()
        .skip(1)
        .any(|root| root.join(".git").exists())
    {
        revayat_ingest::publish_input(
            &path.join(".gitignore"),
            b"# Revayat Novel work files\n*\n!.gitignore\n",
        )
        .context("ignore new work directory contents")?;
    }
    Ok(())
}

fn publish_book(path: &Path, book: &BookDocument) -> Result<()> {
    let _lock = BookLock::acquire(path)?;
    use revayat_pipeline::editorial::{INTAKE_SOURCE_FILENAME, intake_source_identity};

    let identity = (path.file_name() == Some(BOOK_FILENAME.as_ref()))
        .then(|| -> Result<_> {
            let receipt = path.with_file_name(INTAKE_SOURCE_FILENAME);
            let bytes = serde_json::to_vec(&intake_source_identity(book)?)?;
            match fs::read(&receipt) {
                Ok(previous) if previous == bytes => {}
                Ok(_) => bail!(
                    "source identity differs in {}; use a new work directory",
                    receipt.display()
                ),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(error)
                        .with_context(|| format!("read source identity {}", receipt.display()));
                }
            }
            Ok((receipt, bytes))
        })
        .transpose()?;
    revayat_ingest::publish_input(path, book.to_json()?.as_bytes())
        .context("could not publish book safely; use a new work directory")?;
    if let Some((receipt, bytes)) = identity {
        revayat_ingest::publish_input(&receipt, &bytes).context("publish source identity")?;
    }
    Ok(())
}

fn html_chapters(
    entries: impl Iterator<Item = std::io::Result<PathBuf>>,
    directory: &Path,
) -> Result<Vec<PathBuf>> {
    let mut files = entries
        .collect::<std::io::Result<Vec<_>>>()
        .with_context(|| format!("enumerate directory {}", directory.display()))?;
    files.retain(|path| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
    });
    files.sort();
    if files.is_empty() {
        bail!("no .html/.htm files found in {}", directory.display());
    }
    Ok(files)
}

pub fn run_extract(args: ExtractArgs) -> Result<u8> {
    if let Some(lang) = &args.source_lang {
        let mut parts = lang.split('-');
        let primary = parts.next().unwrap_or_default();
        if !(2..=8).contains(&primary.len())
            || !primary.bytes().all(|b| b.is_ascii_alphabetic())
            || parts.any(|s| {
                !(1..=8).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_alphanumeric())
            })
        {
            bail!("invalid source language tag");
        }
    }
    if args.ocr_review.is_some()
        && (args.input.is_dir()
            || !args
                .input
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf")))
    {
        bail!("reviewed OCR requires a PDF source");
    }
    prepare_work_dir(&args.out)?;
    let assets_dir = args.out.join("assets");
    fs::create_dir_all(&assets_dir)
        .with_context(|| format!("create assets dir {}", assets_dir.display()))?;

    let mut book: BookDocument = if args.input.is_dir() {
        let entries = fs::read_dir(&args.input)
            .with_context(|| format!("read directory {}", args.input.display()))?
            .map(|entry| entry.map(|entry| entry.path()));
        import_html_files(&html_chapters(entries, &args.input)?, &assets_dir)?
    } else {
        let ext = args
            .input
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match ext.as_str() {
            "docx" => read_docx(&args.input, &assets_dir)?,
            "epub" => read_epub(&args.input, &assets_dir)?,
            "pdf" => {
                let book = match (&args.ocr_sidecar, &args.ocr_review) {
                    (Some(sidecar), Some(review)) => revayat_ingest::read_pdf_with_reviewed_ocr(
                        &args.input,
                        &args.out,
                        sidecar,
                        review,
                    )?,
                    _ => read_pdf(&args.input, &assets_dir)?,
                };
                revayat_ingest::stage_pdf_source(&args.input, &args.out, &book.source_sha256)?;
                book
            }
            "html" | "htm" => import_html_files(std::slice::from_ref(&args.input), &assets_dir)?,
            "txt" | "md" => read_plain_text(&args.input)?,
            other => bail!(
                "unsupported input format '.{other}'; expected docx, epub, pdf, html, txt, or md"
            ),
        }
    };

    if let Some(language) = args.source_lang {
        book.language = language;
    }
    let book_path = args.out.join(BOOK_FILENAME);
    publish_book(&book_path, &book)?;
    let summary = ExtractSummary {
        source_format: book.source_format,
        book_path,
        chapters: book.chapters.len(),
        footnotes: book.footnotes.len(),
        assets: book.assets.len(),
    };
    if args.json {
        println!("{}", serde_json::to_string_pretty(&summary)?);
    } else {
        println!(
            "Extracted {:?} -> {} ({} chapters, {} footnotes, {} assets)",
            summary.source_format,
            summary.book_path.display(),
            summary.chapters,
            summary.footnotes,
            summary.assets
        );
    }
    Ok(0)
}

pub fn run_web_import(args: WebImportArgs) -> Result<u8> {
    prepare_work_dir(&args.out)?;
    let assets_dir = args.out.join("assets");
    fs::create_dir_all(&assets_dir)
        .with_context(|| format!("create assets dir {}", assets_dir.display()))?;
    let book = import_url_snapshot(
        &args.url,
        &args.out,
        args.timeout,
        &args.allowed_image_hosts,
    )?;
    let book_path = args.out.join(BOOK_FILENAME);
    publish_book(&book_path, &book)?;

    if args.json {
        let payload = serde_json::json!({
            "url": args.url,
            "book_path": book_path,
            "chapters": book.chapters.len(),
            "assets": book.assets.len(),
        });
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        println!(
            "Imported {} -> {} ({} assets)",
            args.url,
            book_path.display(),
            book.assets.len()
        );
    }
    Ok(0)
}

pub fn run_clean_scan(cmd: CleanScanCmd) -> Result<u8> {
    match cmd {
        CleanScanCmd::Batch(args) => return batch_scan::run(args),
        CleanScanCmd::Survey { input, json } => {
            let report = survey(&input)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("{}", serde_json::to_string(&report)?);
            }
        }
        CleanScanCmd::Run {
            input,
            out,
            force,
            threshold,
            json,
        } => {
            let report = clean(&input, &out, force, threshold)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Cleaned scan -> {}", out.display());
            }
        }
        CleanScanCmd::Preview {
            input,
            out,
            force,
            threshold,
            json,
        } => {
            let files = preview(&input, &out, force, threshold)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&files)?);
            } else {
                println!(
                    "Generated {} preview images in {}",
                    files.len(),
                    out.display()
                );
            }
        }
    }
    Ok(0)
}

pub fn run_ocr_sidecar(args: OcrSidecarArgs) -> Result<u8> {
    prepare_work_dir(&args.out)?;

    if let Some(mineru_path) = &args.mineru {
        let assets_dir = args.out.join("assets");
        if assets_dir.exists() && !assets_dir.is_dir() {
            bail!(
                "create assets dir {}: path is not a directory",
                assets_dir.display()
            );
        }
        let (book, book_path, reviewable) = if let Some(map) = &args.mineru_page_map {
            let book = import_mineru_with_source(mineru_path, &args.input, map, &args.out)?;
            (book, args.out.join(BOOK_FILENAME), true)
        } else {
            if args.out.join(BOOK_FILENAME).exists() {
                bail!("use a separate output directory for exploratory MinerU conversion");
            }
            let book = import_mineru_with_assets(mineru_path, &assets_dir)?;
            (book, args.out.join("mineru-intermediate.json"), false)
        };
        publish_book(&book_path, &book)?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "mode": "mineru",
                "book_path": book_path,
                "reviewable": reviewable,
                "chapters": book.chapters.len(),
                "assets": book.assets.len(),
            }))?
        );
        return Ok(0);
    }

    let is_pdf = args
        .input
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));

    let source_sha256 = revayat_core::sha256_file(&args.input)?;
    let image_paths: Vec<_> = if is_pdf {
        if !args.dpi.is_finite() || args.dpi <= 0.0 {
            bail!("OCR render DPI must be finite and positive");
        }
        let summary = inspect_pdf(&args.input)?;
        let pages_dir = args.out.join("ocr_pages");
        let selection: BTreeSet<_> = summary.scanned_pages.iter().copied().collect();
        let mut native = revayat_ingest::native_scan_rasters(
            &args.input,
            &selection,
            &pages_dir.join("native"),
        )?;
        let fallback: BTreeSet<_> = selection
            .iter()
            .copied()
            .filter(|number| !native.contains_key(number))
            .collect();
        let paths = if fallback.is_empty() {
            Vec::new()
        } else {
            revayat_ingest::render_pdf_selection(
                &args.input,
                &pages_dir,
                args.dpi,
                Some(&fallback),
            )?
        };
        let mut rendered = fallback
            .into_iter()
            .zip(paths)
            .collect::<std::collections::BTreeMap<_, _>>();
        selection
            .into_iter()
            .map(|number| {
                if let Some(path) = native.remove(&number) {
                    Ok((number, path, RasterBasis::NativePdfImage))
                } else {
                    let path = rendered
                        .remove(&number)
                        .context("missing OCR raster for a selected PDF page")?;
                    Ok((number, path, RasterBasis::RenderedPdfPage))
                }
            })
            .collect::<Result<_>>()?
    } else {
        vec![(1, args.input.clone(), RasterBasis::SourceImage)]
    };

    let mut pages = Vec::with_capacity(image_paths.len());
    let mut layout = Vec::with_capacity(image_paths.len());
    let mut remaining = revayat_ingest::MAX_OCR_BYTES;
    for (number, image_path, basis) in &image_paths {
        let raster_sha256 = revayat_core::sha256_file(image_path)?;
        let mut page = run_tesseract_tsv(image_path, &args.lang, 120)?;
        page.page_number = *number;
        let mut analysis = scan_layout(image_path, &page, *basis)?;
        if analysis.raster_sha256 != raster_sha256 {
            bail!("OCR raster changed while recognition was running for page {number}");
        }
        if is_pdf {
            analysis.review_image = Some(
                image_path
                    .strip_prefix(&args.out)?
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
        revayat_ingest::charge_ocr_sidecar(&mut remaining, &(&page, &analysis))?;
        layout.push(analysis);
        pages.push(page);
    }
    if revayat_core::sha256_file(&args.input)? != source_sha256 {
        bail!("OCR source changed while recognition was running");
    }

    let sidecar_path = args.out.join("ocr_sidecar.json");
    let sidecar = serde_json::json!({
        "schema": "revayat-novel/ocr-sidecar@2",
        "recognition": "tesseract-tsv",
        "source_sha256": source_sha256,
        "language": args.lang,
        "raster_dpi": is_pdf.then_some(args.dpi),
        "pages": pages,
        "layout": layout,
    });
    revayat_ingest::publish_ocr_sidecar(&sidecar_path, &sidecar, revayat_ingest::MAX_OCR_BYTES)
        .with_context(|| format!("write {}", sidecar_path.display()))?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "sidecar": sidecar_path,
                "pages": pages.len(),
            }))?
        );
    } else {
        println!(
            "Wrote OCR sidecar ({} pages) -> {}",
            pages.len(),
            sidecar_path.display()
        );
    }
    Ok(0)
}

fn read_plain_text(path: &std::path::Path) -> Result<BookDocument> {
    let raw = revayat_ingest::read_utf8_text(path)
        .with_context(|| format!("read UTF-8 text file {}", path.display()))?;
    let title = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Book")
        .to_string();
    let normalized = raw.replace("\r\n", "\n").replace('\r', "\n");
    let mut blocks = Vec::new();
    for (idx, para) in normalized.split("\n\n").enumerate() {
        let trimmed = para.trim();
        if trimmed.is_empty() {
            continue;
        }
        blocks.push(Block::Paragraph {
            page_break_before: None,
            id: format!("p{:04}", idx + 1),
            runs: vec![TextRun {
                text: trimmed.to_string(),
                ..TextRun::default()
            }],
            style: None,
            align: None,
            rtl: revayat_core::has_persian(trimmed),
        });
    }
    Ok(BookDocument {
        schema_version: BOOK_SCHEMA_VERSION,
        source_format: SourceFormat::Text,
        source_sha256: sha256_bytes(raw.as_bytes()),
        title: title.clone(),
        language: "en".into(),
        page_geometry: PageGeometry::default(),
        mirror_margins: false,
        sections: Vec::new(),
        chapters: vec![Chapter {
            id: "ch0001".into(),
            index: 1,
            title,
            blocks,
            provenance: None,
        }],
        footnotes: Vec::new(),
        assets: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chapter_enumeration_case() {
        let Err(error) = html_chapters(
            [
                Ok(PathBuf::from("a.html")),
                Err(std::io::Error::other("entry unreadable")),
                Ok(PathBuf::from("b.html")),
            ]
            .into_iter(),
            Path::new("chapters"),
        ) else {
            panic!("enumeration must fail before import");
        };
        assert!(format!("{error:#}").contains("entry unreadable"));
        assert!(error.to_string().contains("chapters"));
    }
}
