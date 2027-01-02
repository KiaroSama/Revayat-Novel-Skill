use std::{
    collections::{BTreeMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use encoding_rs::{Encoding, UTF_8, WINDOWS_1252};
use regex::bytes::Regex;
use revayat_core::{
    AssetRecord, BookDocument, Chapter, ChapterProvenance, Footnote, SourceFormat, sha256_bytes,
};
use scraper::Html;
use serde::{Deserialize, Serialize};
use url::{Host, Url};

use crate::{
    IngestError,
    assets::{
        MAX_IMAGE_BYTES, MAX_TEXT_BYTES, canonical_local, image_block, natural_image_block, read_file,
        source_title, store_image, uri_part, write_new,
    },
    dom,
    error::{invalid, io},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FetchedPage {
    pub url: String,
    pub html: String,
    pub content_type: Option<String>,
}

fn decode(bytes: &[u8], meta: Option<&str>) -> Result<String, IngestError> {
    let declared = meta
        .into_iter()
        .flat_map(|value| value.split(';').skip(1))
        .filter_map(|s| s.split_once('='))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("charset"))
        .and_then(|(_, v)| Encoding::for_label(v.trim().trim_matches(['\'', '"']).as_bytes()));
    let encoding = match (Encoding::for_bom(bytes), declared) {
        (Some((encoding, offset)), _) => return decode_as(encoding, &bytes[offset..]),
        (None, Some(encoding)) => encoding,
        (None, None) => {
            let pattern = Regex::new(r#"(?i)<meta\b[^>]*?\bcharset\s*=\s*['\"]?([a-z0-9_:-]+)"#)
                .map_err(|e| invalid("HTML encoding", e.to_string()))?;
            pattern
                .captures(&bytes[..bytes.len().min(4096)])
                .and_then(|c| c.get(1))
                .and_then(|m| Encoding::for_label(m.as_bytes()))
                .unwrap_or_else(|| {
                    if std::str::from_utf8(bytes).is_ok() {
                        UTF_8
                    } else {
                        WINDOWS_1252
                    }
                })
        }
    };
    decode_as(encoding, bytes)
}

fn decode_as(encoding: &'static Encoding, bytes: &[u8]) -> Result<String, IngestError> {
    let (text, malformed) = encoding.decode_without_bom_handling(bytes);
    if malformed {
        return Err(invalid(
            "HTML encoding",
            "response is not valid in the declared encoding",
        ));
    }
    Ok(text.into_owned())
}

pub fn fetch_url(url: &str, timeout_secs: u64) -> Result<FetchedPage, IngestError> {
    let url = parse_url(url)?;
    if timeout_secs == 0 {
        return Err(IngestError::Timeout("source retrieval"));
    }
    let (url, content_type, bytes) = fetch(
        url.clone(),
        &url,
        &[],
        Instant::now() + Duration::from_secs(timeout_secs.min(300)),
        MAX_TEXT_BYTES,
        false,
    )?;
    Ok(FetchedPage {
        url: url.into(),
        html: decode(&bytes, content_type.as_deref())?,
        content_type,
    })
}

fn chapter(
    html: &str,
    base: Option<&Url>,
    id: String,
    index: u32,
    note_offset: usize,
    saved_file: bool,
    mut image: impl FnMut(&str, &str, String, bool) -> Result<Option<revayat_core::Block>, IngestError>,
) -> Result<(Chapter, Vec<Footnote>, dom::Anchors), IngestError> {
    if html.len() as u64 > MAX_TEXT_BYTES {
        return Err(IngestError::Limit("HTML text size"));
    }
    let doc = Html::parse_document(html);
    let mut root = doc.root_element();
    for css in [
        "[itemprop=articleBody], #chapter-content, .chapter-content, .entry-content",
        "article",
        "main",
        "body",
    ] {
        if let Some(el) = doc
            .select(&dom::selector(css)?)
            .filter(|&el| dom::visible(el, true))
            .max_by_key(|&el| el.text().map(str::len).sum::<usize>())
        {
            root = el;
            break;
        }
    }
    let links = dom::selector("a")?;
    let identified = dom::selector("[id]")?;
    let note_ids: HashSet<_> = root
        .select(&links)
        .filter(|&link| dom::visible(link, true) && dom::is_note_ref(link))
        .map(|link| local_note_id(link.attr("href")))
        .collect::<Result<_, _>>()?;
    let mut bodies = BTreeMap::new();
    for el in root
        .select(&identified)
        .filter(|&el| dom::visible(el, true))
    {
        let Some(target) = el.attr("id") else {
            continue;
        };
        if note_ids.contains(target) {
            if bodies.insert(target, el).is_some() {
                return Err(invalid("HTML", "ambiguous note target"));
            }
        } else if dom::is_note(el) {
            return Err(invalid("HTML", "unreferenced note in selected chapter"));
        }
    }
    if bodies.len() != note_ids.len() {
        return Err(invalid(
            "HTML",
            "note target is missing from the selected chapter",
        ));
    }
    let (mut blocks, anchors) = dom::blocks_with_anchors(root, &id, true, &note_ids, &mut image)?;
    if blocks.is_empty() {
        return Err(invalid("HTML", "no chapter content"));
    }
    let map_link = |link: &str, secondary: Option<&dom::Anchors>| {
        if saved_file
            && (link.starts_with("//") || Url::parse(link).is_ok_and(|url| url.scheme() == "file"))
        {
            return Err(invalid("HTML link", "unsupported saved chapter link"));
        }
        web_link(link, base, &anchors, secondary)
    };
    let mut notes = Vec::new();
    dom::visit_runs(&mut blocks, &mut |anchor, run| {
        if run.footnote_ref.is_some() {
            let target = local_note_id(run.hyperlink.as_deref())?;
            let node = bodies
                .get(target.as_str())
                .ok_or_else(|| invalid("HTML", "note target is missing"))?;
            let number = u32::try_from(note_offset + notes.len() + 1)
                .map_err(|_| IngestError::Limit("HTML footnote count"))?;
            let note_id = format!("fn{number:04}");
            let (mut blocks, note_anchors) =
                dom::blocks_with_anchors(*node, &note_id, true, &HashSet::new(), &mut image)?;
            if blocks.is_empty() {
                return Err(invalid("HTML", "referenced note is empty"));
            }
            dom::visit_runs(&mut blocks, &mut |_, run| {
                if run.footnote_ref.is_some() {
                    return Err(invalid("HTML", "nested note reference"));
                }
                if let Some(link) = run.hyperlink.take() {
                    run.hyperlink = map_link(&link, Some(&note_anchors))?;
                }
                Ok(())
            })?;
            run.footnote_ref = Some(note_id.clone());
            run.hyperlink = None;
            notes.push(Footnote {
                id: note_id,
                number,
                blocks,
                origin_chapter: Some(id.clone()),
                anchor_block: Some(anchor.into()),
                placement: dom::note_placement(*node).unwrap_or_default(),
                ..Footnote::default()
            });
            return Ok(());
        }
        if let Some(link) = run.hyperlink.take() {
            run.hyperlink = map_link(&link, None)?;
        }
        Ok(())
    })?;
    let title = dom::first_heading(&blocks)
        .or_else(|| {
            doc.select(&dom::selector("title").ok()?)
                .next()
                .map(dom::text)
        })
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| format!("Chapter {index}"));
    Ok((
        Chapter {
            id,
            index,
            title,
            blocks,
            provenance: Some(ChapterProvenance {
                source_sha256: sha256_bytes(html.as_bytes()),
                source_locator: base.map(|u| u.as_str().into()),
                pages: vec![],
                authored_navigation_title: false,
            }),
        },
        notes,
        anchors,
    ))
}

fn web_link(
    link: &str,
    base: Option<&Url>,
    anchors: &dom::Anchors,
    secondary: Option<&dom::Anchors>,
) -> Result<Option<String>, IngestError> {
    if link.chars().any(char::is_control) || link.contains('\\') {
        return Ok(None);
    }
    let resolved = Url::parse(link)
        .ok()
        .or_else(|| base.and_then(|base| base.join(link).ok()));
    let fragment = link.strip_prefix('#').or_else(|| {
        let (url, base) = (resolved.as_ref()?, base?);
        (url[..url::Position::AfterQuery] == base[..url::Position::AfterQuery])
            .then_some(url.fragment())
            .flatten()
    });
    if let Some(fragment) = fragment {
        let fragment = uri_part(fragment)?;
        let anchors = secondary
            .filter(|other| other.contains(&fragment))
            .unwrap_or(anchors);
        return anchors.link(&fragment).map(Some);
    }
    Ok(match resolved {
        Some(url)
            if matches!(url.scheme(), "http" | "https" | "mailto")
                && url.username().is_empty()
                && url.password().is_none() =>
        {
            Some(url.into())
        }
        None if !link.contains(':') && !link.starts_with("//") => Some(link.into()),
        _ => None,
    })
}

fn local_note_id(href: Option<&str>) -> Result<String, IngestError> {
    let fragment = href
        .and_then(|s| s.strip_prefix('#'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| invalid("HTML", "note reference requires a local fragment target"))?;
    uri_part(fragment)
}

pub fn parse_html_chapter(
    html: &str,
    base_url: Option<&str>,
    assets_dir: Option<&Path>,
) -> Result<Chapter, IngestError> {
    let base = base_url.map(parse_url).transpose()?;
    let (chapter, notes) = remote_chapter(
        html,
        base.as_ref(),
        assets_dir,
        &[],
        Instant::now() + Duration::from_secs(60),
        &mut BTreeMap::new(),
    )?;
    if !notes.is_empty() {
        return Err(invalid("HTML", "notes require book import"));
    }
    Ok(chapter)
}

fn remote_chapter(
    html: &str,
    base: Option<&Url>,
    assets_dir: Option<&Path>,
    image_hosts: &[String],
    deadline: Instant,
    assets: &mut BTreeMap<String, AssetRecord>,
) -> Result<(Chapter, Vec<Footnote>), IngestError> {
    let mut downloaded = BTreeMap::new();
    let mut total = 0;
    let (chapter, notes, _) = chapter(
        html,
        base,
        "ch0001".into(),
        1,
        0,
        false,
        |src, alt, id, authored_size| {
            let (Some(base), Some(dir)) = (base, assets_dir) else {
                return Ok(None);
            };
            if src.starts_with("data:") {
                return Ok(None);
            }
            let url = base
                .join(src)
                .map_err(|_| IngestError::UnsafeUrl("invalid image source"))?;
            let key = url.as_str().to_owned();
            let asset = if let Some(prior) = downloaded.get(&key) {
                AssetRecord::clone(prior)
            } else {
                if downloaded.len() >= 64 || total >= MAX_IMAGE_BYTES {
                    return Err(IngestError::Limit("HTML assets"));
                }
                let (_, _, bytes) = fetch(
                    url,
                    base,
                    image_hosts,
                    deadline,
                    MAX_IMAGE_BYTES - total,
                    true,
                )?;
                total += bytes.len() as u64;
                let record = store_image(dir, assets, &bytes, true)?;
                downloaded.insert(key, record.clone());
                record
            };
            Ok(Some(if authored_size {
                natural_image_block(id, asset, alt)
            } else {
                image_block(id, asset, alt)
            }))
        },
    )?;
    Ok((chapter, notes))
}

pub fn import_url(
    url: &str,
    assets_dir: &Path,
    timeout_secs: u64,
) -> Result<BookDocument, IngestError> {
    import_url_with_image_hosts(url, assets_dir, timeout_secs, &[])
}

pub fn import_url_with_image_hosts(
    url: &str,
    assets_dir: &Path,
    timeout_secs: u64,
    allowed_image_hosts: &[String],
) -> Result<BookDocument, IngestError> {
    import_url_into(url, assets_dir, timeout_secs, allowed_image_hosts, None)
}

pub fn import_url_snapshot(
    url: &str,
    work: &Path,
    timeout_secs: u64,
    allowed_image_hosts: &[String],
) -> Result<BookDocument, IngestError> {
    import_url_into(
        url,
        &work.join("assets"),
        timeout_secs,
        allowed_image_hosts,
        Some(work),
    )
}

fn import_url_into(
    url: &str,
    assets_dir: &Path,
    timeout_secs: u64,
    allowed_image_hosts: &[String],
    snapshot: Option<&Path>,
) -> Result<BookDocument, IngestError> {
    let url = parse_url(url)?;
    if timeout_secs == 0 {
        return Err(IngestError::Timeout("source retrieval"));
    }
    let image_hosts = allowed_image_hosts
        .iter()
        .map(|name| {
            if name.trim() != name || name.contains(['*', '%', '/', '\\', '@', '?', '#']) {
                return Err(IngestError::UnsafeUrl("expected an exact image hostname"));
            }
            let host =
                Host::parse(name).map_err(|_| IngestError::UnsafeUrl("invalid image hostname"))?;
            Ok(host.to_string().trim_end_matches('.').to_owned())
        })
        .collect::<Result<Vec<_>, _>>()?;
    let deadline = Instant::now() + Duration::from_secs(timeout_secs.min(300));
    let fetched = fetch(url.clone(), &url, &[], deadline, MAX_TEXT_BYTES, false)?;
    import_fetched_chapter(fetched, assets_dir, &image_hosts, deadline, snapshot)
}

fn import_fetched_chapter(
    (url, media, raw): (Url, Option<String>, Vec<u8>),
    assets_dir: &Path,
    image_hosts: &[String],
    deadline: Instant,
    snapshot: Option<&Path>,
) -> Result<BookDocument, IngestError> {
    let html = decode(&raw, media.as_deref())?;
    let mut assets = BTreeMap::new();
    let (mut chapter, notes) = remote_chapter(
        &html,
        Some(&url),
        Some(assets_dir),
        image_hosts,
        deadline,
        &mut assets,
    )?;
    let hash = sha256_bytes(&raw);
    if let Some(provenance) = &mut chapter.provenance {
        provenance.source_sha256.clone_from(&hash);
        if snapshot.is_some() {
            provenance.source_locator = Some("source.html".into());
        }
    }
    let mut book = BookDocument::new(SourceFormat::Html, hash, &chapter.title, "und");
    book.chapters.push(chapter);
    book.footnotes = notes;
    book.assets = assets.into_values().collect();
    book.validate()?;
    if let Some(work) = snapshot {
        write_new(&work.join("source.html"), &raw)?;
        write_new(
            &work.join("source.html.json"),
            &serde_json::to_vec(&serde_json::json!({
                "sha256": book.source_sha256,
                "content_type": media,
            }))?,
        )?;
    }
    Ok(book)
}

pub fn import_html_files(
    paths: &[PathBuf],
    assets_dir: &Path,
) -> Result<BookDocument, IngestError> {
    let first = paths
        .first()
        .ok_or_else(|| invalid("HTML", "no chapter files"))?;
    if paths.len() > 20_000 {
        return Err(IngestError::Limit("HTML chapter count"));
    }
    let mut book = BookDocument::new(
        SourceFormat::Html,
        String::new(),
        source_title(first),
        "und",
    );
    let mut assets = BTreeMap::new();
    let mut digests = Vec::new();
    let mut chapter_files = BTreeMap::new();
    let mut link_targets = BTreeMap::new();
    for (index, path) in paths.iter().enumerate() {
        let raw = read_file(path, MAX_TEXT_BYTES)?;
        let digest = sha256_bytes(&raw);
        let html = decode(&raw, None)?;
        let root = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        let (mut current, notes, anchors) = chapter(
            &html,
            None,
            format!("ch{:04}", index + 1),
            (index + 1) as u32,
            book.footnotes.len(),
            true,
            |src, alt, id, authored_size| {
                if Url::parse(src).is_ok() && !src.to_ascii_lowercase().starts_with("file:") {
                    return Ok(None);
                }
                if src.starts_with('/') || src.contains(['\\', ':']) {
                    return Err(IngestError::UnsafePath(src.into()));
                }
                let raw_path = src.split(['?', '#']).next().unwrap_or("");
                let parts: Vec<_> = raw_path
                    .split('/')
                    .map(uri_part)
                    .collect::<Result<_, _>>()?;
                if parts.iter().any(|p| p == ".." || p.is_empty()) {
                    return Err(IngestError::UnsafePath(src.into()));
                }
                let dir = root.canonicalize().map_err(|e| io("resolve", root, e))?;
                let image_path = canonical_local(&dir, &dir.join(parts.join("/")))?;
                let bytes = read_file(&image_path, MAX_IMAGE_BYTES)?;
                let asset = store_image(assets_dir, &mut assets, &bytes, true)?;
                Ok(Some(if authored_size {
                    natural_image_block(id, asset, alt)
                } else {
                    image_block(id, asset, alt)
                }))
            },
        )?;
        let directory = root
            .canonicalize()
            .map_err(|error| io("resolve", root, error))?;
        let file = directory.join(
            path.file_name()
                .ok_or_else(|| invalid("HTML link", "chapter has no filename"))?,
        );
        let first = dom::first_bookmark(&current.blocks).map(str::to_owned);
        if link_targets
            .insert(file.clone(), (first, anchors))
            .is_some()
        {
            return Err(invalid("HTML link", "ambiguous saved chapter path"));
        }
        chapter_files.insert(current.id.clone(), file);
        if let Some(provenance) = &mut current.provenance {
            provenance.source_sha256 = digest.clone();
            provenance.source_locator = path
                .file_name()
                .and_then(std::ffi::OsStr::to_str)
                .map(str::to_owned);
        }
        digests.push(digest);
        book.chapters.push(current);
        book.footnotes.extend(notes);
    }
    for chapter in &mut book.chapters {
        bind_saved_links(
            &mut chapter.blocks,
            &chapter_files[&chapter.id],
            &link_targets,
        )?;
    }
    for note in &mut book.footnotes {
        let chapter = note
            .origin_chapter
            .as_ref()
            .and_then(|id| chapter_files.get(id))
            .ok_or_else(|| invalid("HTML link", "note has no source chapter"))?;
        bind_saved_links(&mut note.blocks, chapter, &link_targets)?;
    }
    book.source_sha256 = if let [only] = digests.as_slice() {
        only.clone()
    } else {
        sha256_bytes(digests.concat().as_bytes())
    };
    book.assets = assets.into_values().collect();
    book.validate()?;
    Ok(book)
}

fn bind_saved_links(
    blocks: &mut [revayat_core::Block],
    chapter: &Path,
    targets: &BTreeMap<PathBuf, (Option<String>, dom::Anchors)>,
) -> Result<(), IngestError> {
    dom::visit_runs(blocks, &mut |_, run| {
        let Some(link) = run.hyperlink.as_deref() else {
            return Ok(());
        };
        if link.starts_with('#') || Url::parse(link).is_ok() {
            return Ok(());
        }
        let (path, fragment) = link
            .split_once('#')
            .map_or((link, None), |(path, fragment)| (path, Some(fragment)));
        if path.starts_with('/') || path.is_empty() || path.contains('?') {
            return Err(invalid("HTML link", "unsupported saved chapter link"));
        }
        let mut target = chapter
            .parent()
            .ok_or_else(|| invalid("HTML link", "chapter has no source directory"))?
            .to_path_buf();
        for part in path.split('/') {
            match uri_part(part)?.as_str() {
                ".." if target.pop() => {}
                "" | ".." => return Err(invalid("HTML link", "invalid saved chapter path")),
                "." => {}
                name => target.push(name),
            }
        }
        let (first, anchors) = targets.get(&target).ok_or_else(|| {
            invalid(
                "HTML link",
                "destination is outside the selected chapter set",
            )
        })?;
        run.hyperlink = Some(match fragment.filter(|fragment| !fragment.is_empty()) {
            Some(fragment) => anchors.link(&uri_part(fragment)?)?,
            None => format!(
                "#{}",
                first
                    .as_deref()
                    .ok_or_else(|| invalid("HTML link", "chapter has no bookmark"))?
            ),
        });
        Ok(())
    })
}

mod response;
use response::{fetch, parse_url};

#[cfg(test)]
use {
    reqwest::{blocking::Client, redirect::Policy},
    response::{
        HttpResponse, dns_addresses, http_error, interpret_response, public, remaining,
        validate_destination,
    },
    std::{net::IpAddr, thread},
};

#[cfg(test)]
#[path = "../tests/internal/web_contracts.rs"]
mod web_contracts;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denies_nonpublic_addresses_even_when_mapped() {
        for s in [
            "100.64.0.1",
            "192.0.2.1",
            "198.18.0.1",
            "224.0.0.1",
            "::ffff:127.0.0.1",
            "2002:7f00:1::",
            "fe80::1",
            "64:ff9b::a9fe:a9fe",
        ] {
            assert!(!s.parse::<IpAddr>().is_ok_and(public), "{s}");
        }
        for s in ["1.1.1.1", "2606:4700:4700::1111"] {
            assert!(s.parse::<IpAddr>().is_ok_and(public), "{s}");
        }
    }
}
