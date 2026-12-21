use super::*;

pub fn native_scan_rasters(
    path: &Path,
    selection: &BTreeSet<u32>,
    out: &Path,
) -> Result<BTreeMap<u32, PathBuf>, IngestError> {
    if selection.is_empty() {
        return Ok(BTreeMap::new());
    }
    let pdf = open(read_file(path, MAX_PDF_BYTES)?)?;
    let cache = InterpreterCache::new();
    let mut emitted = BTreeMap::new();
    let mut output = ImageOutput {
        dir: out,
        records: BTreeMap::new(),
        seen: HashMap::new(),
        derivations: None,
    };
    for number in selection {
        let page = number
            .checked_sub(1)
            .and_then(|i| pdf.pages().get(i as usize))
            .ok_or_else(|| invalid("PDF OCR", "requested page outside the source"))?;
        let (content, _, _) = interpret(page, &cache, Some(&mut output))?;
        if content.native_raster_reliable
            && let [Content::Image(asset, _)] = content.content.as_slice()
        {
            emitted.insert(*number, out.join(&asset.rel_path));
        }
    }
    Ok(emitted)
}
