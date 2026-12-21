#![forbid(unsafe_code)]

mod cmd_edition;
mod cmd_ingest;
mod cmd_meta;
mod cmd_persian;
mod cmd_pipeline;
mod cmd_speech;

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::Result;
use clap::{Parser, Subcommand};
use revayat_core::{LogLevel, RunLog};

#[derive(Parser)]
#[command(
    name = "revayat-novel",
    version,
    about = "Pure-Rust book translation, Persian typography, OOXML/DOCX builder, and multi-agent pipeline CLI"
)]
struct Cli {
    /// Use portable CPU processing or accelerate scan and render pixels on hardware.
    #[arg(long, global = true, default_value = "cpu", value_parser = ["cpu", "gpu"])]
    device: String,

    /// Optional directory for structured UTC operational logs (creates logs/<component>_*_UTC.log)
    #[arg(long, global = true)]
    log_dir: Option<PathBuf>,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Extract PDF/EPUB/DOCX/HTML into Book IR + lossless assets
    Extract(cmd_ingest::ExtractArgs),
    /// Fetch and sanitize a web novel chapter via rustls + scraper
    WebImport(cmd_ingest::WebImportArgs),
    /// Survey, clean, or preview scanned book rasters
    CleanScan {
        #[command(subcommand)]
        cmd: cmd_ingest::CleanScanCmd,
    },
    /// Run optional external tesseract OCR or MinerU JSON import into a sidecar
    OcrSidecar(cmd_ingest::OcrSidecarArgs),
    /// Manage locked names and terms glossary
    Glossary {
        #[command(subcommand)]
        cmd: cmd_persian::GlossaryCmd,
    },
    /// Partition Book IR into bounded translation worksheets
    Chunk {
        #[command(subcommand)]
        cmd: cmd_pipeline::ChunkCmd,
    },
    /// Parallel shard and multi-book batch orchestration
    Batch {
        #[command(subcommand)]
        cmd: cmd_pipeline::BatchCmd,
    },
    /// Page-by-page translation and review lifecycle
    Pages {
        #[command(subcommand)]
        cmd: cmd_pipeline::PagesCmd,
    },
    /// Atomically merge translated worksheets into Book IR
    Merge(cmd_pipeline::MergeArgs),
    /// Build RTL Persian DOCX with bundled/embedded Vazirmatn and lossless images
    Build(cmd_pipeline::BuildArgs),
    /// Persian book typography and bidi isolation linter/fixer
    Falint {
        #[command(subcommand)]
        cmd: cmd_persian::FalintCmd,
    },
    /// Natural Persian fluency editorial pass
    Fluency {
        #[command(subcommand)]
        cmd: cmd_pipeline::FluencyCmd,
    },
    /// Review candidate dialogue and direct thoughts in context
    SpeechReview {
        #[command(subcommand)]
        cmd: cmd_speech::SpeechReviewCmd,
    },
    /// Source-to-target meaning fidelity verification pass
    Meaning {
        #[command(subcommand)]
        cmd: cmd_pipeline::MeaningCmd,
    },
    /// End-to-end book and DOCX quality gates
    Qa {
        #[command(subcommand)]
        cmd: cmd_pipeline::QaCmd,
    },
    /// OOXML/RTL/font/image/table/footnote verification
    DocQa {
        #[command(subcommand)]
        cmd: cmd_pipeline::DocQaCmd,
    },
    /// Compare rendered source and target PNGs for visual regressions
    RenderQa(cmd_pipeline::RenderQaArgs),
    /// Prepare or verify an independent reading PDF review
    EditionPdf {
        #[command(subcommand)]
        cmd: cmd_edition::EditionPdfCmd,
    },
    /// Render DOCX to PDF using optional LibreOffice or Microsoft Word
    Wordrender(cmd_pipeline::WordRenderArgs),
    /// Inspect binary health, bundled Vazirmatn fonts, manifests, and optional tools
    Doctor(cmd_pipeline::DoctorArgs),
    /// Standalone Persian mechanics and style linter
    PersianLint(cmd_persian::PersianLintArgs),
    /// Persian idiom and glossary lookup
    PersianLookup(cmd_persian::PersianLookupArgs),
    /// Recoverable atomic multi-agent skill and binary installer
    Install(cmd_meta::InstallArgs),
    /// Score the 28-case evaluation benchmark
    EvalScore(cmd_meta::EvalScoreArgs),
    /// Evaluation adjudication workflow
    EvalAdjudicate {
        #[command(subcommand)]
        cmd: cmd_meta::EvalAdjudicateCmd,
    },
}

fn command_name(cmd: &Command) -> &'static str {
    match cmd {
        Command::Extract(_) => "extract",
        Command::WebImport(_) => "web-import",
        Command::CleanScan { .. } => "clean-scan",
        Command::OcrSidecar(_) => "ocr-sidecar",
        Command::Glossary { .. } => "glossary",
        Command::Chunk { .. } => "chunk",
        Command::Batch { .. } => "batch",
        Command::Pages { .. } => "pages",
        Command::Merge(_) => "merge",
        Command::Build(_) => "build",
        Command::Falint { .. } => "falint",
        Command::Fluency { .. } => "fluency",
        Command::SpeechReview { .. } => "speech-review",
        Command::Meaning { .. } => "meaning",
        Command::Qa { .. } => "qa",
        Command::DocQa { .. } => "doc-qa",
        Command::RenderQa(_) => "render-qa",
        Command::EditionPdf { .. } => "edition-pdf",
        Command::Wordrender(_) => "wordrender",
        Command::Doctor(_) => "doctor",
        Command::PersianLint(_) => "persian-lint",
        Command::PersianLookup(_) => "persian-lookup",
        Command::Install(_) => "install",
        Command::EvalScore(_) => "eval-score",
        Command::EvalAdjudicate { .. } => "eval-adjudicate",
    }
}

fn open_log(explicit: Option<&Path>) -> Option<RunLog> {
    match RunLog::create(explicit?, "revayat-novel") {
        Ok(log) => Some(log),
        Err(_) => {
            warn_log_failure();
            None
        }
    }
}

fn warn_log_failure() {
    eprintln!("warning: requested operational log could not be written");
}

fn record_log(log: &mut Option<RunLog>, level: LogLevel, message: std::fmt::Arguments<'_>) {
    if let Some(logger) = log.as_mut()
        && logger.log(level, &message.to_string()).is_err()
    {
        warn_log_failure();
        *log = None;
    }
}

fn dispatch(command: Command) -> Result<u8> {
    match command {
        Command::Extract(args) => cmd_ingest::run_extract(args),
        Command::WebImport(args) => cmd_ingest::run_web_import(args),
        Command::CleanScan { cmd } => cmd_ingest::run_clean_scan(cmd),
        Command::OcrSidecar(args) => cmd_ingest::run_ocr_sidecar(args),
        Command::Glossary { cmd } => cmd_persian::run_glossary(cmd),
        Command::Chunk { cmd } => cmd_pipeline::run_chunk(cmd),
        Command::Batch { cmd } => cmd_pipeline::run_batch(cmd),
        Command::Pages { cmd } => cmd_pipeline::run_pages(cmd),
        Command::Merge(args) => cmd_pipeline::run_merge(args),
        Command::Build(args) => cmd_pipeline::run_build(args),
        Command::Falint { cmd } => cmd_persian::run_falint(cmd),
        Command::Fluency { cmd } => cmd_pipeline::run_fluency(cmd),
        Command::SpeechReview { cmd } => cmd_speech::run(cmd),
        Command::Meaning { cmd } => cmd_pipeline::run_meaning(cmd),
        Command::Qa { cmd } => cmd_pipeline::run_qa(cmd),
        Command::DocQa { cmd } => cmd_pipeline::run_doc_qa(cmd),
        Command::RenderQa(args) => cmd_pipeline::run_render_qa(args),
        Command::EditionPdf { cmd } => cmd_edition::run(cmd),
        Command::Wordrender(args) => cmd_pipeline::run_wordrender(args),
        Command::Doctor(args) => cmd_pipeline::run_doctor_cmd(args),
        Command::PersianLint(args) => cmd_persian::run_persian_lint(args),
        Command::PersianLookup(args) => cmd_persian::run_persian_lookup(args),
        Command::Install(args) => cmd_meta::run_install(args),
        Command::EvalScore(args) => cmd_meta::run_eval_score(args),
        Command::EvalAdjudicate { cmd } => cmd_meta::run_eval_adjudicate(cmd),
    }
}

fn log_error_code(error: &anyhow::Error) -> &'static str {
    use revayat_pipeline::PipelineError;

    match error.downcast_ref::<PipelineError>() {
        Some(PipelineError::Worksheet(_) | PipelineError::Budget(_)) => "worksheet",
        Some(
            PipelineError::Workflow(_) | PipelineError::Duplicate(_) | PipelineError::Stale(_),
        ) => "workflow",
        _ if error.chain().any(|cause| cause.is::<std::io::Error>()) => "io",
        _ => "command",
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.device == "gpu"
        && let Err(reason) = revayat_ingest::compute::enable_gpu()
    {
        eprintln!("{reason}");
        return ExitCode::FAILURE;
    }
    let sub = command_name(&cli.command);
    let mut log = open_log(cli.log_dir.as_deref());
    record_log(
        &mut log,
        LogLevel::Info,
        format_args!("command_start command={sub}"),
    );

    match dispatch(cli.command) {
        Ok(code) => {
            record_log(
                &mut log,
                LogLevel::Info,
                format_args!("command_exit command={sub} exit_code={code}"),
            );
            ExitCode::from(code)
        }
        Err(err) => {
            let msg = format!("{err:#}");
            let code = log_error_code(&err);
            record_log(
                &mut log,
                LogLevel::Error,
                format_args!("command_failed command={sub} error_code={code}"),
            );
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::log_error_code;
    use revayat_pipeline::PipelineError;

    #[test]
    fn rejected_input_uses_fixed_log_codes() {
        for (error, code) in [
            (
                PipelineError::Workflow("locked phrase".into()).into(),
                "workflow",
            ),
            (
                PipelineError::Worksheet("invalid phrase".into()).into(),
                "worksheet",
            ),
            (std::io::Error::other("sample path").into(), "io"),
            (anyhow::anyhow!("unclassified failure"), "command"),
        ] {
            assert_eq!(log_error_code(&error), code);
        }
    }
}
