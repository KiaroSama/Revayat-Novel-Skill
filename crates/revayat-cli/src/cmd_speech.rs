use std::path::PathBuf;

use anyhow::Result;
use clap::Subcommand;
use revayat_pipeline::speech;

#[derive(Subcommand)]
pub enum SpeechReviewCmd {
    /// Print the book-bound view of speech and thought candidates as JSON
    View { work: PathBuf },
    /// Save the reviewer's classifications for the current book revision
    Record {
        work: PathBuf,
        #[arg(long)]
        review: PathBuf,
    },
    /// Check whether a saved review is current and fully classified
    Status { work: PathBuf },
}

pub fn run(cmd: SpeechReviewCmd) -> Result<u8> {
    match cmd {
        SpeechReviewCmd::View { work } => {
            println!("{}", serde_json::to_string_pretty(&speech::view(&work)?)?);
        }
        SpeechReviewCmd::Record { work, review } => {
            println!(
                "{}",
                serde_json::to_string_pretty(&speech::record(&work, &review)?)?
            );
        }
        SpeechReviewCmd::Status { work } => {
            let status = speech::status(&work)?;
            println!("{}", serde_json::to_string_pretty(&status)?);
            return Ok(u8::from(status.unknown != 0));
        }
    }
    Ok(0)
}
