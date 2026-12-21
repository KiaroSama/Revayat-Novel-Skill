use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use lopdf::{Dictionary, Document, Object, ObjectId, decode_text_string};
use revayat_core::sha256_bytes;
use serde::{Deserialize, Serialize};

use super::{MAX_PAGES, MAX_PDF_BYTES};
use crate::{IngestError, assets::read_file, error::invalid};

const MAX_NAVIGATION_ITEMS: usize = 100_000;
const MAX_TREE_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PdfDestination {
    Page {
        page: u32,
        view: String,
        coordinates: Vec<Option<f64>>,
    },
    Uri {
        uri: String,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfBookmark {
    pub title: String,
    pub level: usize,
    pub destination: PdfDestination,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfLink {
    pub page: u32,
    pub rect: [f64; 4],
    pub destination: PdfDestination,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfNavigation {
    pub page_count: usize,
    pub bookmarks: Vec<PdfBookmark>,
    pub links: Vec<PdfLink>,
    pub named_destinations: BTreeMap<String, PdfDestination>,
}

/// Read navigation and resolve every supported destination against physical PDF page order.
pub fn read_pdf_navigation(path: &Path, digest: &str) -> Result<PdfNavigation, IngestError> {
    let bytes = read_file(path, MAX_PDF_BYTES)?;
    if sha256_bytes(&bytes) != digest {
        return Err(invalid(
            "PDF navigation",
            "PDF digest differs from the reviewed file",
        ));
    }
    let doc = Document::load_mem(&bytes)?;
    navigation(&doc)
}

fn navigation(doc: &Document) -> Result<PdfNavigation, IngestError> {
    let pages = doc.get_pages();
    if pages.is_empty() || pages.len() > MAX_PAGES {
        return Err(invalid(
            "PDF navigation",
            "page count is empty or exceeds the limit",
        ));
    }
    let positions: BTreeMap<_, _> = pages.iter().map(|(&page, &id)| (id, page)).collect();
    if positions.len() != pages.len() {
        return Err(invalid("PDF navigation", "the page tree repeats an object"));
    }
    let catalog = doc.catalog()?;
    let mut destinations = BTreeMap::new();
    if let Some(dict) = optional(doc, catalog, b"Dests")? {
        for (name, target) in dict.as_dict()?.iter() {
            insert_destination(doc, &positions, &mut destinations, name, target)?;
        }
    }
    if let Some(names) = optional(doc, catalog, b"Names")?
        && let Some(tree) = optional(doc, names.as_dict()?, b"Dests")?
    {
        let mut remaining = MAX_NAVIGATION_ITEMS;
        gather_destinations(
            doc,
            &positions,
            &mut destinations,
            tree.as_dict()?,
            0,
            &mut remaining,
        )?;
    }
    let context = Navigation {
        doc,
        pages: &positions,
        named: &destinations,
    };
    let mut bookmarks = Vec::new();
    if let Some(root) = optional(doc, catalog, b"Outlines")? {
        context.bookmarks(root.as_dict()?, 1, &mut BTreeSet::new(), &mut bookmarks)?;
    }
    let mut links = Vec::new();
    for (page, id) in pages {
        let page_dict = doc.get_dictionary(id)?;
        let Some(entries) = optional(doc, page_dict, b"Annots")? else {
            continue;
        };
        for annotation in entries.as_array()? {
            let annotation = doc.dereference(annotation)?.1.as_dict()?;
            if annotation.get(b"Subtype")?.as_name()? != b"Link" {
                continue;
            }
            if links.len() >= MAX_NAVIGATION_ITEMS {
                return Err(IngestError::Limit("PDF navigation links"));
            }
            let values = annotation.get_deref(b"Rect", doc)?.as_array()?;
            let [x1, y1, x2, y2] = values.as_slice() else {
                return Err(invalid(
                    "PDF navigation",
                    "link rectangle must have four coordinates",
                ));
            };
            links.push(PdfLink {
                page,
                rect: [numeric(x1)?, numeric(y1)?, numeric(x2)?, numeric(y2)?],
                destination: context.destination(annotation)?,
            });
        }
    }
    let mut named_destinations = BTreeMap::new();
    for (name, target) in destinations {
        let name = decode_text_string(&Object::string_literal(name))?;
        if named_destinations.insert(name, target).is_some() {
            return Err(invalid(
                "PDF navigation",
                "named destinations have ambiguous text identities",
            ));
        }
    }
    Ok(PdfNavigation {
        page_count: positions.len(),
        bookmarks,
        links,
        named_destinations,
    })
}

fn optional<'a>(
    doc: &'a Document,
    dict: &'a Dictionary,
    key: &[u8],
) -> Result<Option<&'a Object>, IngestError> {
    if dict.has(key) {
        Ok(Some(dict.get_deref(key, doc)?))
    } else {
        Ok(None)
    }
}

fn insert_destination(
    doc: &Document,
    positions: &BTreeMap<ObjectId, u32>,
    destinations: &mut BTreeMap<Vec<u8>, PdfDestination>,
    name: &[u8],
    target: &Object,
) -> Result<(), IngestError> {
    if destinations.len() >= MAX_NAVIGATION_ITEMS {
        return Err(IngestError::Limit("PDF named destinations"));
    }
    if name.is_empty() || name.len() > 4096 {
        return Err(invalid(
            "PDF navigation",
            "named destination needs a bounded name",
        ));
    }
    let target = doc.dereference(target)?.1;
    let target = if let Object::Dictionary(dict) = target {
        dict.get_deref(b"D", doc)?
    } else {
        target
    };
    let parsed = local_destination(doc, positions, target.as_array()?)?;
    if destinations.insert(name.to_vec(), parsed).is_some() {
        return Err(invalid("PDF navigation", "duplicate named destination"));
    }
    Ok(())
}

fn gather_destinations(
    doc: &Document,
    pages: &BTreeMap<ObjectId, u32>,
    destinations: &mut BTreeMap<Vec<u8>, PdfDestination>,
    node: &Dictionary,
    depth: usize,
    remaining: &mut usize,
) -> Result<(), IngestError> {
    if depth >= MAX_TREE_DEPTH {
        return Err(IngestError::Limit("PDF named destination tree depth"));
    }
    *remaining = remaining
        .checked_sub(1)
        .ok_or(IngestError::Limit("PDF named destination tree size"))?;
    if let Some(entries) = optional(doc, node, b"Names")? {
        let (pairs, remainder) = entries.as_array()?.as_chunks::<2>();
        if !remainder.is_empty() {
            return Err(invalid(
                "PDF navigation",
                "named destination lacks a target",
            ));
        }
        for [name, target] in pairs {
            insert_destination(doc, pages, destinations, name.as_str()?, target)?;
        }
    }
    if let Some(kids) = optional(doc, node, b"Kids")? {
        for entry in kids.as_array()? {
            let child = doc.dereference(entry)?.1.as_dict()?;
            gather_destinations(doc, pages, destinations, child, depth + 1, remaining)?;
        }
    }
    Ok(())
}

struct Navigation<'a> {
    doc: &'a Document,
    pages: &'a BTreeMap<ObjectId, u32>,
    named: &'a BTreeMap<Vec<u8>, PdfDestination>,
}

impl Navigation<'_> {
    fn bookmarks(
        &self,
        root: &Dictionary,
        level: usize,
        visited: &mut BTreeSet<ObjectId>,
        bookmarks: &mut Vec<PdfBookmark>,
    ) -> Result<(), IngestError> {
        if level > MAX_TREE_DEPTH {
            return Err(IngestError::Limit("PDF bookmark depth"));
        }
        let mut next = root.get(b"First").ok();
        while let Some(link) = next {
            let id = link.as_reference()?;
            if !visited.insert(id) {
                return Err(invalid("PDF navigation", "cyclic or repeated bookmark"));
            }
            if bookmarks.len() >= MAX_NAVIGATION_ITEMS {
                return Err(IngestError::Limit("PDF bookmarks"));
            }
            let node = self.doc.get_dictionary(id)?;
            let title = decode_text_string(node.get_deref(b"Title", self.doc)?)?;
            if title.is_empty() || title.len() > 4096 {
                return Err(invalid(
                    "PDF navigation",
                    "bookmark title is empty or exceeds the limit",
                ));
            }
            bookmarks.push(PdfBookmark {
                title,
                level,
                destination: self.destination(node)?,
            });
            self.bookmarks(node, level + 1, visited, bookmarks)?;
            next = node.get(b"Next").ok();
        }
        Ok(())
    }

    fn destination(&self, node: &Dictionary) -> Result<PdfDestination, IngestError> {
        let direct = optional(self.doc, node, b"Dest")?;
        let action = optional(self.doc, node, b"A")?;
        let target = match (direct, action) {
            (Some(destination), None) => destination,
            (None, Some(action)) => {
                let action = action.as_dict()?;
                if action.has(b"Next") {
                    return Err(invalid(
                        "PDF navigation",
                        "linked navigation actions are unsupported",
                    ));
                }
                match action.get_deref(b"S", self.doc)?.as_name()? {
                    b"GoTo" => action.get_deref(b"D", self.doc)?,
                    b"URI" => {
                        let uri = decode_text_string(action.get_deref(b"URI", self.doc)?)?;
                        if uri.len() > 8192
                            || uri.chars().any(char::is_control)
                            || !["https://", "http://", "mailto:"]
                                .into_iter()
                                .any(|prefix| uri.starts_with(prefix) && uri.len() > prefix.len())
                        {
                            return Err(invalid("PDF navigation", "link URI is unsupported"));
                        }
                        return Ok(PdfDestination::Uri { uri });
                    }
                    _ => {
                        return Err(invalid(
                            "PDF navigation",
                            "unsupported link or bookmark action",
                        ));
                    }
                }
            }
            _ => {
                return Err(invalid(
                    "PDF navigation",
                    "link or bookmark needs one destination",
                ));
            }
        };
        match target {
            Object::Array(values) => local_destination(self.doc, self.pages, values),
            Object::String(name, _) | Object::Name(name) => self
                .named
                .get(name)
                .cloned()
                .ok_or_else(|| invalid("PDF navigation", "link names an absent destination")),
            _ => Err(invalid("PDF navigation", "unsupported destination object")),
        }
    }
}

fn local_destination(
    doc: &Document,
    pages: &BTreeMap<ObjectId, u32>,
    values: &[Object],
) -> Result<PdfDestination, IngestError> {
    let [page, view, coordinates @ ..] = values else {
        return Err(invalid("PDF navigation", "truncated local destination"));
    };
    let page = *pages
        .get(&page.as_reference()?)
        .ok_or_else(|| invalid("PDF navigation", "destination points outside the page tree"))?;
    let view = doc.dereference(view)?.1.as_name()?;
    let count = match view {
        b"Fit" | b"FitB" => 0,
        b"FitH" | b"FitV" | b"FitBH" | b"FitBV" => 1,
        b"XYZ" => 3,
        b"FitR" => 4,
        _ => return Err(invalid("PDF navigation", "unsupported destination view")),
    };
    if coordinates.len() != count {
        return Err(invalid(
            "PDF navigation",
            "local destination has incorrect coordinates",
        ));
    }
    let coordinates = coordinates
        .iter()
        .map(|point| {
            let point = doc.dereference(point)?.1;
            if matches!(point, Object::Null) && view != b"FitR" {
                Ok(None)
            } else {
                Ok(Some(numeric(point)?))
            }
        })
        .collect::<Result<_, IngestError>>()?;
    Ok(PdfDestination::Page {
        page,
        view: String::from_utf8_lossy(view).into_owned(),
        coordinates,
    })
}

fn numeric(object: &Object) -> Result<f64, IngestError> {
    let value = match object {
        Object::Integer(value) => *value as f64,
        Object::Real(value) => *value,
        _ => {
            return Err(invalid(
                "PDF navigation",
                "destination coordinate must be numeric",
            ));
        }
    };
    if !value.is_finite() {
        return Err(invalid(
            "PDF navigation",
            "destination coordinate must be finite",
        ));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use lopdf::{Object, dictionary};

    use super::*;

    fn fixture(point: i32, outline: bool) -> Document {
        let mut doc = Document::with_version("1.7");
        let pages = doc.new_object_id();
        let left = doc.new_object_id();
        let right = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages });
        let target = |top: i32| {
            Object::Array(vec![
                right.into(),
                "XYZ".into(),
                0.into(),
                top.into(),
                Object::Null,
            ])
        };
        let link = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Link",
            "Rect" => vec![0.into(), 1.into(), 2.into(), 3.into()],
            "A" => dictionary! { "S" => "GoTo", "D" => target(point) },
        });
        doc.objects.insert(
            left,
            dictionary! {
                "Type" => "Page", "Parent" => pages, "Annots" => vec![link.into()],
            }
            .into(),
        );
        doc.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Count" => 2, "Kids" => vec![left.into(), right.into()],
            }
            .into(),
        );
        let mut root = dictionary! {
            "Type" => "Catalog", "Pages" => pages,
            "Dests" => dictionary! { "opening" => target(12) },
        };
        if outline {
            let bookmark = doc.add_object(dictionary! {
                "Title" => Object::string_literal("Chapter opening"),
                "Dest" => "opening",
            });
            let outlines =
                doc.add_object(dictionary! { "Type" => "Outlines", "First" => bookmark });
            root.set("Outlines", outlines);
        }
        let root = doc.add_object(root);
        doc.trailer.set("Root", root);
        doc
    }

    #[test]
    fn edition_navigation_tracks_moved_targets_and_missing_bookmarks() -> Result<(), IngestError> {
        let reviewed = navigation(&fixture(12, true))?;
        let moved = navigation(&fixture(24, true))?;
        let missing = navigation(&fixture(12, false))?;
        assert_eq!(reviewed.page_count, 2);
        assert_eq!(reviewed.bookmarks, moved.bookmarks);
        assert_ne!(reviewed.links, moved.links);
        assert_eq!(reviewed.links, missing.links);
        assert_eq!(reviewed.bookmarks.len(), 1);
        assert!(missing.bookmarks.is_empty());
        assert_eq!(
            reviewed.bookmarks[0].destination,
            reviewed.links[0].destination
        );
        assert_eq!(
            reviewed.named_destinations["opening"],
            reviewed.links[0].destination
        );
        Ok(())
    }
}
