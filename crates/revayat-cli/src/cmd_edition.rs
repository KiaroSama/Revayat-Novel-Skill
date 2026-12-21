use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Subcommand};
use revayat_pipeline::stages::{check_edition, prepare_edition, record_edition};

#[derive(Args)]
pub struct EditionFiles {
    work: PathBuf,
    #[arg(long)]
    docx: PathBuf,
    #[arg(long)]
    pdf: PathBuf,
}

#[derive(Subcommand)]
pub enum EditionPdfCmd {
    /// Render and describe a reading PDF for an independent reviewer
    Prepare {
        #[command(flatten)]
        files: EditionFiles,
        /// Raster review directory inside the PDF directory
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 120.0)]
        dpi: f32,
    },
    /// Verify and record the review JSON for this reading PDF
    Record {
        work: PathBuf,
        #[arg(long)]
        review: PathBuf,
    },
    /// Verify that the exact approved DOCX and reading PDF still match the review
    Check {
        #[command(flatten)]
        files: EditionFiles,
    },
}

pub fn run(cmd: EditionPdfCmd) -> Result<u8> {
    let output = match cmd {
        EditionPdfCmd::Prepare { files, out, dpi } => serde_json::to_value(prepare_edition(
            &files.work,
            &files.docx,
            &files.pdf,
            &out,
            dpi,
        )?)?,
        EditionPdfCmd::Record { work, review } => {
            let receipt = record_edition(&work, &review)?;
            serde_json::json!({"pdf": "approved", "receipt": receipt})
        }
        EditionPdfCmd::Check { files } => {
            let review = check_edition(&files.work, &files.docx, &files.pdf)?;
            serde_json::json!({"pdf": "approved", "review": review})
        }
    };
    println!("{}", serde_json::to_string_pretty(&output)?);
    Ok(0)
}
