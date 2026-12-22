# Extraction, OCR and difficult books

## Choose the intake route

Run `revayat-novel doctor` and start the workflow log beside the intended Word file. Preserve the original and use a new work directory for the first extraction.

```sh
revayat-novel extract "source/book.pdf" --out "translation work"
```

The native PDF route uses `lopdf` for PDF objects and `hayro` for page interpretation and rasterization. Inspect the extraction report and compare the Book IR with the source. Record page count, dimensions and orientation, text order, notes, and image locations. A selectable text layer can still be incomplete or garbled.

| PDF | What to check |
| --- | --- |
| Digital | Read the native text and verify its reading order and coverage. |
| Scanned | Compare recognized text against every relevant source page. Keep the original scan. |
| Mixed | Retain good native text. Check textless and garbled pages individually before deciding which need OCR. |

A textless page may be a plate, a blank, or a scan containing prose. Do not infer its role from the overall share of textual pages. A plate or blank needs evidence of its role. Unknown coverage blocks delivery.

## Source-complete OCR evidence

`revayat-novel doctor` reports optional Tesseract availability. Run the OCR sidecar command with the source PDF and work path. Use `revayat-novel ocr-sidecar --help` for source-language options; recognition needs the source language rather than Persian by default.

```sh
revayat-novel ocr-sidecar "source/book.pdf" --out "translation work"
```

Install required language data through the operating system's Tesseract installation. If the tool or language data is missing, record the omitted coverage. Review page identities, geometry, and recognized words against the original. Pay particular attention to names, numbers, page edges, columns, and mixed-script passages. Keep the sidecar and its source identity; incompatible or partial OCR evidence does not authorize a full book. Keep usable native text and do not infer bold or italics from OCR font styles. If the sidecar or scan processing produced a replacement page, verify that its identity and placement match the source before reuse.

The version 2 sidecar keeps the raw OCR words and confidence scores in `pages`.
The `layout` field identifies the exact raster used on each page by SHA-256,
pixel dimensions and `raster_basis`. A single upright image that fills the PDF
page can be recognized at its native resolution. Other PDF pages use a rendered
page at `raster_dpi`. For PDF input, open the raster at `review_image`, relative
to the work directory, beside the original page when reviewing.

The ordered layout suggestions include OCR lines and possible illustrations
detected in the remaining ink. Each line points to its OCR words by index and
records the lowest available confidence, or `null` when a word has no score.
Layout boxes use `[x, y, width, height]` in raster pixels from the top left.
Raw word boxes use `[left, top, right, bottom]`. The suggestions are sorted by
visual position. Check the actual reading order and coverage, especially for
columns, pale artwork, overlapping text and images, or fragmented candidates.

## Image fidelity

Retain the original assets byte for byte, with encoded format, SHA-256, pixel dimensions, and authored placement where available. A resized drawing may still refer to original image bytes. If the illustration is part of an entire scan rather than a separate image object, any crop is a derivative. Keep the source page intact and record the crop coordinates and source identity. Never label a crop, deskewed image, or cleaned scan as the original.

If a watermark or poor scan interferes with recognition, follow [watermarks.md](watermarks.md) and run `revayat-novel clean-scan survey`, `revayat-novel clean-scan preview`, and `revayat-novel clean-scan run` for a single page. For multiple rasters, use `revayat-novel clean-scan batch` and review every failed item before proceeding. Keep the original PDF and compare the separate PNG results. A cleanup derivative provides no OCR coverage evidence. Compare the result and use a cleaned copy only for the role it was verified to serve.

## When extraction is incomplete

Verify chapter boundaries, tables, columns, captions, and embedded text against the source before dispatching worksheets. If the source cannot be represented faithfully, keep the original, record the affected units, and obtain a faithful supported copy or transcribe uncertain content under review. Do not synthesize missing source text from context. A corrected or reimported source goes into a new work directory; it does not overwrite an existing translation.

Use the PDF page route or the pageless chunk route described in [multi-agent-workflow.md](multi-agent-workflow.md). Keep the title, names, and specialist terms pending until Stage 1 checks their sources and locks the chosen forms.

## Plain text and chapter directories

Use `revayat-novel extract <chapter.txt> --out <work>` or pass a single
`.md` file. The command reads UTF-8 paragraphs and preserves Markdown
delimiters as literal text. Plain text defaults to `en`. Set
`--source-lang ja` or another valid language tag when needed.
The limit is 16 MiB per plain-text file. For a larger source, divide it at
chapter boundaries and prepare a faithful HTML chapter set or EPUB.

A directory import selects only `.html` and `.htm` files and sorts paths
lexically. Use zero-padded filenames such as `01.html` and `02.html` to
keep the desired reading order. For a collection of plain text chapters,
prepare a faithful HTML chapter set or EPUB first.

## EPUB and DOCX

EPUB is the best source when you have a choice: it is already structured, so
headings, emphasis, block quotes, lists and image references need no guessing.
Spine order is authoritative. Before dispatch, follow
[EPUB integrity and recovery](epub-integrity.md): restore missing chapters,
images or note targets in the source package, never delete their references.
An unspecified source language uses EPUB metadata; an explicit override wins.
Footnotes are recovered from
`epub:type="noteref"` links and from `<sup><a href="#id">` markers, with the
note body pulled from the element the link points at and its leading `1.`
stripped - Word numbers footnotes itself.

An ordinary link's target travels on its block as `links`, the same field the
DOCX reader fills, so one place in the builder rebuilds both. The spine is one
book, so a link into another spine document is an *internal* link once the
documents are concatenated: `c2.xhtml#later` becomes `#later`, and the anchor it
points at is carried on the block that owns it. Only the anchors something
actually links to are kept - a book is full of ids nothing points at. A link to
a whole document with no fragment has nothing to point at once the file
boundaries are gone; the words stay, the target does not, and
`link-to-a-whole-document` in `book["source"]["epub_warnings"]` says so.

DOCX input reads the OOXML package directly. Check body order, inherited styles, section geometry, native notes, tables, hyperlinks, running heads, and drawing relationships. For content that the importer refuses or cannot preserve, use the recovery notes in [docx-intake-integrity.md](docx-intake-integrity.md). Resolve defects in a faithful copy, and retain the original.

## What the Book IR holds

`book.json` is authoritative. It tracks the extracted source, chapters, ordered blocks and runs, assets, notes, and page geometry where available. Assets retain original checksums and dimensions. Do not rebuild from a Markdown export or edit the structured book by hand. Use the locked merge and editorial operations in the [six-stage workflow](multi-agent-workflow.md).

## Reviewed OCR on PDF pages

Use `extract INPUT --source-lang ja --out WORK` to override a missing or incorrect language.
Treat the OCR language and the book language separately. For example Tesseract uses
`jpn` for Japanese. Retain the original source and sidecar bytes.

Prepare a JSON review containing `source_sha256`, `ocr_sidecar_sha256` and an ordered
`pages` array with the physical `page_number` and a `content` object for each detected scan.
Use `{"role":"plate"}` for a verified image or
`{"role":"prose_only","paragraphs":["Reviewed text"]}` for a verified transcript.
If a prose-only page has illustration candidates, check each candidate against
the original and set `"rejected_illustration_candidates":true` only after
confirming that the suggestions contain no authored images. For a mixed page,
write corrected paragraphs and checked figures in source reading order. For
example, a mixed page with a caption can use this `content` object.

```json
{
  "role": "mixed",
  "items": [
    {"paragraph": "Reviewed text above the illustration."},
    {"figure": {"bbox_px": [10, 20, 200, 100], "caption": "Reviewed caption."}},
    {"paragraph": "Reviewed text below the illustration."}
  ]
}
```

Each figure uses original raster pixel coordinates. The crop retains those
pixels and the corresponding placement size. Use the shorter
`{"figure":[10,20,200,100]}` form for a figure without a caption. With a
version 2 `native_pdf_image` raster, the sidecar already identifies the native
image. If OCR used a rendered page, supply `native_raster_sha256` in the mixed
`content` object and measure the crop from the original embedded image. Mixed
adoption requires a single upright native raster that fills the source page.
If the content cannot be verified or represented, retain the source page and
resolve the segmentation before approving delivery. Start a new work directory
and supply both `--ocr-sidecar FILE` and `--ocr-review FILE` to `extract`.
