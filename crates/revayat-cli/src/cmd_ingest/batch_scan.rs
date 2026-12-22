use std::{
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, bail};
use clap::{Args, ValueEnum};
use revayat_ingest::{ScanSurvey, clean, preview, survey};
use serde::Serialize;

#[derive(Clone, Copy, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Run,
    Survey,
    Preview,
}

#[derive(Args)]
pub struct BatchArgs {
    /// Files in argument order or folders of images in filename order (one level)
    #[arg(required = true, num_args = 1.., value_name = "INPUT")]
    inputs: Vec<PathBuf>,
    /// Operation to perform on every image
    #[arg(long, value_enum, default_value = "run")]
    mode: Mode,
    /// New output directory for run or preview. Omit for survey
    #[arg(long)]
    out: Option<PathBuf>,
    /// Allow cleaning above the 6% colored-pixel limit
    #[arg(long)]
    force: bool,
    /// Whiten visible pixels at or above this brightness when cleanup runs
    #[arg(long)]
    threshold: Option<u8>,
    /// Print an ordered JSON report, including failures
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Item {
    index: usize,
    input: PathBuf,
    outputs: Vec<PathBuf>,
    survey: Option<ScanSurvey>,
    error: Option<String>,
}

#[derive(Serialize)]
struct Report {
    mode: Mode,
    succeeded: usize,
    failed: usize,
    items: Vec<Item>,
}

fn supported(path: &Path) -> bool {
    path.extension()
        .and_then(|s| s.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "tif" | "tiff" | "bmp"
            )
        })
}

// Snapshot the directory before creating any output, including when --out is inside it.
fn discover(inputs: &[PathBuf]) -> Result<Vec<Item>> {
    let mut pages = Vec::new();
    for input in inputs {
        if input.is_dir() {
            let mut files = Vec::new();
            for entry in fs::read_dir(input).with_context(|| format!("list {}", input.display()))? {
                let entry = entry?;
                if supported(&entry.path()) && entry.file_type()?.is_file() {
                    files.push(entry.path());
                }
            }
            files.sort();
            pages.extend(files);
        } else {
            pages.push(input.clone());
        }
    }
    if pages.is_empty() {
        bail!("no scan images found");
    }
    pages
        .into_iter()
        .enumerate()
        .map(|(position, input)| {
            if input.to_str().is_none() {
                bail!("scan input paths must be valid UTF-8");
            }
            // A missing explicit input must never become valid because an earlier page wrote it.
            let error = match fs::metadata(&input) {
                Ok(meta) if meta.is_file() => None,
                Ok(_) => Some("expected a regular image file".to_owned()),
                Err(err) => Some(err.to_string()),
            };
            Ok(Item {
                index: position + 1,
                input,
                outputs: Vec::new(),
                survey: None,
                error,
            })
        })
        .collect()
}

enum Destination {
    Survey,
    Run(PathBuf),
    Preview(PathBuf),
}

impl BatchArgs {
    fn destination(&self) -> Result<Destination> {
        if matches!(self.mode, Mode::Survey) {
            if self.out.is_some() || self.force || self.threshold.is_some() {
                bail!("survey does not accept --out, --force or --threshold");
            }
            return Ok(Destination::Survey);
        }
        let dir = self
            .out
            .as_ref()
            .context("--out is required for batch run and preview")?;
        if dir.to_str().is_none() {
            bail!("output path must be valid UTF-8");
        }
        if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
            fs::create_dir_all(parent)?;
        }
        fs::create_dir(dir)
            .with_context(|| format!("create a new output directory at {}", dir.display()))?;
        Ok(if matches!(self.mode, Mode::Preview) {
            Destination::Preview(dir.clone())
        } else {
            Destination::Run(dir.clone())
        })
    }

    fn process(&self, page: &mut Item, dest: &Destination) -> Result<()> {
        let input = &page.input;
        let index = page.index;
        match dest {
            Destination::Survey => page.survey = Some(survey(input)?),
            Destination::Run(dir) => {
                let path = dir.join(format!("{index:06}.png"));
                page.survey = Some(clean(input, &path, self.force, self.threshold)?);
                page.outputs.push(path);
            }
            Destination::Preview(dir) => {
                // Only expose a numbered pair after both files have been written.
                let stage = tempfile::tempdir_in(dir)?;
                let files = preview(input, stage.path(), self.force, self.threshold)?;
                let folder = dir.join(format!("{index:06}"));
                let outputs = files
                    .iter()
                    .map(|file| Ok(folder.join(file.file_name().context("missing preview name")?)))
                    .collect::<Result<Vec<_>>>()?;
                fs::rename(stage.path(), &folder)?;
                page.outputs = outputs;
            }
        }
        Ok(())
    }
}

fn print_item(item: &Item) {
    print!("[{}] {}", item.index, item.input.display());
    if let Some(err) = &item.error {
        println!(" failed: {err}");
        return;
    }
    if let Some(scan) = &item.survey {
        print!(
            " {}x{}, {:.2}% colored, cleaned={}",
            scan.width_px,
            scan.height_px,
            scan.colored_fraction * 100.0,
            scan.cleaned
        );
    }
    for output in &item.outputs {
        print!(" -> {}", output.display());
    }
    println!();
}

pub fn run(args: BatchArgs) -> Result<u8> {
    let mut items = discover(&args.inputs)?;
    let dest = args.destination()?;
    let mut failed = 0;
    for item in &mut items {
        if item.error.is_none()
            && let Err(err) = args.process(item, &dest)
        {
            item.error = Some(format!("{err:#}"));
        }
        failed += usize::from(item.error.is_some());
        if !args.json {
            print_item(item);
        }
    }
    let succeeded = items.len() - failed;
    if args.json {
        let report = Report {
            mode: args.mode,
            succeeded,
            failed,
            items,
        };
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        println!("{succeeded} succeeded, {failed} failed");
    }
    Ok(u8::from(failed > 0))
}
