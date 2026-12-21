use std::{
    env, fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use image::{ImageFormat, ImageReader, Limits, Rgb, RgbImage, imageops::FilterType};
use serde::Serialize;

use crate::{PipelineError, error::io_error, storage};

pub const DEFAULT_RENDER_TIMEOUT: Duration = Duration::from_secs(180);
const ASPECT_TOLERANCE: f64 = 0.08;
const COMPARISON_DIMENSION: u32 = 512;

#[cfg(windows)]
const LIBREOFFICE_LAUNCHERS: &[&str] = &[
    r"C:\Program Files\LibreOffice\program\soffice.com",
    r"C:\Program Files\LibreOffice\program\soffice.exe",
    r"C:\Program Files (x86)\LibreOffice\program\soffice.com",
    r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
];
#[cfg(target_os = "linux")]
const LIBREOFFICE_LAUNCHERS: &[&str] = &[
    "/usr/bin/soffice",
    "/usr/bin/libreoffice",
    "/bin/soffice",
    "/bin/libreoffice",
    "/usr/lib/libreoffice/program/soffice",
    "/usr/lib64/libreoffice/program/soffice",
];
#[cfg(target_os = "macos")]
const LIBREOFFICE_LAUNCHERS: &[&str] = &["/Applications/LibreOffice.app/Contents/MacOS/soffice"];
#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
const LIBREOFFICE_LAUNCHERS: &[&str] = &[];

#[derive(Debug, Clone, Serialize)]
pub struct RenderQaReport {
    pub ok: bool,
    pub source_dimensions: (u32, u32),
    pub target_dimensions: (u32, u32),
    pub aspect_matches: bool,
    pub source_blank: bool,
    pub target_blank: bool,
    pub mean_difference: f64,
    pub changed_pixel_fraction: f64,
    pub diff_path: Option<PathBuf>,
    pub findings: Vec<&'static str>,
}

fn open_png(path: &Path) -> Result<RgbImage, PipelineError> {
    let file = fs::File::open(path).map_err(|error| io_error("open PNG", path, error))?;
    let mut reader = ImageReader::with_format(std::io::BufReader::new(file), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|source| PipelineError::Image {
        path: path.into(),
        source,
    })?;
    let mut rgba = image.into_rgba8();
    if revayat_ingest::compute::composite_white(&mut rgba) {
        return Ok(image::DynamicImage::ImageRgba8(rgba).into_rgb8());
    }
    Ok(RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
        let [r, g, b, a] = rgba.get_pixel(x, y).0;
        let blend = |channel| {
            ((u16::from(channel) * u16::from(a) + 255 * (255 - u16::from(a))) / 255) as u8
        };
        Rgb([blend(r), blend(g), blend(b)])
    }))
}

pub fn render_qa(
    source_png: &Path,
    target_png: &Path,
    diff_png: Option<&Path>,
) -> Result<RenderQaReport, PipelineError> {
    let source = open_png(source_png)?;
    let target = open_png(target_png)?;
    let source_dimensions = source.dimensions();
    let target_dimensions = target.dimensions();
    let ratio = |image: &RgbImage| f64::from(image.width()) / f64::from(image.height());
    let aspect_matches = (ratio(&source) / ratio(&target) - 1.0).abs() <= ASPECT_TOLERANCE;
    let blank = |image: &RgbImage| {
        !image
            .pixels()
            .any(|pixel| pixel.0.iter().any(|color| *color < 245))
    };
    let (source_blank, target_blank) = (blank(&source), blank(&target));
    let mut findings = Vec::new();
    if !aspect_matches {
        findings.push("page-aspect-mismatch");
    }
    if !source_blank && target_blank {
        findings.push("unexpected-blank-page");
    }
    if source_blank && !target_blank {
        findings.push("unexpected-content-on-blank-page");
    }
    let width = source.width().min(COMPARISON_DIMENSION);
    let height = source.height().min(COMPARISON_DIMENSION);
    let normalize =
        |image: &RgbImage| image::imageops::resize(image, width, height, FilterType::Triangle);
    let (source, target) = (normalize(&source), normalize(&target));
    let mut delta = RgbImage::new(width, height);
    let mut changed = 0u32;
    let mut difference = 0u64;
    for ((left, right), result) in source.pixels().zip(target.pixels()).zip(delta.pixels_mut()) {
        let channels = std::array::from_fn(|i| left.0[i].abs_diff(right.0[i]));
        if channels.iter().any(|value| *value > 8) {
            changed += 1;
        }
        difference += channels.iter().copied().map(u64::from).sum::<u64>();
        *result = Rgb(channels);
    }
    if let Some(path) = diff_png {
        if [source_png, target_png].iter().any(|input| {
            *input == path
                || path
                    .canonicalize()
                    .ok()
                    .zip(input.canonicalize().ok())
                    .is_some_and(|(a, b)| a == b)
        }) {
            return Err(PipelineError::Renderer(
                "diff output would overwrite an input PNG".into(),
            ));
        }
        let mut bytes = Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(delta)
            .write_to(&mut bytes, ImageFormat::Png)
            .map_err(|source| PipelineError::Image {
                path: path.into(),
                source,
            })?;
        storage::write(path, bytes.get_ref())?;
    }
    let pixels = f64::from(width * height);
    Ok(RenderQaReport {
        ok: findings.is_empty(),
        source_dimensions,
        target_dimensions,
        aspect_matches,
        source_blank,
        target_blank,
        mean_difference: difference as f64 / (pixels * 3.0 * 255.0),
        changed_pixel_fraction: f64::from(changed) / pixels,
        diff_path: diff_png.map(Path::to_owned),
        findings,
    })
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WordBackend {
    LibreOffice(PathBuf),
    Word(PathBuf),
}

pub fn word_backend() -> Option<WordBackend> {
    libreoffice()
        .map(WordBackend::LibreOffice)
        .or_else(|| word().map(WordBackend::Word))
}

pub(crate) fn locate(names: &[&str]) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    env::split_paths(&path)
        .filter(|path| path.is_absolute())
        .flat_map(|path| names.iter().map(move |name| path.join(name)))
        .find(|path| executable(path))
        .and_then(|path| path.canonicalize().ok())
}

fn executable(path: &Path) -> bool {
    let Ok(meta) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.is_file() && meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    meta.is_file()
}

pub(crate) fn libreoffice() -> Option<PathBuf> {
    select_libreoffice(|launcher| {
        launcher.canonicalize().is_ok_and(|resolved| {
            LIBREOFFICE_LAUNCHERS
                .iter()
                .any(|allowed| system_path_matches(&resolved, Path::new(allowed)))
                && executable(&resolved)
        })
    })
}

fn select_libreoffice(installed: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    LIBREOFFICE_LAUNCHERS
        .iter()
        .map(Path::new)
        .find(|launcher| installed(launcher))
        .map(Path::to_path_buf)
}

fn system_path_matches(path: &Path, allowed: &Path) -> bool {
    #[cfg(windows)]
    {
        let path = strip_verbatim_prefix(path);
        path.iter().count() == allowed.iter().count()
            && path
                .iter()
                .zip(allowed)
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
    }
    #[cfg(not(windows))]
    {
        path == allowed
    }
}

pub(crate) fn word() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    locate(&["WINWORD.EXE"]).or_else(|| {
        ["ProgramW6432", "ProgramFiles", "ProgramFiles(x86)"]
            .into_iter()
            .filter_map(env::var_os)
            .map(PathBuf::from)
            .filter(|base| base.is_absolute())
            .flat_map(|base| {
                [
                    base.join("Microsoft Office/root/Office16/WINWORD.EXE"),
                    base.join("Microsoft Office/Office16/WINWORD.EXE"),
                ]
            })
            .find(|path| executable(path))
    })
}

fn strip_verbatim_prefix(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(raw) = path.to_str() {
        if let Some(unc) = raw.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{unc}"));
        }
        if let Some(local) = raw.strip_prefix(r"\\?\") {
            return PathBuf::from(local);
        }
    }
    path.to_path_buf()
}

fn profile_uri(profile: &Path) -> Result<String, PipelineError> {
    let path = profile
        .to_str()
        .ok_or_else(|| PipelineError::Renderer("LibreOffice profile path is not Unicode".into()))?;
    let path = path
        .strip_prefix(r"\\?\")
        .unwrap_or(path)
        .replace('\\', "/");
    let mut url = if path.starts_with('/') {
        String::from("file://")
    } else {
        String::from("file:///")
    };
    use std::fmt::Write as _;
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b':' | b'-' | b'_' | b'.' | b'~') {
            url.push(char::from(byte));
        } else {
            let _ = write!(url, "%{byte:02X}");
        }
    }
    Ok(url)
}

const WORD_EXPORT: &str = r#"
$ErrorActionPreference = 'Stop'
$word = $null
$doc = $null
try {
    $word = New-Object -ComObject Word.Application
    $word.Visible = $false
    $word.DisplayAlerts = 0
    $word.AutomationSecurity = 3
    $word.Options.UpdateLinksAtOpen = $false
    $doc = $word.Documents.Open($env:REVAYAT_RENDER_INPUT, $false, $true, $false)
    $doc.ExportAsFixedFormat($env:REVAYAT_RENDER_OUTPUT, 17)
} finally {
    if ($null -ne $doc) { $doc.Close($false) }
    if ($null -ne $word) { $word.Quit($false) }
}
"#;

fn terminate(child: &mut Child) {
    let pid = child.id().to_string();
    #[cfg(windows)]
    let mut command = {
        let mut command = Command::new("taskkill.exe");
        command.args(["/F", "/T", "/PID", &pid]);
        command
    };
    #[cfg(unix)]
    let mut command = {
        let mut command = Command::new("/bin/kill");
        command.args(["-KILL", "--", &format!("-{pid}")]);
        command
    };
    #[cfg(any(windows, unix))]
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
    let _ = child.wait();
}

fn run_bounded(
    mut command: Command,
    launcher: &Path,
    timeout: Duration,
) -> Result<(), PipelineError> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = command
        .spawn()
        .map_err(|error| io_error("launch renderer", launcher, error))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(PipelineError::Renderer(format!(
                    "{} exited with {status}",
                    launcher.display()
                )));
            }
            Ok(None) if started.elapsed() < timeout => thread::sleep(
                Duration::from_millis(25).min(timeout.saturating_sub(started.elapsed())),
            ),
            Ok(None) => {
                terminate(&mut child);
                return Err(PipelineError::RendererTimeout(launcher.into()));
            }
            Err(error) => {
                terminate(&mut child);
                return Err(io_error("wait for renderer", launcher, error));
            }
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct WordRenderReport {
    pub backend: WordBackend,
    pub pdf: PathBuf,
}

pub fn wordrender_pdf_name(docx: &Path) -> Result<PathBuf, PipelineError> {
    let name = docx
        .file_name()
        .ok_or_else(|| PipelineError::Renderer("DOCX filename has no stem".into()))?;
    Ok(Path::new(name).with_extension("pdf"))
}

pub fn wordrender(
    docx: &Path,
    out_dir: &Path,
    timeout: Duration,
) -> Result<WordRenderReport, PipelineError> {
    wordrender_with_reference(docx, out_dir, timeout, None)
}

pub fn wordrender_with_reference(
    docx: &Path,
    out_dir: &Path,
    timeout: Duration,
    reference: Option<&Path>,
) -> Result<WordRenderReport, PipelineError> {
    if timeout.is_zero() {
        return Err(PipelineError::Renderer("timeout must be positive".into()));
    }
    let original = docx
        .canonicalize()
        .map_err(|error| io_error("resolve DOCX", docx, error))?;
    if !original.is_file() {
        return Err(PipelineError::Renderer("input is not a DOCX file".into()));
    }
    let pdf_name = wordrender_pdf_name(&original)?;
    if let Some(reference) = reference {
        check_reference_pdf_destination(&out_dir.join(&pdf_name), reference)?;
    }
    let libreoffice_program = libreoffice();
    let word_program = if libreoffice_program.is_none() {
        Some(word().ok_or(PipelineError::RendererUnavailable)?)
    } else {
        None
    };
    storage::create_dir(out_dir)?;
    let output_dir = out_dir
        .canonicalize()
        .map_err(|error| io_error("resolve output", out_dir, error))?;
    let temp = tempfile::tempdir_in(&output_dir)
        .map_err(|error| io_error("create renderer scratch", &output_dir, error))?;
    let rendered = temp.path().join(&pdf_name);
    let backend = if let Some(program) = libreoffice_program {
        let profile = temp.path().join("profile");
        let mut command = Command::new(&program);
        let system_path = if cfg!(windows) {
            r"C:\Windows\System32;C:\Windows"
        } else {
            "/usr/bin:/bin"
        };
        command
            .env("PATH", system_path)
            .current_dir(temp.path())
            .arg(format!("-env:UserInstallation={}", profile_uri(&profile)?))
            .args([
                "--headless",
                "--nologo",
                "--nodefault",
                "--norestore",
                "--convert-to",
                "pdf",
                "--outdir",
            ])
            .arg(temp.path())
            .arg(&original);
        run_bounded(command, &program, timeout)?;
        WordBackend::LibreOffice(program)
    } else {
        let word_program = word_program.ok_or(PipelineError::RendererUnavailable)?;
        // A document directory on PATH must never supply the command interpreter.
        let shell = [
            r"C:\Program Files\PowerShell\7\pwsh.exe",
            r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| executable(p))
        .ok_or(PipelineError::RendererUnavailable)?;
        let word_input = strip_verbatim_prefix(&original);
        let word_output = strip_verbatim_prefix(&rendered);
        let mut command = Command::new(&shell);
        command
            .args([
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                WORD_EXPORT,
            ])
            .env("REVAYAT_RENDER_INPUT", word_input)
            .env("REVAYAT_RENDER_OUTPUT", word_output);
        run_bounded(command, &shell, timeout)?;
        WordBackend::Word(word_program)
    };
    let mut pdf = fs::File::open(&rendered)
        .map_err(|error| io_error("read renderer output", &rendered, error))?;
    let mut header = [0; 5];
    pdf.read_exact(&mut header)
        .map_err(|error| io_error("read PDF header", &rendered, error))?;
    if &header != b"%PDF-" {
        return Err(PipelineError::Renderer(
            "renderer did not produce a PDF".into(),
        ));
    }
    drop(pdf);
    let pdf = output_dir.join(pdf_name);
    if let Some(reference) = reference {
        check_reference_pdf_destination(&pdf, reference)?;
    }
    fs::rename(&rendered, &pdf).map_err(|error| io_error("publish PDF", &pdf, error))?;
    Ok(WordRenderReport { backend, pdf })
}

pub fn check_reference_pdf_destination(
    destination: &Path,
    reference: &Path,
) -> Result<(), PipelineError> {
    let reference = reference
        .canonicalize()
        .map_err(|error| io_error("resolve reference PDF", reference, error))?;
    let existing = match destination.canonicalize() {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(io_error("resolve output PDF", destination, error)),
    };
    if existing == reference
        || same_file::is_same_file(&existing, &reference).map_err(|error| {
            io_error(
                "compare output and reference PDF identities",
                &existing,
                error,
            )
        })?
    {
        return Err(PipelineError::Renderer(format!(
            "render output would overwrite the reference PDF at {}",
            reference.display()
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn libreoffice_search_ignores_untrusted_and_relative_paths()
    -> Result<(), Box<dyn std::error::Error>> {
        let allowed = Path::new(LIBREOFFICE_LAUNCHERS[0]);
        let file_name = allowed.file_name().ok_or("launcher has no filename")?;
        let user_bin = PathBuf::from(if cfg!(windows) {
            r"C:\Users\test\bin"
        } else {
            "/home/test/bin"
        });
        let relative_bin = PathBuf::from("bin");
        let installed = [user_bin.join(file_name), relative_bin.join(file_name)];
        assert_eq!(
            select_libreoffice(|path| installed.iter().any(|file| file == path)),
            None
        );
        assert!(!system_path_matches(&installed[0], allowed));
        Ok(())
    }

    #[cfg(any(windows, target_os = "linux", target_os = "macos"))]
    #[test]
    fn libreoffice_search_uses_fixed_installation_priority() {
        let default = Path::new(LIBREOFFICE_LAUNCHERS[0]);
        let alternate = Path::new(LIBREOFFICE_LAUNCHERS[LIBREOFFICE_LAUNCHERS.len() - 1]);
        let installed = |path: &Path| path == default || path == alternate;
        assert_eq!(select_libreoffice(installed).as_deref(), Some(default));
        assert_eq!(
            select_libreoffice(|path| path == alternate).as_deref(),
            Some(alternate)
        );
    }

    #[test]
    fn compare_refuses_to_overwrite_input_and_reports_corrupt_raster()
    -> Result<(), Box<dyn std::error::Error>> {
        let work = tempfile::tempdir()?;
        let blank = work.path().join("blank.png");
        let ink = work.path().join("ink.png");
        RgbImage::from_pixel(20, 20, Rgb([255; 3])).save(&blank)?;
        RgbImage::from_pixel(20, 20, Rgb([25; 3])).save(&ink)?;
        let overlap = work.path().join(".").join("blank.png");
        let before = fs::read(&blank)?;
        assert!(
            render_qa(&blank, &ink, Some(&overlap))
                .is_err_and(|error| error.to_string().contains("overwrite"))
        );
        assert_eq!(fs::read(&blank)?, before);
        assert!(
            render_qa(&blank, &ink, None)?
                .findings
                .contains(&"unexpected-content-on-blank-page")
        );
        fs::write(&ink, b"malformed image")?;
        assert!(matches!(
            render_qa(&blank, &ink, None),
            Err(PipelineError::Image { .. })
        ));
        fs::remove_file(&ink)?;
        assert!(matches!(
            render_qa(&blank, &ink, None),
            Err(PipelineError::Io { .. })
        ));
        Ok(())
    }

    #[test]
    #[cfg(unix)]
    fn external_renderer_handles_nonzero_status_and_enforces_deadline() {
        let shell = Path::new("/bin/sh");
        let bogus = Path::new("/revayat-test-absent-renderer");
        assert!(matches!(
            run_bounded(Command::new(bogus), bogus, Duration::from_secs(1)),
            Err(PipelineError::Io {
                operation: "launch renderer",
                ..
            })
        ));
        let mut nonzero = Command::new(shell);
        nonzero.args(["-c", "exit 7"]);
        assert!(
            run_bounded(nonzero, shell, Duration::from_secs(2))
                .is_err_and(|error| error.to_string().contains("exited with"))
        );

        let mut hanging = Command::new(shell);
        hanging.args(["-c", "exec sleep 30"]);
        let started = Instant::now();
        assert!(matches!(
            run_bounded(hanging, shell, Duration::from_millis(75)),
            Err(PipelineError::RendererTimeout(_))
        ));
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn wordrender_rejects_zero_timeout_before_discovery() {
        assert!(
            wordrender(
                Path::new("missing.docx"),
                Path::new("unused"),
                Duration::ZERO
            )
            .is_err_and(|error| error.to_string().contains("timeout must be positive"))
        );
    }

    #[test]
    fn encodes_private_profile_path() -> Result<(), PipelineError> {
        let path = if cfg!(windows) {
            Path::new(r"C:\a space\کتاب")
        } else {
            Path::new("/a space/کتاب")
        };
        let uri = profile_uri(path)?;
        assert!(uri.starts_with("file:///"));
        assert!(uri.ends_with("a%20space/%DA%A9%D8%AA%D8%A7%D8%A8"));
        Ok(())
    }
}
