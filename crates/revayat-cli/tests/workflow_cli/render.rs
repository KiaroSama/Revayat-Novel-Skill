use super::*;

// Two 2×2 grayscale pages with ink on opposite sides, plus a white page.
const LEFT: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x00\x00\x00\x00\x57\xdd\x52\xf8\
    \x00\x00\x00\x0eIDAT\x78\x9c\x63\x60\xf8\xcf\xc0\xf0\x1f\x00\x05\x01\x01\xff\x5d\x69\x35\xd9\x00\x00\x00\x00IEND\xae\x42\x60\x82";
const RIGHT: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x00\x00\x00\x00\x57\xdd\x52\xf8\
    \x00\x00\x00\x0eIDAT\x78\x9c\x63\xf8\xcf\xc0\xf0\x9f\x01\x00\x06\xff\x01\xff\x07\x2b\x8e\xf6\x00\x00\x00\x00IEND\xae\x42\x60\x82";
const BLANK: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR\x00\x00\x00\x02\x00\x00\x00\x02\x08\x00\x00\x00\x00\x57\xdd\x52\xf8\
    \x00\x00\x00\x0eIDAT\x78\x9c\x63\xf8\xff\x9f\xe1\xff\x7f\x00\x0b\xfa\x03\xfd\xe0\x25\x8a\x10\x00\x00\x00\x00IEND\xae\x42\x60\x82";

#[test]
fn partial_output_case() -> TestResult {
    let w = sandbox()?;
    for (args, flag) in [
        (&["draft.docx"][..], "--out"),
        (
            &["draft.docx", "--out", "results", "--target", "target.png"][..],
            "--target",
        ),
        (
            &["draft.docx", "--out", "results", "--diff", "delta.png"][..],
            "--diff",
        ),
        (&["--source", "source.png"][..], "--target"),
        (&["--target", "target.png"][..], "--source"),
        (
            &[
                "--source",
                "source.png",
                "--target",
                "target.png",
                "--out",
                "results",
            ][..],
            "--out",
        ),
    ] {
        let output = w.run(&[&["render-qa"][..], args].concat())?;
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
        assert!(String::from_utf8(output.stderr)?.contains(flag), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        assert!(
            !w.path("results").exists() && !w.path("delta.png").exists(),
            "{args:?}"
        );
    }
    Ok(())
}

#[test]
fn partial_output_control() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("source.png"), LEFT)?;
    fs::write(w.path("target.png"), LEFT)?;
    let qa: Value = w.ok(&[
        "render-qa",
        "--source",
        "source.png",
        "--target",
        "target.png",
        "--diff",
        "delta.png",
        "--json",
    ])?;
    assert_eq!(qa["mean_difference"], 0.0);
    assert!(w.path("delta.png").is_file());

    // The missing document fails after parsing but before the renderer can run.
    for source in [&[][..], &["--source", "reference.pdf"][..]] {
        let args = [
            &["render-qa", "missing.docx", "--out", "results"][..],
            source,
        ]
        .concat();
        let output = w.run(&args)?;
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8(output.stderr)?.contains("resolve evidence"));
        assert!(!w.path("results").exists());
    }
    Ok(())
}

#[test]
fn render_summary_case() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("source.png"), LEFT)?;
    fs::write(w.path("target.png"), RIGHT)?;
    let arguments = [
        "render-qa",
        "--source",
        "source.png",
        "--target",
        "target.png",
    ];
    let summary = success(&w, &arguments)?.to_ascii_lowercase();
    for term in ["blank-page", "aspect", "mean difference", "layout", "font"] {
        assert!(summary.contains(term), "missing {term}: {summary}");
    }
    let qa: Value = w.ok(&[&arguments[..], &["--json"]].concat())?;
    assert_eq!(qa["mean_difference"], 1.0);
    assert_eq!(qa["changed_pixel_fraction"], 1.0);
    Ok(())
}

#[test]
fn render_summary_control() -> TestResult {
    let w = sandbox()?;
    fs::write(w.path("source.png"), LEFT)?;
    for (target, expected_finding) in [(RIGHT, false), (BLANK, true)] {
        fs::write(w.path("target.png"), target)?;
        let result = w.run(&[
            "render-qa",
            "--source",
            "source.png",
            "--target",
            "target.png",
            "--json",
        ])?;
        assert_eq!(result.status.code(), Some(i32::from(expected_finding)));
        let report: Value = serde_json::from_slice(&result.stdout)?;
        assert_eq!(report["target_blank"], expected_finding);
        assert_eq!(
            report["findings"],
            if expected_finding {
                json!(["unexpected-blank-page"])
            } else {
                json!([])
            }
        );
    }
    Ok(())
}
