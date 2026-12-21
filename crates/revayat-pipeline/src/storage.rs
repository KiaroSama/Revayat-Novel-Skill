use std::{fs, io::ErrorKind, path::Path};

use revayat_core::{BookDocument, CoreError, atomic_write, update_book};
use serde::{Serialize, de::DeserializeOwned};

use crate::{PipelineError, error::io_error};

pub(crate) fn read(path: &Path) -> Result<Vec<u8>, PipelineError> {
    fs::read(path).map_err(|error| {
        if error.kind() == ErrorKind::NotFound {
            PipelineError::Missing(path.into())
        } else {
            io_error("read", path, error)
        }
    })
}

pub(crate) fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, PipelineError> {
    Ok(serde_json::from_slice(&read(path)?)?)
}

pub(crate) fn write_json(path: &Path, value: &impl Serialize) -> Result<(), PipelineError> {
    let mut bytes = serde_json::to_vec_pretty(value)?;
    bytes.push(b'\n');
    write(path, &bytes)
}

pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<(), PipelineError> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    create_dir(parent)?;
    atomic_write(path, bytes).map_err(|error| match error {
        CoreError::Io {
            operation,
            path,
            source,
        } => io_error(operation, &path, source),
        error => error.into(),
    })
}

pub(crate) fn create_dir(path: &Path) -> Result<(), PipelineError> {
    fs::create_dir_all(path).map_err(|err| io_error("create directory", path, err))
}

// Keep the typed pipeline refusal while using the shared book transaction.
pub(crate) fn edit_book<T>(
    path: &Path,
    edit: impl FnOnce(&mut BookDocument) -> Result<T, PipelineError>,
) -> Result<T, PipelineError> {
    let mut refusal = None;
    let result = update_book(path, |book| {
        edit(book).map_err(|error| {
            let detail = error.to_string();
            refusal = Some(error);
            CoreError::InvalidBook(detail)
        })
    });
    match refusal {
        Some(error) => Err(error),
        None => Ok(result?),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_reports_real_io_errors_and_preserves_failed_destination()
    -> Result<(), Box<dyn std::error::Error>> {
        let root = tempfile::tempdir()?;
        let destination = root.path().join("destination");
        fs::create_dir(&destination)?;
        let existing = destination.join("existing.txt");
        fs::write(&existing, b"keep this")?;
        assert!(matches!(read(&destination), Err(PipelineError::Io { .. })));
        assert!(matches!(
            write(&destination, b"replacement"),
            Err(PipelineError::Io {
                operation: "replace",
                ..
            })
        ));
        assert_eq!(fs::read(&existing)?, b"keep this");
        assert_eq!(fs::read_dir(root.path())?.count(), 1);
        assert!(matches!(
            write(&existing.join("file"), b"cannot write"),
            Err(PipelineError::Io {
                operation: "create directory",
                ..
            })
        ));
        assert!(matches!(
            read_json::<u32>(&existing),
            Err(PipelineError::Json(_))
        ));
        Ok(())
    }
}
