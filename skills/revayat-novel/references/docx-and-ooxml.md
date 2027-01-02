# The Word document

## Build options

```sh
revayat-novel build "translation work" --out "delivery/book.fa.docx"
```

The Rust OOXML writer takes a work directory with its Book IR and assets. Use `revayat-novel build --help` for options supported by the installed binary. The default Persian face is the bundled static Vazirmatn, under `skills/revayat-novel/assets/fonts/vazirmatn/`. Check `w:rFonts`, its `w:cs` value, and the embedded font parts. Keep Persian text in logical order. Use `w:bidi` and `<w:jc w:val="start"/>` with [RLI/PDI isolation](persian-typography.md#mixed-persian-and-latin) at mixed-script sentence boundaries.

Carry through the source's dimensions, margins, orientation and authored section breaks where present. A pageless source needs an agreed output geometry. Persian reflows, so physical page dimensions do not imply identical line or page breaks.

## What gets built

Everything below is a real Word structure, not a visual imitation.

**Ordered tables.** A `Block::Table` in Book IR records rows, cell spans,
grid offsets and header rows. The writer emits each cell's blocks in order,
including nested tables, drawings, authored blank paragraphs and page or
scene controls. Keep blank cells and verify their row and column positions
against the source.

**Right-to-left, at three levels.** `w:bidi` in the section properties makes the
section RTL; `w:bidi` on each paragraph sets its base direction; `w:rtl` on each
Persian run marks its characters. Latin runs deliberately carry no `w:rtl`, so
a name inside a Persian sentence stays left-to-right - see
`persian-typography.md`.

**Real footnotes.** A `word/footnotes.xml` part, related from the document and
declared in `[Content_Types].xml`, with Word's reserved separator entries at ids
-1 and 0 and content from 1 up. Each marker in the body is a `w:footnoteReference`
in a run styled `FootnoteReference`. Word paginates them itself, so a note lands
at the foot of whichever page its marker ends up on - which a manual superscript
plus an endnote list cannot do.

`FootnoteText` and `FootnoteReference` styles are created by the builder: the
default Word template declares them as latent but does not define them.

**A clickable table of contents.** Each heading gets a `w:bookmarkStart` /
`w:bookmarkEnd` pair with a stable anchor (`rv_0001`). The TOC is a genuine
`TOC \o "1-N" \h \z \u` field, and its *cached result* is a list of
`w:hyperlink w:anchor` links. That single construct covers both cases: Word
rebuilds the field with page numbers when fields update (`w:updateFields` is set,
so it offers to on open), and a viewer that never updates fields still shows a
working clickable list rather than a blank page.

**Pictures at their real size.** Each image is placed with an explicit
`wp:extent` in EMU derived from the points recorded at extraction. If the source
gave no physical size - EPUB is reflowable and has none - pixels are converted
at 96 DPI. Anything wider than the text block is scaled down with its aspect
ratio preserved.

**Sections, and the running heads on them.** A DOCX that changes page size,
orientation or margins partway through arrives as `book["sections"]`, each entry
naming the block it opens at, and the builder emits a real `w:sectPr` for each.
`book["page"]` still reports the first section's geometry, which is what a stage
with no page in hand reads. Final render QA does not: it measures each rendered
page against the declared geometry it is nearest to, so a landscape section 3 is
not reported as a page-size failure.

**Order is checked separately, and twice.** Nearest-geometry matching asks only
whether a page's size is one the book allows, so sections that came out in the
wrong order are three runs of individually legal pages and pass. `doc-qa`
therefore also compares the built `w:sectPr` sequence with `book["sections"]` -
count, ordered size, orientation, start type - and requires the rendered page
shapes to be a walk *forward* through the declared sequence. The first sees a
section duplicated while another is dropped, which leaves no trace on paper; the
second sees a renderer that disagreed with its own package. Adjacent sections of
the same trim, and repeated pages inside one section, are ambiguous by nature
and pass.

A section carries the heads and feet the author wrote, as pieces:

```json
{"headers": {"default": {"paragraphs": [
    {"align": "center", "pieces": [
        {"id": "rh0001", "text": "Pride and Prejudice", "target": null},
        {"tab": true},
        {"field": " PAGE "}]}]}},
 "footers": {}}
```

Only the slots a section *defines* appear - `default`, `first`, `even` - and a
missing one inherits from the section before, exactly as Word resolves it.

**The heads are translated, not copied.** Each piece with prose becomes an
ordinary worksheet unit (`rhNNNN`, kind `header` or `footer`), so it goes out
through the same `@@ id kind` protocol as the body, is checked by `falint`, and
is counted by `qa check` - which reports `untranslated-running-head` for one
that never came back. A tab and a `PAGE` field are layout, not language, so a
translator is never shown either.

An untranslated head is **left off the page**, and the builder warns. It is not
copied through in English: a running head prints on every page, and an English
title across a Persian one is worse than no running head at all. That judgement
is why these were dropped wholesale before; the answer was to carry them in
Persian rather than to drop them.

**The generated page number yields to the author's.** Generated numbering is available
because most sources have no foot of their own. When the first section brings
one, the generated number is not added - two things where the author put one is
not fidelity, and the author's foot may well be a page number already.

**Structure.** `Heading 1`–`Heading 6` styles, `Quote` for block quotes,
`Caption` for captions, `List Bullet` / `List Number` for lists, `Title` and
`Subtitle` for the front matter. Page size and margins come from `book.page`.

## Literal line controls

Notes and raw internal hyperlinks use native `w:br` / `w:tab` controls, not layout
characters hidden inside `w:t`. CRLF represents one logical break. Package QA
compares note text literally after interpreting markup on the IR side only;
edge controls and literal markup examples are not stripped or parsed again.
`footnote-control-text`, `link-control-text`, `footnote-text-mismatch` and
`link-text-mismatch` require rebuilding from current reviewed IR, not editing the
package or suppressing its findings. Link control comparison applies to declared
control-bearing source labels; this is not universal hyperlink translation QA.

## Verifying the result

Run `revayat-novel qa docx <candidate.docx> --work <work> --json` against the actual output and Book IR. Review the top-level `findings` and `counts`, including any `font-embedding` error. A missing font part can refuse before the report. Check the specific stderr diagnostic and [the findings guide](findings.md). Use `revayat-novel render-qa <candidate.docx> --out <render-dir>` for a Word or LibreOffice render. Inspect the pages and follow [review evidence and delivery](review-contracts.md) before running `revayat-novel doc-qa check <candidate.docx> --work <work>`.

```bash
revayat-novel qa docx --help
```

This reads the saved package, not the builder's own report - and it reads it as
**OPC**: the XML is parsed with namespaces, the content types are resolved through
the Default and Override rules, and the relationship targets are resolved to part
names. That matters because the same document has many legal serialisations: a
regex looking for one spelling of a tag rejected a package whose relationships
used a different prefix, and passed a truncated part, where a parse simply fails.
The archive is bounded before it is read - a member that would write outside the
package, or one that expands past a ceiling, is refused rather than examined.

The rows below are the ones this reference is about; `references/findings.md` has
every code:

| Code | Severity | Meaning |
| --- | --- | --- |
| `part-malformed` / `part-root-wrong` | error | a required part does not parse, or its root is not the one the format specifies |
| `footnotes-lost` | error | the book places notes and the document has no reference at all |
| `footnotes-relationship-missing` | error | references, and no footnotes relationship for Word to resolve them through |
| `footnotes-part-missing` | error | the footnotes relationship resolves to a part that is not in the package |
| `footnote-body-missing` | error | a reference with no matching footnote |
| `footnote-reference-duplicated` | error | two markers on one note, so one sentence is footnoted by the other's text |
| `footnote-text-mismatch` | error | the notes in the document are not the notes in the book, compared in reading order and by content |
| `footnotes-content-type` | error | the part is not declared in `[Content_Types].xml` |
| `picture-aspect` / `picture-too-wide` | error | a picture is drawn at a shape or a width the builder's fitting never produces |
| `images-lost` | error | fewer pictures in the package than in the book |
| `dead-link` | error | a TOC entry points at a bookmark that does not exist |
| `no-rtl` | warning | no `w:bidi` element - the document is not RTL |

The note checks compare the **book's** inventory with what the package places, in
reading order, by content: the correspondence is the sequence of note texts, not
the numeric ids, which Word allocates and renumbers. Matching ids cannot see a
substituted body, and a set of ids cannot see a duplicated reference.

The package check compares authored text, note anchors, image placement and page
geometry against the current Book IR. Inspect the rendered pages for visual
problems such as clipped text and broken joins. `doc-qa check --work` confirms
that the exact DOCX and reviewed raster files still match the delivery record.

## Source font roles

Before layout, inspect representative pages and list the source font, size,
weight, posture and purpose of each distinct text run. Check title pages,
headings, opening capitals, body text, thoughts, credits and links. For a
scanned or outlined heading, use the visible page as the reference. A PDF
subset name alone cannot tell you whether the design changed.

Map each role to a Persian-capable face. Prefer the source family if it
shapes Persian correctly and permits the intended embedding. Otherwise
choose a compatible Persian face with the same visual role. Keep Vazirmatn
as the default. An enlarged initial can become the first connected Persian
word. Keep italics on the translated emphasis, including a word inside
dialogue. Do not italicize every thought just because it is colloquial.

Record the role map with the book. Inspect the complex-script fonts and
emphasis in the actual DOCX and exported PDF. Check for fallback, clipped
dots, line shifts and lost contrasts at normal reading size. If the standard
builder cannot reproduce a role, document the gap and validate the custom
layout separately. Do not claim a clean native sign-off for a custom file.

### Build an approved font profile

Save the approved map as `font-profile.json` in the work directory. Use the
schema `revayat-novel/font-profile@1`, the current published `revision`, and
`font_pack` set to `Vazirmatn-33.003-OFL-1.1`. Get the top-level `revision`
from `revayat-novel qa check work --json` and check the map against that
revision before updating it. An unfinished draft can report its revision
while still failing the sign-off check.

Provide `roles` entries for `title`, `chapter_opening`, `body`, `spoken`,
`thought`, `credits`, and `linked`. Each entry has a target `face` of
`light`, `regular`, `medium`, or `bold`, an integer `size_half_points`
between 14 and 144, an `italic` boolean, and an `alignment` of `start` or
`center`. Centered alignment is available on title, opening, and credits.
Include a `source` object with a brief `evidence` note and the source
`family`, `size_half_points`, `weight`, `italic`, and `alignment` where
observable.

The title, headings, body, and linked text have their roles by default.
Use `blocks` to assign other roles by Book IR block ID. Links keep the
`linked` face and surrounding paragraph alignment. Authored bold and
italic spans retain their emphasis. Keep within-paragraph role changes that
need more than linked text and emphasis for a separately checked layout.

```text
revayat-novel build work --out edition.docx --font-profile
revayat-novel qa docx edition.docx --work work --font-profile
revayat-novel render-qa edition.docx --work work --out render
```

The package check verifies the actual role formatting against the sidecar.
The QA flag requires the approved profile to be recorded in the DOCX.
Ordinary package QA selects the profile recorded in the DOCX, so an unused
work-directory profile can stay in place when you check a default build.
The render check reads the font programs used by visible PDF glyphs and
verifies each page raster. It returns a `font_review` object for the
independent editor. On the exact PDF and rasters, check each applied role for
joined glyphs, dots, clipping, posture, alignment, and unintended font
fallback. Save the object as `work/font-review.json`, fill in the reviewer,
and record the result in `glyphs_verified` and `fallback_observed`. Keep
the returned digests and role list intact. An incomplete review, fallback,
or changed profile, document, PDF, or raster prevents delivery.

## Illustrated pages

Keep the original assets intact in the book. For a requested lettering edit,
work on a separate copy at the original resolution. If text is a separate
layer, use the underlying artwork. If it is baked into an image, use the
[Revayat Comic](https://github.com/KiaroSama/Revayat-Comic-Skill) lettering
workflow and [Numera](https://github.com/KiaroSama/Numera-Comic-Colorizer-Skill)
protection masks when available. Review detected regions against the source.
Exclude faces, publisher marks, rules and any surviving artwork.

1. Mask the old glyphs and their antialiased edges. Reconstruct the missing
   detail from nearby texture. Keep the paper grain and the art visible
   through translucent bands. Reject opaque panels and rectangular patches.
2. Match the original angle, colors and hierarchy. Measure visible Persian ink
   against the intended axis, such as a publisher mark or the edges of a band.
   Use a transparent lettering layer and preserve the source drawing size.
3. Compare decoded pixels outside the repair mask and new lettering before
   export. Check the restored areas for ghost letters, seams and blur at 100%.
   Inspect the rendered Word and PDF pages for clipping, drift and halos.
4. For a flattened copy include accessible text descriptions, preserve links
   and disclose which text is part of the image. Keep its checks separate
   from the original-asset check. Never certify the edited copy using evidence
   from a different build.

For an opt-in edition, save the edited PNG and its eight-bit grayscale PNG
mask in `work/illustrations/`. Use white pixels for the approved lettering
area and black pixels for protected art. An all-white mask is refused because
it leaves no source pixels protected; keep the original until a localized
lettering mask is available. Keep the source at native resolution
with its existing Book IR drawing dimensions. The verifier accepts upright,
eight-bit PNG, JPEG and BMP originals. Keep the displayed color profile and
gamma, and use a single-frame edited PNG.

Record the approved placement in `work/illustration-profile.json`. Copy
`revision` from `revayat-novel qa check <work> --json`. Use the image block ID,
asset ID, original asset SHA-256, native pixel size and drawing size in EMUs
from `book.json`. Use SHA-256 of the exact bytes saved for the edited PNG and
mask. Set `translated_text` to the approved lettering, `accessible_description`
to its description for assistive technology, and `reviewer` to the person who
checked that edit. The profile has this shape.

```json
{
  "schema": "revayat-novel/illustration-profile@1",
  "book_revision": "<current revision>",
  "placements": [{
    "block_id": "<image block ID>", "asset_id": "<source asset ID>",
    "original_sha256": "<SHA-256>", "dimensions_px": [1200, 800],
    "display_emu": [5715000, 3810000],
    "edited_png": "lettering.png", "edited_sha256": "<SHA-256>",
    "mask_png": "lettering-mask.png", "mask_sha256": "<SHA-256>",
    "translated_text": "<approved lettering>",
    "accessible_description": "<description of the lettering and artwork>",
    "reviewer": "<reviewer name>"
  }]
}
```

Build with `revayat-novel build <work> --out <edition.docx> --illustration-profile`.
Check the package with `revayat-novel qa docx <edition.docx> --work <work>
--illustration-profile`. This flag requires the approved profile stamp in
the DOCX even if its stamp is missing.
Then run `revayat-novel render-qa <edition.docx> --work <work> --out <render>`.
Save the returned `illustration_review` object as
`work/illustration-render-review.json`. Fill in the reviewer and confirm each
check only after examining every listed placement on the exact rendered pages.
The stage review checks this receipt alongside the render evidence.

## Review the optional reading PDF

Complete Word delivery review first. If delivery includes a reading PDF, give
the reviewer the exact final PDF and the approved DOCX. Export bookmarks for
visible headings, keep internal and external links active, and leave both
files in place after review. Review intended chapter navigation directly when
the chapter title appears only in metadata. The automatic check uses visible
heading blocks to determine which outlines are required. For titles supplied
by the source navigation alone, the editable document creates a linked
contents entry without adding a visible heading. The reading PDF must keep
those links, and the reviewer checks that they reach each chapter opening.

```text
revayat-novel edition-pdf prepare work --docx edition.docx --pdf reading.pdf --out reading-review
revayat-novel edition-pdf record work --review reading-review/review.json
revayat-novel edition-pdf check work --docx edition.docx --pdf reading.pdf
```

The preparation command writes page PNGs and a render-evidence JSON in the
chosen directory below the reading PDF's directory. It prints a JSON object
with a `review` and any applicable `font_review` and `artwork_review`
templates. Use a separate raster directory for each changed export.

Save the `review` object as `reading-review/review.json`. Enter the reviewer's
name and confirm `checked_navigation`, `checked_pages` and `checked_lineage`
once the reviewer has opened the PDF, checked the map against every physical
page, followed the links and bookmarks to their intended targets, and traced
the export to the approved Word file. Check link destinations even when the
visible label stayed the same. Leave the recorded paths and digests intact.

If a profile template is present, check its pages and fill in its review claims
as for a Word render. Save each completed profile review in a separate JSON
file. Set `font_review` or `artwork_review` in `review.json` to an object with
an absolute `path` to the completed review file and its lowercase `sha256`.
The proof checks the exact PDF and ordered page raster digests in each review.
On PowerShell, `(Get-FileHash -Algorithm SHA256 <review-file>).Hash.ToLowerInvariant()`
computes the digest. Keep these files with the raster evidence.

The record command saves `work/edition-proof.json` after checking the PDF
evidence and existing Word approval. Run `edition-pdf check` on the exact pair
immediately before delivery. Repeat the independent review after changing the
PDF or rebuilding the DOCX. For Word-only delivery, use the existing Word
sign-off and package checks.

## A PDF of the finished book

Word or LibreOffice (`soffice`) lays out the editable document for rendering. The exported PDF can have different page locations from the source or another renderer. Verify its links separately if it is part of delivery; the editable DOCX remains the book deliverable.

## What stays exact

Keep the original encoded image bytes, pixel dimensions, aspect ratio, and authored drawing dimensions where present. The writer should also preserve emphasis, tables, true footnotes, and heading links. If the PDF source must keep its exact pagination, agree on a separate fixed-layout deliverable instead of claiming that a reflowable Word file has identical pages.
