use std::{fs, path::PathBuf, time::Duration};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use revayat_core::{BOOK_FILENAME, Finding, Severity, load_book};
use revayat_ooxml::BuildOptions;
use revayat_pipeline::{
    batch,
    chunk::{ChunkBudget, build_work_worksheets, chunk_status, resolve_chunk_dir},
    editorial::{FluencyEdit, ReviewClaims, fluency, meaning},
    merge::merge_work_dir,
    pages::{self, VisualReview},
    prompt::PromptOptions,
    qa::qa_work_dir,
    render::wordrender,
    run_doctor,
    stages::{EvidenceFile, StageEvidence},
};

mod render_qa;
mod validation;

#[derive(Args)]
pub struct PromptArgs {
    /// Use the approved glossary JSON as a worksheet dependency
    #[arg(long)]
    glossary: Option<PathBuf>,
    /// Use the UTF-8 voice brief as a worksheet dependency
    #[arg(long)]
    voice: Option<PathBuf>,
    /// Include this many adjacent source excerpts on either side, from 0 to 3
    #[arg(long, default_value_t = 0)]
    neighbors: u8,
    /// Maximum characters in the worksheet and reserved reply envelope
    #[arg(long, default_value_t = 6000)]
    max_chars: usize,
}

impl PromptArgs {
    fn split(self, max_tokens: usize) -> (PromptOptions, ChunkBudget) {
        (
            PromptOptions {
                glossary: self.glossary,
                voice: self.voice,
                neighbors: self.neighbors,
            },
            ChunkBudget {
                max_chars: self.max_chars,
                max_tokens,
            },
        )
    }
}

#[derive(Subcommand)]
pub enum ChunkCmd {
    /// Partition book.json into bounded translation worksheets
    Build {
        work: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        #[arg(long, default_value_t = 3500)]
        max_tokens: usize,
        #[command(flatten)]
        prompt: PromptArgs,
        #[arg(long)]
        json: bool,
    },
    /// Report translation worksheet progress
    Status {
        work: PathBuf,
        #[arg(long)]
        dir: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum BatchCmd {
    /// Partition a large book into parallel agent shards
    PlanShards {
        work: PathBuf,
        #[arg(long, default_value_t = 24000)]
        max_chars: usize,
        #[arg(long)]
        json: bool,
    },
    /// Merge completed parallel shards back into the parent Book IR
    MergeShards {
        work: PathBuf,
        #[arg(long = "shard", required = true)]
        shards: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Create a multi-book batch plan across independent book directories
    PlanBooks {
        #[arg(long = "book", required = true)]
        books: Vec<PathBuf>,
        #[arg(long)]
        out: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum PagesCmd {
    /// Build page-by-page translation jobs
    Build {
        work: PathBuf,
        #[arg(long, default_value_t = 3500)]
        max_tokens: usize,
        #[command(flatten)]
        prompt: PromptArgs,
    },
    /// Show page-by-page status
    Status { work: PathBuf },
    /// Show next actionable page job
    Next { work: PathBuf },
    /// Merge a translated page into Book IR
    Merge { work: PathBuf, page: u32 },
    /// Build a single-page preview DOCX
    Preview { work: PathBuf, page: u32 },
    /// Render and compare the manifested source and the page-local preview
    Render {
        work: PathBuf,
        page: u32,
        #[arg(long, default_value_t = 120)]
        timeout: u64,
    },
    /// Record visual review findings for a page
    Review {
        work: PathBuf,
        page: u32,
        #[arg(long)]
        verdict: PathBuf,
    },
    /// Accept a reviewed page
    Accept { work: PathBuf, page: u32 },
    /// Record checked evidence for a translation stage
    RecordStage { work: PathBuf, evidence: PathBuf },
}

#[derive(Args)]
pub struct MergeArgs {
    pub work: PathBuf,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct BuildArgs {
    pub work: PathBuf,
    #[arg(long)]
    pub out: PathBuf,
    #[arg(long)]
    pub no_toc: bool,
    /// Disable generated page numbers for books without authored sections.
    #[arg(long)]
    pub no_page_numbers: bool,
    /// Set the first header for books without authored sections, or repeat the authored value.
    #[arg(long)]
    pub header: Option<String>,
    /// Set the first footer for books without authored sections, or repeat the authored value.
    #[arg(long)]
    pub footer: Option<String>,
    /// Use the approved font-profile.json in this work directory.
    #[arg(long)]
    pub font_profile: bool,
    /// Use the approved illustration-profile.json in this work directory.
    #[arg(long)]
    pub illustration_profile: bool,
    #[arg(long)]
    pub json: bool,
}

#[derive(Subcommand)]
pub enum FluencyCmd {
    Sheets {
        work: PathBuf,
        #[arg(long = "lock")]
        locked_terms: Vec<String>,
    },
    Record {
        work: PathBuf,
        #[arg(long)]
        claims: PathBuf,
        #[arg(long)]
        edits: PathBuf,
    },
    Apply {
        work: PathBuf,
    },
    Status {
        work: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum MeaningCmd {
    Sheets {
        work: PathBuf,
    },
    Record {
        work: PathBuf,
        #[arg(long)]
        claims: PathBuf,
        #[arg(long)]
        findings: PathBuf,
    },
    Status {
        work: PathBuf,
    },
}

#[derive(Subcommand)]
pub enum QaCmd {
    /// Run Book IR structural and textual quality checks
    Check {
        work: PathBuf,
        #[arg(long)]
        json: bool,
    },
    /// Check the DOCX package. Use doc-qa check --work for final delivery.
    Docx {
        docx: PathBuf,
        /// Compare the package's structural content with this Book IR working directory
        #[arg(long)]
        work: Option<PathBuf>,
        /// Require the approved font profile stamp in the package.
        #[arg(long, requires = "work")]
        font_profile: bool,
        /// Require the approved illustration profile stamp in the package.
        #[arg(long, requires = "work")]
        illustration_profile: bool,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand)]
pub enum DocQaCmd {
    /// Check the DOCX package and verify delivery when --work is supplied
    Check {
        docx: PathBuf,
        /// Require current sign-off and the exact reviewed document revision for this work
        #[arg(long)]
        work: Option<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    Review {
        docx: PathBuf,
        #[arg(long)]
        work: PathBuf,
        #[arg(long)]
        evidence: PathBuf,
        #[arg(long)]
        json: bool,
    },
}

#[derive(Args)]
pub struct RenderQaArgs {
    /// Optional built DOCX to render via LibreOffice/Word and rasterize with pure-Rust hayro
    #[arg(required_unless_present = "source", requires = "out", conflicts_with_all = ["target", "diff"])]
    pub docx: Option<PathBuf>,
    /// Output directory for rendered PNGs and visual diff artifacts (required in DOCX mode)
    #[arg(long, requires = "docx", conflicts_with = "target")]
    pub out: Option<PathBuf>,
    /// Load the Book IR and font profile for a profiled Word edition.
    #[arg(long, requires = "docx")]
    pub work: Option<PathBuf>,
    /// Source reference PDF (optional in DOCX mode) or reference PNG (in PNG pair mode)
    #[arg(long, required_unless_present = "docx")]
    pub source: Option<PathBuf>,
    /// Target rendered PNG (in PNG pair mode)
    #[arg(long, required_unless_present = "docx")]
    pub target: Option<PathBuf>,
    /// Optional diff PNG output path (in PNG pair mode)
    #[arg(long)]
    pub diff: Option<PathBuf>,
    /// Render DPI for pure-Rust hayro PDF rasterization
    #[arg(long, default_value_t = 150.0)]
    pub dpi: f32,
    /// Timeout in seconds for optional Word/LibreOffice rendering
    #[arg(long, default_value_t = 120)]
    pub timeout: u64,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct WordRenderArgs {
    pub docx: PathBuf,
    #[arg(long)]
    pub out: PathBuf,
    #[arg(long, default_value_t = 120)]
    pub timeout: u64,
    #[arg(long)]
    pub json: bool,
}

#[derive(Args)]
pub struct DoctorArgs {
    /// Compare the embedded logo with an original PNG.
    #[arg(long)]
    pub verify_logo: Option<PathBuf>,
    /// Require the installed fonts, workflow guides, and applicable host manifests to be valid
    #[arg(long)]
    pub verify_package: bool,
    /// Emit machine-readable JSON output
    #[arg(long)]
    pub json: bool,
    /// Optional repo or skill root directory to inspect
    #[arg(long)]
    pub root: Option<PathBuf>,
}

pub fn run_chunk(cmd: ChunkCmd) -> Result<u8> {
    match cmd {
        ChunkCmd::Build {
            work,
            out,
            max_tokens,
            prompt,
            json,
        } => {
            let (options, budget) = prompt.split(max_tokens);
            let (out_dir, manifest) =
                build_work_worksheets(&work, out.as_deref(), budget, &options)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!(
                    "Built {} worksheets in {}",
                    manifest.sheets.len(),
                    out_dir.display()
                );
            }
        }
        ChunkCmd::Status { work, dir, json } => {
            let book = load_book(work.join(BOOK_FILENAME))?;
            let target = resolve_chunk_dir(&work, dir.as_deref())?;
            let status = chunk_status(&book, &target)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&status)?);
            } else {
                println!(
                    "Worksheets: {} answered, {} merged, {} pending, {} invalid",
                    status.answered, status.merged, status.pending, status.invalid
                );
            }
        }
    }
    Ok(0)
}

pub fn run_batch(cmd: BatchCmd) -> Result<u8> {
    match cmd {
        BatchCmd::PlanShards {
            work,
            max_chars,
            json,
        } => {
            let book = load_book(work.join(BOOK_FILENAME))?;
            let manifest = batch::plan_shards(&book, &work, max_chars)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!(
                    "Planned {} parallel shards in {}",
                    manifest.shards.len(),
                    work.display()
                );
            }
        }
        BatchCmd::MergeShards { work, shards, json } => {
            let report = batch::merge_shards(&work, &shards)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("Merged {} shards into {}", shards.len(), work.display());
            }
        }
        BatchCmd::PlanBooks { books, out, json } => {
            let manifest = batch::plan_books(&books, &out)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&manifest)?);
            } else {
                println!(
                    "Planned {} books in {}",
                    manifest.shards.len(),
                    out.display()
                );
            }
        }
    }
    Ok(0)
}

pub fn run_pages(cmd: PagesCmd) -> Result<u8> {
    match cmd {
        PagesCmd::Build {
            work,
            max_tokens,
            prompt,
        } => {
            let (options, budget) = prompt.split(max_tokens);
            let plan = pages::build_with_prompt(&work, budget, &options)?;
            println!("{}", serde_json::to_string_pretty(&plan)?);
        }
        PagesCmd::Status { work } => {
            println!("{}", serde_json::to_string_pretty(&pages::status(&work)?)?);
        }
        PagesCmd::Next { work } => {
            println!("{}", serde_json::to_string_pretty(&pages::next(&work)?)?);
        }
        PagesCmd::Merge { work, page } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&pages::merge(&work, page)?)?
            );
        }
        PagesCmd::Preview { work, page } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&pages::preview(&work, page)?)?
            );
        }
        PagesCmd::Render {
            work,
            page,
            timeout,
        } => {
            let report = pages::render(&work, page, Duration::from_secs(timeout))?;
            println!("{}", serde_json::to_string_pretty(&report)?);
            return Ok(u8::from(!report.findings.is_empty()));
        }
        PagesCmd::Review {
            work,
            page,
            verdict,
        } => {
            let raw = fs::read_to_string(&verdict)
                .with_context(|| format!("read visual review {}", verdict.display()))?;
            let review: VisualReview = serde_json::from_str(&raw)?;
            let result = pages::review(&work, page, &review)?;
            println!("{}", serde_json::to_string_pretty(&result)?);
            return Ok(u8::from(result != revayat_core::PageState::QaPassed));
        }
        PagesCmd::Accept { work, page } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&pages::accept(&work, page)?)?
            );
        }
        PagesCmd::RecordStage { work, evidence } => {
            let stage: StageEvidence = serde_json::from_slice(&fs::read(&evidence)?)?;
            pages::record_stage(&work, stage.stage, &evidence, 0)?;
        }
    }
    Ok(0)
}

pub fn run_merge(args: MergeArgs) -> Result<u8> {
    let report = merge_work_dir(&args.work)?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Merged worksheets into {}", args.work.display());
    }
    Ok(0)
}

pub fn run_build(args: BuildArgs) -> Result<u8> {
    let work = args
        .work
        .canonicalize()
        .context("resolve build work directory")?;
    let book = load_book(work.join(BOOK_FILENAME))?;
    let options = BuildOptions {
        assets_dir: work.join("assets"),
        toc: !args.no_toc,
        page_numbers: !args.no_page_numbers,
        header: args.header,
        footer: args.footer,
    };
    let profile = validation::requested_font_profile(&work, args.font_profile)?;
    let illustrations = args
        .illustration_profile
        .then(|| revayat_pipeline::stages::load_illustration_profile(&work, &book))
        .transpose()?;
    let report = options.build_with_profiles(
        &book,
        &args.out,
        profile.as_ref(),
        illustrations.as_ref(),
        |out| validation::check_build_output(&work, &book, out),
    )?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!(
            "Built {} (sha256: {}, {} images, {} footnotes)",
            report.path.display(),
            report.sha256,
            report.images,
            report.footnotes
        );
    }
    Ok(0)
}

pub fn run_fluency(cmd: FluencyCmd) -> Result<u8> {
    match cmd {
        FluencyCmd::Sheets { work, locked_terms } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&fluency::sheets(&work, &locked_terms)?)?
            );
        }
        FluencyCmd::Record {
            work,
            claims,
            edits,
        } => {
            let raw = fs::read_to_string(&edits)
                .with_context(|| format!("read fluency edits {}", edits.display()))?;
            let parsed: Vec<FluencyEdit> = serde_json::from_str(&raw)?;
            let claims: ReviewClaims = serde_json::from_slice(&fs::read(&claims)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&fluency::record(&work, claims, parsed)?)?
            );
        }
        FluencyCmd::Apply { work } => {
            println!("{}", serde_json::to_string_pretty(&fluency::apply(&work)?)?);
        }
        FluencyCmd::Status { work } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&fluency::status(&work)?)?
            );
        }
    }
    Ok(0)
}

pub fn run_meaning(cmd: MeaningCmd) -> Result<u8> {
    match cmd {
        MeaningCmd::Sheets { work } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&meaning::sheets(&work)?)?
            );
        }
        MeaningCmd::Record {
            work,
            claims,
            findings,
        } => {
            let raw = fs::read_to_string(&findings)
                .with_context(|| format!("read meaning findings {}", findings.display()))?;
            let parsed: Vec<Finding> = serde_json::from_str(&raw)?;
            let claims: ReviewClaims = serde_json::from_slice(&fs::read(&claims)?)?;
            println!(
                "{}",
                serde_json::to_string_pretty(&meaning::record(&work, claims, parsed)?)?
            );
        }
        MeaningCmd::Status { work } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&meaning::status(&work)?)?
            );
        }
    }
    Ok(0)
}

pub fn run_qa(cmd: QaCmd) -> Result<u8> {
    match cmd {
        QaCmd::Check { work, json } => {
            let report = qa_work_dir(&work)?;
            let has_errors = report
                .report
                .findings
                .iter()
                .any(|f| f.severity == Severity::Error);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else {
                println!("QA findings: {}", report.report.findings.len());
            }
            Ok(if has_errors { 1 } else { 0 })
        }
        QaCmd::Docx {
            docx,
            work,
            json,
            font_profile,
            illustration_profile,
        } => run_docx_check(docx, work, json, font_profile, illustration_profile),
    }
}

pub fn run_doc_qa(cmd: DocQaCmd) -> Result<u8> {
    match cmd {
        DocQaCmd::Check { docx, work, json } => {
            if let Some(work) = &work {
                revayat_pipeline::stages::check_delivery_document(work, &docx)?;
            }
            run_docx_check(docx, work, json, false, false)
        }
        DocQaCmd::Review {
            docx,
            work,
            evidence,
            json,
        } => {
            let stage: StageEvidence = serde_json::from_slice(&fs::read(&evidence)?)?;
            if !matches!(
                stage.stage,
                revayat_core::TranslationStage::RecheckAndRepair
                    | revayat_core::TranslationStage::FinalReviewDelivery
            ) || stage.document.as_ref() != Some(&EvidenceFile::capture(&docx)?)
            {
                bail!("review evidence must identify the supplied DOCX and a visual review stage");
            }
            pages::record_stage(&work, stage.stage, &evidence, 0)?;
            run_docx_check(docx, Some(work), json, false, false)
        }
    }
}

fn run_docx_check(
    docx: PathBuf,
    work: Option<PathBuf>,
    json: bool,
    expect_fonts: bool,
    expect_illustrations: bool,
) -> Result<u8> {
    let profile = work
        .as_deref()
        .map(|work| {
            if expect_fonts {
                validation::requested_font_profile(work, true)
            } else {
                Ok(revayat_pipeline::stages::font_profile_for_document(
                    work, &docx,
                )?)
            }
        })
        .transpose()?
        .flatten();
    let book = match work.as_deref() {
        Some(dir) => Some(load_book(dir.join(BOOK_FILENAME))?),
        None => None,
    };
    let illustrations = work
        .as_deref()
        .zip(book.as_ref())
        .map(|(work, book)| {
            if expect_illustrations {
                revayat_pipeline::stages::load_illustration_profile(work, book).map(Some)
            } else {
                revayat_pipeline::stages::illustration_profile_for_document(work, book, &docx)
            }
        })
        .transpose()?
        .flatten();
    let report = revayat_ooxml::check_docx_with_profiles(
        &docx,
        book.as_ref(),
        profile.as_ref(),
        illustrations.as_ref(),
    )?;
    let has_errors = report
        .findings
        .iter()
        .any(|f| f.severity == Severity::Error);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else if report.findings.is_empty() {
        println!("OK: DOCX checks passed for {}", docx.display());
    } else {
        for f in &report.findings {
            println!("[{:?}] {}: {}", f.severity, f.code, f.detail);
        }
    }
    Ok(if has_errors { 1 } else { 0 })
}

pub fn run_render_qa(args: RenderQaArgs) -> Result<u8> {
    render_qa::run_render_qa(args)
}

pub fn run_wordrender(args: WordRenderArgs) -> Result<u8> {
    if args.timeout == 0 {
        bail!("timeout must be greater than zero");
    }
    let report = wordrender(&args.docx, &args.out, Duration::from_secs(args.timeout))?;
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("Rendered PDF -> {}", report.pdf.display());
    }
    Ok(0)
}

pub fn run_doctor_cmd(args: DoctorArgs) -> Result<u8> {
    if let Some(path) = args.verify_logo {
        anyhow::ensure!(
            std::fs::read(path)? == include_bytes!("../assets/Logo.png").as_slice(),
            "embedded logo mismatch"
        );
    }
    let report = run_doctor(args.root.as_deref());
    if args.json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("revayat-novel {} ({})", report.version, report.build_target);
        println!("requires_python: {}", report.requires_python);
        if let Some(root) = &report.skill_root {
            println!("skill_root: {}", root.display());
        }
        println!(
            "fonts: {}/{} present",
            report.fonts.values().filter(|&&ok| ok).count(),
            report.fonts.len()
        );
        println!(
            "manifests: {}/{} present",
            report.manifests.values().filter(|&&ok| ok).count(),
            report.manifests.len()
        );
        println!("package valid: {}", report.integrity.valid);
        for (tool, path) in &report.optional_tools {
            let status = if path.is_some() { "present" } else { "absent" };
            println!("{tool}: {status}");
        }
    }
    Ok(u8::from(args.verify_package && !report.integrity.valid))
}
