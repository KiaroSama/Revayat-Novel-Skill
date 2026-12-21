use std::{
    fs,
    path::{Path, PathBuf},
};

use revayat_core::{BOOK_FILENAME, BookLock, load_book};

use super::{
    CHUNKS_DIR, ChunkBudget, MANIFEST_FILENAME, WorksheetManifest, build_worksheets_with_prompt,
};
use crate::{PipelineError, error::io_error, prompt::PromptOptions, storage};

const LOCATION: &str = "chunk-location.json";

fn canonical(path: &Path) -> Result<PathBuf, PipelineError> {
    fs::canonicalize(path).map_err(|error| io_error("resolve", path, error))
}

fn manifest_exists(dir: &Path) -> Result<bool, PipelineError> {
    let path = dir.join(MANIFEST_FILENAME);
    path.try_exists()
        .map_err(|error| io_error("check", &path, error))
}

fn binding(work: &Path) -> Result<Option<PathBuf>, PipelineError> {
    match storage::read_json::<PathBuf>(&work.join(LOCATION)) {
        Ok(path) => Ok(Some(work.join(path))),
        Err(PipelineError::Missing(_)) => Ok(None),
        Err(error) => Err(error),
    }
}

fn competing(directory: &Path, other: &Path) -> PipelineError {
    PipelineError::Workflow(format!(
        "competing chunk directories {} and {}",
        directory.display(),
        other.display()
    ))
}

pub(crate) fn lock_work_chunks(work: &Path) -> Result<BookLock, PipelineError> {
    Ok(BookLock::acquire(work.join(LOCATION))?)
}

pub fn resolve_chunk_dir(work: &Path, requested: Option<&Path>) -> Result<PathBuf, PipelineError> {
    let default = work.join(CHUNKS_DIR);
    if let Some(bound) = binding(work)? {
        if !manifest_exists(&bound)? {
            return Err(PipelineError::Missing(bound.join(MANIFEST_FILENAME)));
        }
        let bound = canonical(&bound)?;
        if manifest_exists(&default)? && canonical(&default)? != bound {
            return Err(competing(&bound, &default));
        }
        if let Some(requested) = requested
            && canonical(requested)? != bound
        {
            return Err(competing(&bound, requested));
        }
        return Ok(bound);
    }
    if let Some(requested) = requested {
        if manifest_exists(&default)? && canonical(&default)? != canonical(requested)? {
            return Err(competing(&default, requested));
        }
        return Ok(requested.into());
    }
    Ok(default)
}

pub fn build_work_worksheets(
    work: &Path,
    requested: Option<&Path>,
    budget: ChunkBudget,
    options: &PromptOptions,
) -> Result<(PathBuf, WorksheetManifest), PipelineError> {
    let _lock = lock_work_chunks(work)?;
    let book = load_book(work.join(BOOK_FILENAME))?;
    let path = resolve_chunk_dir(work, requested)?;
    let manifest = build_worksheets_with_prompt(&book, &path, budget, options)?;
    if requested.is_some() && binding(work)?.is_none() {
        let work_root = canonical(work)?;
        let directory = canonical(&path)?;
        let default = work_root.join(CHUNKS_DIR);
        if !manifest_exists(&default)? || canonical(&default)? != directory {
            storage::write_json(
                &work.join(LOCATION),
                &directory.strip_prefix(&work_root).unwrap_or(&directory),
            )?;
        }
    }
    Ok((path, manifest))
}
