use crate::{
    OoxmlError,
    opc::{Relationship, W, child},
    reader::{Intake, block_id, measure, on},
};
use revayat_core::{Block, TableCell, TableRow};
use roxmltree::Node;
use std::collections::BTreeMap;
impl Intake<'_> {
    pub(crate) fn table(
        &mut self,
        n: Node<'_, '_>,
        rels: &BTreeMap<String, Relationship>,
    ) -> Result<Block, OoxmlError> {
        let mut rows: Vec<TableRow> = Vec::new();
        let mut active: BTreeMap<u32, (usize, usize, u32)> = BTreeMap::new();
        validate_children(n, &["tblPr", "tblGrid", "tr"])?;
        for row in n.children().filter(|c| c.has_tag_name((W, "tr"))) {
            validate_children(row, &["trPr", "tblPrEx", "tc"])?;
            let (grid_before, grid_after) = row_offsets(row)?;
            let mut output = TableRow {
                header: child(row, W, "trPr")
                    .and_then(|p| child(p, W, "tblHeader"))
                    .is_some_and(on),
                cant_split: row_cant_split(row)?,
                cells: Vec::new(),
                grid_before,
                grid_after,
            };
            let mut next = BTreeMap::new();
            let mut horizontal_origin: Option<usize> = None;
            // A horizontal group crossing a vertical merge cannot be represented
            // safely without resolving both merge axes together.
            let cells = || row.children().filter(|c| c.has_tag_name((W, "tc")));
            let has_horizontal = cells().any(|c| {
                child(c, W, "tcPr")
                    .and_then(|p| child(p, W, "hMerge"))
                    .is_some()
            });
            if has_horizontal
                && (!active.is_empty()
                    || cells().any(|c| {
                        child(c, W, "tcPr")
                            .and_then(|p| child(p, W, "vMerge"))
                            .is_some()
                    }))
            {
                return Err(OoxmlError::Unsupported(
                    "combined horizontal and vertical cell merges".into(),
                ));
            }
            let mut col = grid_before;
            for cell in row.children().filter(|c| c.has_tag_name((W, "tc"))) {
                let prop = child(cell, W, "tcPr");
                let span = prop
                    .and_then(|p| child(p, W, "gridSpan"))
                    .map_or(Ok(1), |p| measure(p, "val"))?;
                col = col
                    .checked_add(span)
                    .filter(|n| *n <= 256 && span > 0)
                    .ok_or_else(|| OoxmlError::Limit("table columns".into()))?;
                let blocks = self.blocks(cell, rels)?;
                let mut horizontal = prop
                    .into_iter()
                    .flat_map(|p| p.children().filter(|c| c.has_tag_name((W, "hMerge"))));
                let merge = horizontal.next();
                if horizontal.next().is_some() {
                    return Err(OoxmlError::Package("duplicate horizontal merge".into()));
                }
                match merge.map(|m| m.attribute((W, "val")).unwrap_or("continue")) {
                    Some("restart") => horizontal_origin = Some(output.cells.len()),
                    Some("continue") => {
                        let origin = horizontal_origin.ok_or_else(|| {
                            OoxmlError::Package("horizontal span without a matching origin".into())
                        })?;
                        if blocks
                            .iter()
                            .any(|b| !matches!(b, Block::Paragraph { runs, .. } if runs.is_empty()))
                        {
                            return Err(OoxmlError::Unsupported(
                                "authored content in a merged continuation cell".into(),
                            ));
                        }
                        let cell = &mut output.cells[origin];
                        cell.grid_span = Some(
                            cell.grid_span
                                .unwrap_or(1)
                                .checked_add(span)
                                .filter(|n| *n <= 256)
                                .ok_or_else(|| OoxmlError::Limit("table columns".into()))?,
                        );
                        continue;
                    }
                    Some(_) => return Err(OoxmlError::Package("invalid horizontal merge".into())),
                    None => horizontal_origin = None,
                }
                if let Some(v) = prop.and_then(|p| child(p, W, "vMerge")) {
                    if v.attribute((W, "val")) == Some("restart") {
                        next.insert(col - span, (rows.len(), output.cells.len(), span));
                    } else {
                        let key = col - span;
                        let &(ri, ci, previous_span) = active
                            .get(&key)
                            .filter(|(_, _, s)| *s == span)
                            .ok_or_else(|| {
                                OoxmlError::Package(
                                    "vertical span without a matching origin".into(),
                                )
                            })?;
                        if blocks.iter().any(|b| {
                            !matches!(b, Block::Paragraph { runs, .. }
                                    if runs.is_empty() && b.page_break_before().is_none())
                        }) {
                            return Err(OoxmlError::Unsupported(
                                "authored content in a merged continuation cell".into(),
                            ));
                        }
                        let start = &mut rows[ri].cells[ci];
                        start.row_span = Some(start.row_span.unwrap_or(1) + 1);
                        next.insert(key, (ri, ci, previous_span));
                        continue;
                    }
                }
                output.cells.push(TableCell {
                    blocks,
                    grid_span: (span > 1).then_some(span),
                    row_span: None,
                });
            }
            if col.saturating_add(grid_after) > 256 {
                return Err(OoxmlError::Limit(
                    "table columns including grid offsets".into(),
                ));
            }
            rows.push(output);
            active = next;
        }
        Ok(Block::Table {
            id: block_id(n, 0),
            rows,
        })
    }
}

fn validate_children(node: Node<'_, '_>, allowed: &[&str]) -> Result<(), OoxmlError> {
    if let Some(child) = node.children().filter(Node::is_element).find(|child| {
        let name = child.tag_name().name();
        child.tag_name().namespace() != Some(W)
            || !(allowed.contains(&name)
                || matches!(name, "bookmarkStart" | "bookmarkEnd" | "proofErr"))
    }) {
        return Err(OoxmlError::Unsupported(format!(
            "table container element {}",
            child.tag_name().name()
        )));
    }
    Ok(())
}

pub(crate) fn row_offsets(row: Node<'_, '_>) -> Result<(u32, u32), OoxmlError> {
    let props = child(row, W, "trPr");
    let offset = |name| {
        props
            .and_then(|p| child(p, W, name))
            .map_or(Ok(0), |grid| measure(grid, "val"))
    };
    Ok((offset("gridBefore")?, offset("gridAfter")?))
}

/// Preserve the explicit row property separately from inherited table styles.
pub(crate) fn row_cant_split(row: Node<'_, '_>) -> Result<Option<bool>, OoxmlError> {
    let mut controls = row
        .children()
        .filter(|p| p.has_tag_name((W, "trPr")))
        .flat_map(|p| p.children().filter(|c| c.has_tag_name((W, "cantSplit"))));
    let Some(control) = controls.next() else {
        return Ok(None);
    };
    if controls.next().is_some() {
        return Err(OoxmlError::Package(
            "duplicate Word cantSplit property".into(),
        ));
    }
    match control.attribute((W, "val")) {
        None | Some("1" | "true" | "on") => Ok(Some(true)),
        Some("0" | "false" | "off") => Ok(Some(false)),
        Some(_) => Err(OoxmlError::Unsupported(
            "invalid Word cantSplit value".into(),
        )),
    }
}
