use std::{fs, path::Path, process::Command};

use revayat_core::{
    AssetRecord, Block, BookDocument, Chapter, SourceFormat, save_book, sha256_bytes,
};
use revayat_ooxml::{ILLUSTRATION_PROFILE_PART, Package};
use serde_json::{Value, json};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const INPUT: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 224, 151, 84, 206, 179,
    113, 11, 248, 15, 0, 7, 137, 2, 139, 85, 98, 238, 80, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];
const EDITED: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 136, 138, 207, 204, 179,
    113, 11, 248, 15, 0, 13, 111, 3, 98, 94, 243, 1, 211, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];
const DAMAGED: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 136, 138, 207, 204, 179,
    113, 11, 252, 15, 0, 13, 113, 3, 99, 203, 3, 155, 44, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
    130,
];
const MASK: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 0, 0,
    0, 0, 209, 73, 32, 86, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 248, 207, 0, 0, 2, 1, 1, 0,
    50, 186, 43, 146, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const ALL_WHITE_MASK: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0,
    0, 1, 8, 0, 0, 0, 0, 209, 73, 32, 86, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99,
    248, 255, 31, 0, 3, 0, 1, 255, 252, 37, 220, 81, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66,
    96, 130,
];

fn cli(path: &Path, args: &[&str]) -> Result<std::process::Output, std::io::Error> {
    Command::new(env!("CARGO_BIN_EXE_revayat-novel"))
        .current_dir(path)
        .args(args)
        .output()
}

fn fixture(path: &Path) -> Result<BookDocument, Box<dyn std::error::Error>> {
    for dir in ["art", "art/assets", "art/illustrations"] {
        fs::create_dir(path.join(dir))?;
    }
    fs::write(path.join("art/assets/original.png"), INPUT)?;
    let mut book = BookDocument::new(
        SourceFormat::Html,
        sha256_bytes(b"Synthetic chapter"),
        "Sample",
        "en",
    );
    book.assets.push(AssetRecord {
        id: "image".into(),
        media_type: "image/png".into(),
        sha256: sha256_bytes(INPUT),
        width_px: 2,
        height_px: 1,
        rel_path: "original.png".into(),
        original_bytes_preserved: true,
    });
    book.chapters.push(Chapter {
        id: "chapter".into(),
        index: 1,
        title: "Sample".into(),
        blocks: ["figure", "mark"]
            .into_iter()
            .map(|id| Block::Image {
                id: id.into(),
                asset_id: "image".into(),
                width_emu: 500000,
                height_emu: 500000,
                caption: vec![],
            })
            .collect(),
        ..Chapter::default()
    });
    save_book(path.join("art/book.json"), &book)?;
    Ok(book)
}

fn approval(path: &Path, book: &BookDocument) -> Result<Value, Box<dyn std::error::Error>> {
    fs::write(path.join("art/illustrations/lettered.png"), EDITED)?;
    fs::write(path.join("art/illustrations/mask.png"), MASK)?;
    Ok(
        json!({"schema":"revayat-novel/illustration-profile@1","book_revision":revayat_core::published_digest(book)?,"placements":[{
            "block_id":"figure","asset_id":"image","original_sha256":sha256_bytes(INPUT),"dimensions_px":[2,1],"display_emu":[500000,500000],"edited_png":"lettered.png","edited_sha256":sha256_bytes(EDITED),"mask_png":"mask.png","mask_sha256":sha256_bytes(MASK),"translated_text":"نمونه","accessible_description":"Lettering & mark","reviewer":"Synthetic reviewer"
        }]}),
    )
}

#[test]
fn illustration_profile_uses_approved_artwork_for_only_the_named_placement() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path();
    let book = fixture(path)?;
    let approved = approval(path, &book)?;
    fs::write(
        path.join("art/illustration-profile.json"),
        serde_json::to_vec(&approved)?,
    )?;
    let baseline = fs::read(path.join("art/book.json"))?;
    let normal = cli(path, &["build", "art", "--out", "normal.docx"])?;
    assert!(
        normal.status.success(),
        "{}",
        String::from_utf8_lossy(&normal.stderr)
    );
    assert!(!Package::open(&path.join("normal.docx"))?.contains(ILLUSTRATION_PROFILE_PART));
    let normal_qa = cli(
        path,
        &["qa", "docx", "normal.docx", "--work", "art", "--json"],
    )?;
    assert!(
        normal_qa.status.success(),
        "{} {}",
        String::from_utf8_lossy(&normal_qa.stderr),
        String::from_utf8_lossy(&normal_qa.stdout)
    );
    let expect_art = cli(
        path,
        &[
            "qa",
            "docx",
            "normal.docx",
            "--work",
            "art",
            "--illustration-profile",
            "--json",
        ],
    )?;
    assert!(!expect_art.status.success());
    assert!(String::from_utf8_lossy(&expect_art.stdout).contains("illustration-profile-stamp"));
    let built = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "localized.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let output = path.join("localized.docx");
    let mut package = Package::open(&output)?;
    assert!(package.contains(ILLUSTRATION_PROFILE_PART));
    assert_eq!(package.read("word/media/original.png")?, INPUT);
    assert_eq!(
        package.read(&format!(
            "word/media/revayat-illustration-{}.png",
            sha256_bytes(EDITED)
        ))?,
        EDITED
    );
    assert_eq!(
        package
            .xml("word/document.xml")?
            .matches("Lettering &amp; mark")
            .count(),
        1
    );
    assert_eq!(fs::read(path.join("art/assets/original.png"))?, INPUT);
    assert_eq!(fs::read(path.join("art/book.json"))?, baseline);
    let check = cli(
        path,
        &["qa", "docx", "localized.docx", "--work", "art", "--json"],
    )?;
    assert!(
        check.status.success(),
        "{} {}",
        String::from_utf8_lossy(&check.stderr),
        String::from_utf8_lossy(&check.stdout)
    );
    let unbound = cli(path, &["qa", "docx", "localized.docx", "--json"])?;
    assert!(!unbound.status.success());
    assert!(String::from_utf8_lossy(&unbound.stdout).contains("illustration-profile-required"));
    let mut changed_description = approved;
    changed_description["placements"][0]["accessible_description"] =
        "A different description".into();
    let bytes = serde_json::to_vec(&changed_description)?;
    fs::write(path.join("art/illustration-profile.json"), &bytes)?;
    let replaced = cli(
        path,
        &["qa", "docx", "localized.docx", "--work", "art", "--json"],
    )?;
    assert!(!replaced.status.success());
    let diagnostics = String::from_utf8_lossy(&replaced.stdout);
    assert!(
        diagnostics.contains("illustration-profile-stamp")
            && diagnostics.contains("image-integrity")
    );
    for protected in [
        "art/illustration-profile.json",
        "art/illustration-render-review.json",
        "art/illustrations/lettering.docx",
    ] {
        let result = cli(
            path,
            &["build", "art", "--out", protected, "--illustration-profile"],
        )?;
        assert!(!result.status.success());
        assert!(String::from_utf8_lossy(&result.stderr).contains("protected work path"));
    }
    assert_eq!(fs::read(path.join("art/illustration-profile.json"))?, bytes);
    Ok(())
}

#[test]
fn illustration_profile_refuses_unmasked_pixels_and_stale_approval() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path();
    let book = fixture(path)?;
    let approved = approval(path, &book)?;
    for (name, value, image, expected) in [
        (
            "edited_sha256",
            Value::from(sha256_bytes(DAMAGED)),
            DAMAGED,
            "outside the approved mask changed at (1, 0)",
        ),
        (
            "edited_sha256",
            Value::from(sha256_bytes(EDITED)),
            DAMAGED,
            "bytes differ from approval",
        ),
        (
            "accessible_description",
            Value::from(""),
            EDITED,
            "accessible description",
        ),
        ("reviewer", Value::from(""), EDITED, "reviewer"),
        ("display_emu", json!([500001, 500000]), EDITED, "geometry"),
        (
            "mask_sha256",
            Value::from("unexpected"),
            EDITED,
            "bytes differ from approval",
        ),
    ] {
        let mut input = approved.clone();
        input["placements"][0][name] = value;
        fs::write(path.join("art/illustrations/lettered.png"), image)?;
        fs::write(
            path.join("art/illustration-profile.json"),
            serde_json::to_vec(&input)?,
        )?;
        let result = cli(
            path,
            &[
                "build",
                "art",
                "--out",
                "localized.docx",
                "--illustration-profile",
            ],
        )?;
        assert!(!result.status.success());
        assert!(
            String::from_utf8_lossy(&result.stderr).contains(expected),
            "{name}: {}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(!path.join("localized.docx").exists());
    }
    fs::write(
        path.join("art/illustration-profile.json"),
        serde_json::to_vec(&approved)?,
    )?;
    let mut changed = book;
    changed.title.push_str(" revised");
    save_book(path.join("art/book.json"), &changed)?;
    let result = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "localized.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("current book revision"));
    Ok(())
}

#[test]
fn illustration_profile_requires_approved_input_only_when_requested() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path();
    fixture(path)?;
    let default = cli(path, &["build", "art", "--out", "ordinary.docx"])?;
    assert!(
        default.status.success(),
        "{}",
        String::from_utf8_lossy(&default.stderr)
    );
    let requested = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "localized.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(!requested.status.success());
    assert!(String::from_utf8_lossy(&requested.stderr).contains("illustration-profile.json"));
    assert!(!path.join("localized.docx").exists());
    Ok(())
}

#[test]
#[ignore = "requires installed Word or LibreOffice"]
fn illustration_profile_equipped_render_smoke() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path();
    let book = fixture(path)?;
    let approved = approval(path, &book)?;
    fs::write(
        path.join("art/illustration-profile.json"),
        serde_json::to_vec(&approved)?,
    )?;
    let built = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "localized.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );
    let output = path.join("localized.docx");
    let rendered = cli(
        path,
        &[
            "render-qa",
            "localized.docx",
            "--work",
            "art",
            "--out",
            "render",
        ],
    )?;
    assert!(
        rendered.status.success(),
        "{}",
        String::from_utf8_lossy(&rendered.stderr)
    );
    let report: Value = serde_json::from_slice(&rendered.stdout)?;
    let review = &report["illustration_review"];
    assert_eq!(review["placements"], json!(["figure"]));
    assert_eq!(
        review["document_sha256"],
        revayat_core::sha256_file(&output)?
    );
    assert_eq!(
        review["profile_digest"],
        revayat_core::sha256_file(path.join("art/illustration-profile.json"))?
    );
    assert_eq!(review["lettering_verified"], false);
    assert!(
        review["reviewed_pages"]
            .as_array()
            .is_some_and(|pages| !pages.is_empty())
    );
    Ok(())
}

#[test]
fn illustration_profile_rejects_an_entirely_unprotected_image() -> TestResult {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR"))?;
    let path = tmp.path();
    let book = fixture(path)?;
    let mut approved = approval(path, &book)?;
    let book_bytes = fs::read(path.join("art/book.json"))?;
    let profile = path.join("art/illustration-profile.json");
    fs::write(&profile, serde_json::to_vec(&approved)?)?;
    let control = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "control.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(
        control.status.success(),
        "{}",
        String::from_utf8_lossy(&control.stderr)
    );

    // Rehash the derivative that changes the protected mark and the new mask.
    // Hash identity alone must not authorize the entire picture for alteration.
    fs::write(path.join("art/illustrations/lettered.png"), DAMAGED)?;
    fs::write(path.join("art/illustrations/mask.png"), ALL_WHITE_MASK)?;
    approved["placements"][0]["edited_sha256"] = sha256_bytes(DAMAGED).into();
    approved["placements"][0]["mask_sha256"] = sha256_bytes(ALL_WHITE_MASK).into();
    fs::write(&profile, serde_json::to_vec(&approved)?)?;
    let refused = cli(
        path,
        &[
            "build",
            "art",
            "--out",
            "unprotected.docx",
            "--illustration-profile",
        ],
    )?;
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("mask must contain protected pixels")
    );
    assert!(!path.join("unprotected.docx").exists());
    assert_eq!(fs::read(path.join("art/assets/original.png"))?, INPUT);
    assert_eq!(fs::read(path.join("art/book.json"))?, book_bytes);
    Ok(())
}
