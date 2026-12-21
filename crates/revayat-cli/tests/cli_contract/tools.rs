use super::*;

fn isolated_doctor(path: &Path, args: &[&str]) -> Result<std::process::Output, Box<dyn Error>> {
    let mut command = Command::new(bin());
    command.arg("doctor").args(args).env("PATH", path);
    for name in [
        "ProgramW6432",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "LOCALAPPDATA",
    ] {
        command.env_remove(name);
    }
    Ok(command.output()?)
}

#[test]
fn cli_tools_output_case() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = temp.path();
    let tool = path.join(if cfg!(windows) {
        "tesseract.exe"
    } else {
        "tesseract"
    });
    fs::write(
        &tool,
        "A placeholder the doctor should discover without executing.",
    )?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&tool, fs::Permissions::from_mode(0o755))?;
    }
    let machine = isolated_doctor(path, &["--json"])?;
    let text = isolated_doctor(path, &[])?;
    assert!(machine.status.success() && text.status.success());
    let report: Value = serde_json::from_slice(&machine.stdout)?;
    let text = String::from_utf8(text.stdout)?;
    assert!(report["optional_tools"]["tesseract"].is_string());
    for tool in ["tesseract", "libreoffice", "word"] {
        let status = if report["optional_tools"][tool].is_null() {
            "absent"
        } else {
            "present"
        };
        assert!(text.lines().any(|line| line == format!("{tool}: {status}")));
    }
    assert!(!text.contains(&tool.display().to_string()));
    Ok(())
}

#[test]
fn cli_tools_output_control() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let machine = isolated_doctor(temp.path(), &["--json"])?;
    let text = isolated_doctor(temp.path(), &[])?;
    assert!(machine.status.success() && text.status.success());
    let report: Value = serde_json::from_slice(&machine.stdout)?;
    // Clearing PATH hides Word and Tesseract but leaves system LibreOffice visible.
    let office = match revayat_pipeline::render::word_backend() {
        Some(revayat_pipeline::render::WordBackend::LibreOffice(path)) => {
            assert!(path.is_absolute() && path.is_file());
            Some(path)
        }
        _ => None,
    };
    assert_eq!(
        report["optional_tools"],
        serde_json::json!({"tesseract": null, "libreoffice": office, "word": null})
    );
    let text = String::from_utf8(text.stdout)?;
    let office_status = if let Some(path) = office {
        assert!(!text.contains(&path.display().to_string()));
        "libreoffice: present"
    } else {
        "libreoffice: absent"
    };
    for expected in ["tesseract: absent", office_status, "word: absent"] {
        assert_eq!(text.lines().filter(|line| *line == expected).count(), 1);
    }
    Ok(())
}
