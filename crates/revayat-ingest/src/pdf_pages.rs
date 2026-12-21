use std::{collections::BTreeSet, fs, path::Path};

use hayro_syntax::Pdf;
use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};
use revayat_core::{PageGeometry, sha256_bytes};
use serde::{Deserialize, Serialize};

use crate::{
    IngestError,
    assets::{read_file, write_new},
    error::{invalid, io},
    pdf::{MAX_PAGES, MAX_PDF_BYTES, typeset_geometry},
};

pub const PDF_SOURCE_FILENAME: &str = "source.pdf";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfSourcePage {
    pub page_number: u32,
    pub relative_pdf: String,
    pub sha256: String,
    pub geometry: PageGeometry,
    pub scanned: bool,
}

impl PdfSourcePage {
    pub const CENSUS_VERSION: u8 = crate::pdf::CENSUS_VERSION;

    pub fn census(source: &Path, expected_sha256: &str) -> Result<Vec<Self>, IngestError> {
        census(source, expected_sha256, |_, _| Ok(()))
    }
}

pub fn stage_pdf_source(input: &Path, work: &Path, digest: &str) -> Result<(), IngestError> {
    let bytes = read_file(input, MAX_PDF_BYTES)?;
    if sha256_bytes(&bytes) != digest {
        return Err(invalid("PDF", "source changed during intake"));
    }
    write_new(&work.join(PDF_SOURCE_FILENAME), &bytes)
}

pub fn split_source_pages(
    source: &Path,
    expected_sha256: &str,
    out: &Path,
) -> Result<Vec<PdfSourcePage>, IngestError> {
    census(source, expected_sha256, |name, bytes| {
        write_new(&out.join(name), bytes)
    })
}

fn census(
    source: &Path,
    expected_sha256: &str,
    mut publish: impl FnMut(&str, &[u8]) -> Result<(), IngestError>,
) -> Result<Vec<PdfSourcePage>, IngestError> {
    if !fs::symlink_metadata(source).is_ok_and(|meta| meta.file_type().is_file()) {
        return Err(invalid("PDF", "source-missing"));
    }
    let bytes = read_file(source, MAX_PDF_BYTES)?;
    if sha256_bytes(&bytes) != expected_sha256 {
        return Err(invalid("PDF", "source-hash-mismatch"));
    }
    let document = Document::load_mem(&bytes)?;
    let interpreted = Pdf::new(bytes).map_err(|error| invalid("PDF", format!("{error:?}")))?;
    let pages = document.get_pages();
    if pages.is_empty() || pages.len() > MAX_PAGES || pages.len() != interpreted.pages().len() {
        return Err(invalid("PDF", "invalid source page census"));
    }
    let page_ids: BTreeSet<_> = pages.values().copied().collect();
    let summary = crate::pdf::inspect_pdf_document(&interpreted)?;
    let mut result = Vec::with_capacity(pages.len());
    for ((page_number, page_id), page) in pages.into_iter().zip(summary.pages) {
        let mut subset = single_page(&document, page_id, &page_ids)?;
        let mut bytes = Vec::new();
        let filename = format!("page-{page_number:04}.pdf");
        subset
            .save_to(&mut bytes)
            .map_err(|error| io("serialize page of", source, error))?;
        let sha256 = sha256_bytes(&bytes);
        publish(&filename, &bytes)?;
        result.push(PdfSourcePage {
            page_number,
            relative_pdf: format!("source/{filename}"),
            sha256,
            geometry: typeset_geometry(page.width_pt, page.height_pt, page.typeset_text)?,
            scanned: page.scanned,
        });
    }
    Ok(result)
}

fn single_page(
    document: &Document,
    page_id: ObjectId,
    page_ids: &BTreeSet<ObjectId>,
) -> Result<Document, IngestError> {
    let mut selected = document.get_dictionary(page_id)?.clone();
    let mut ancestors = BTreeSet::new();
    let mut parent = selected.get(b"Parent").and_then(Object::as_reference).ok();
    while let Some(id) = parent {
        if !ancestors.insert(id) || ancestors.len() > 128 {
            return Err(invalid("PDF", "cyclic or overdeep page tree"));
        }
        let dictionary = document.get_dictionary(id)?;
        for key in [b"Resources".as_slice(), b"MediaBox", b"CropBox", b"Rotate"] {
            if !selected.has(key)
                && let Ok(value) = dictionary.get(key)
            {
                selected.set(key.to_vec(), value.clone());
            }
        }
        parent = dictionary
            .get(b"Parent")
            .and_then(Object::as_reference)
            .ok();
    }

    let mut subset = Document::with_version(&document.version);
    let inherited_catalog = document.catalog()?;
    let mut catalog = dictionary! { "Type" => "Catalog" };
    for key in [b"OCProperties".as_slice(), b"Version"] {
        if let Ok(value) = inherited_catalog.get(key) {
            catalog.set(key.to_vec(), value.clone());
        }
    }
    let mut pending = BTreeSet::new();
    selected.remove(b"Parent");
    references(&Object::Dictionary(selected.clone()), &mut pending);
    references(&Object::Dictionary(catalog.clone()), &mut pending);
    while let Some(id) = pending.pop_first() {
        if page_ids.contains(&id) || ancestors.contains(&id) || subset.objects.contains_key(&id) {
            continue;
        }
        let object = document.get_object(id)?.clone();
        references(&object, &mut pending);
        subset.max_id = subset.max_id.max(id.0);
        subset.objects.insert(id, object);
    }
    subset.max_id = subset.max_id.max(page_id.0);
    let tree = subset.add_object(
        dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(page_id)], "Count" => 1 },
    );
    selected.set("Parent", tree);
    subset.objects.insert(page_id, selected.into());
    catalog.set("Pages", tree);
    let root = subset.add_object(catalog);
    subset.trailer.set("Root", root);
    subset.renumber_objects();
    Ok(subset)
}

fn references(object: &Object, output: &mut BTreeSet<ObjectId>) {
    let dictionary = |dict: &Dictionary, output: &mut BTreeSet<ObjectId>| {
        for (_, value) in dict.iter() {
            references(value, output);
        }
    };
    match object {
        Object::Reference(id) => {
            output.insert(*id);
        }
        Object::Array(values) => {
            for value in values {
                references(value, output);
            }
        }
        Object::Dictionary(dict) => dictionary(dict, output),
        Object::Stream(stream) => dictionary(&stream.dict, output),
        _ => {}
    }
}
