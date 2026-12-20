# Troubleshooting

## Merge says `ok: false`

The worksheet protocol was broken. The report tells you which way:

- **`missing_units`** - ids the worksheet asked for that never came back. The
  sub-agent dropped, merged or renamed a header. Re-run that chunk with the
  output-format rule restated.
- **`unknown_units`** - ids in the output that were not in the worksheet. The
  sub-agent invented one, or continued numbering past the end. Re-run.
- **`missing_outputs`** - no `out_chunkNNNN.md` at all. The sub-agent failed or
  was never launched. `chunk status` lists what is still pending.
- **`malformed`** - the reply broke the protocol: an id answered twice, answered
  under the wrong kind, the headers reordered, a footnote graph that does not
  resolve - or the **transport itself** is wrong. A reply that opens a code fence
  and never closes it is the shape of a truncated answer, and merge now refuses
  it instead of merging whatever arrived before the cut. Ask for the reply again
  rather than repairing the file: the missing part is missing.

Never patch `book.json` by hand to work around this. Merge is idempotent, so
fixing the worksheet and re-running is always safe and keeps the run
reproducible.

## Persian text looks corrupted in the terminal

Use a UTF-8 terminal and confirm the text from the UTF-8 output or log. A display problem does not justify reversing characters or recoding the manuscript. See [Persian typography](persian-typography.md).

## Literal line controls or name introductions keep failing QA

A `footnote-control-text` / `link-control-text` finding means a raw layout character
was written inside `w:t`; rebuild with the current writer. Text-mismatch findings
also compare authored break/tab order, including note edges. Preserve the original
source and old outputs; never replace breaks with spaces or clear reviews to pass.

Naming enforcement and QA share eligible complete prose introductions. URLs,
code, notes and attached word fragments are not introduction sites. Keep an already
correct styled introduction; fix redundant complete forms only. Regenerate affected
worksheets after glossary/source changes and reread current review sheets rather
than renaming archived replies. After fluency edits, fresh meaning review is required.

## The Word file opens, but the table of contents is empty

Word only fills a TOC field when fields update. The builder sets
`w:updateFields`, so Word offers on open - say yes, or press `Ctrl+A` then `F9`.

If a viewer never updates fields, the cached hyperlink list is still there and
still clickable; only the page numbers are missing.

## Persian letters are disconnected, or words run backwards

The renderer lacks bidi and Arabic shaping. This is a property of whatever is
displaying the file, not of the file. Open it in Word or LibreOffice.

If it happens there too, check the document really has `w:bidi` -
`revayat-novel qa docx` reports `no-rtl` when it does not.

**Do not "fix" it by reversing text.** See `persian-typography.md`.

## Persian shows as boxes or the wrong font

Run `revayat-novel doctor` and confirm that the bundled static faces are available under `skills/revayat-novel/assets/fonts/vazirmatn/`. Rebuild with `revayat-novel build <work> --out <file.docx>` and inspect `word/fontTable.xml`, its font relationships, and the embedded font parts. Check `w:cs="Vazirmatn"` on Persian runs and confirm what the renderer actually used. Investigate `font-fallback` or box glyphs even if the package opens. Missing glyphs and missing bidi shaping are different problems.

## The book came out much shorter than expected

Almost always one of:

1. **OCR coverage is missing.** Check the extraction and sidecar reports against the actual scan pages.
2. **Chunks were never translated.** `chunk status` shows `pending`.
3. **Omissions inside chunks.** `qa check` reports `possible-omission` where a
   target is far shorter than its source.

## `asset-modified` from `qa check`

An image on disk no longer matches the SHA-256 recorded at extraction. Something
edited or re-encoded it. Re-extract, or restore the file - do not clear the
hash, which is the only thing proving the picture is the book's own.

## OCR is slow or headings are wrong

Run `revayat-novel doctor` to check Tesseract. Identify the affected source pages before repeating OCR, and retain native text that already reads correctly. Keep the sidecar and source identity together. Check chapter headings and reading order against the original; a title set like body text can need a verified correction. Do not proceed from a partial or timed-out result.

## A name drifted anyway

`revayat-novel glossary check` reports drift only for entries with
`locked: true`. Unlocked entries are advisory. Lock the ones that matter, and
re-run the chunks the report names.

If a sub-agent's rendering is genuinely better than the glossary's, update the
glossary and re-run the *earlier* chunks instead - consistency matters more than
which of two good renderings won.

## Emphasis parity warnings everywhere

The source's emphasis marks were not carried into Persian. Usually the
sub-agent's prompt was truncated or the model summarised. Spot-check one chunk:
if the Persian is otherwise good and only the markers are gone, re-running that
chunk with the format rule restated is enough.

Occasional single warnings are normal - Persian sometimes needs the emphasis on
a different number of words. Systematic warnings are a prompt problem.

## A scan has missing illustrations or incomplete OCR

A picture drawn into a scan has no separate image object. Keep the original page. If a verified crop is needed, log it as a derivative. Never report its hash or dimensions as those of the original image.

Use `revayat-novel ocr-sidecar <pdf> --out <work>` after checking Tesseract and source-language data. Verify page count, geometry, and each affected page; a textless raster can be a plate or a missed page of prose. If OCR produces almost no text, try a reviewed `revayat-novel clean-scan` derivative or obtain a better source. `ocr-coverage-unverified` means coverage remains unresolved.

## A watermark remains on a page

Use `revayat-novel clean-scan preview` to compare the original and the candidate at reading size. A faint remnant may be safer to retain than a partly erased letter. Keep artwork untouched and never substitute a cleaned scan for the original assets. See [watermarks.md](watermarks.md).

## `pages build` refuses with `source-pdf-unavailable`

The book was read from a PDF and that PDF is no longer where `book.json` says
it is. The page route cuts one real PDF per source page so a reviewer can set
the translation beside the page it came from; without the file it cannot cut
any of them.

It refuses rather than carrying on, because carrying on used to produce a page
run with an empty `reference_pdf` and an empty `source_pdf` on every page -
which every later gate read as *a format that has no source pages*, exactly
what a DOCX or an EPUB looks like. The book then reached `accepted` with
nothing ever compared against it. **Losing the source file is not a new source
format.**

Put the PDF back where the book names it, or beside `book.json`, and run
`pages build` again. If the file is genuinely gone, re-run `extract` against
the copy you do have.

## `pages status` calls a page I already accepted `stale`

Run `revayat-novel pages status` against the current book and page manifest. A content change or an unverifiable digest invalidates earlier visual evidence without deleting the translation. Recreate the affected preview using `revayat-novel pages preview`, inspect it beside the source, and repeat `revayat-novel pages review` and `revayat-novel pages accept`. Do not promote a stored label without current evidence.

## `render-qa` says `source-missing` or `source-hash-mismatch`

Two different diagnoses about the same artefact, `pages/source/page-NNNN.pdf`:

- **`source-missing`** - the one-page PDF `pages build` cut is not there. Run
  `pages build` again; it is safe on an existing run and re-cuts the sources.
- **`source-hash-mismatch`** - a file *is* there and it is not the one the
  manifest committed to. Something replaced it, and rendering it would compare
  the translation against the wrong page. `pages build` again restores it.

Either way the page comes back `unverified`, and `pages review` and `pages
accept` both refuse until it is resolved. That is the gate working: the page
route accepts a page by *comparison*, and every deterministic check reads only
the translated side, so all of them would pass on a page nobody set beside its
source.

For page runs, use the manifest’s verified source identity. An unrelated PDF cannot establish page acceptance.

## Render or delivery checks refused

For one PDF source page, use `revayat-novel pages render <work> <page>` after creating its DOCX preview. A mismatched aspect ratio or unexpected blank page needs a new preview or source check. Inspect both rendered sides for text clipping, unreadable lettering, bad joins, and placement errors.

For the assembled book, compare the actual Word or LibreOffice render with the expected layout, then record the visual stages as described in [review evidence and delivery](review-contracts.md). `doc-qa check --work` refuses when the current DOCX or any reviewed page differs from its recorded digest.

## Optional tools are installed but not detected

Run `revayat-novel doctor --json` from the same environment as the book command. Check that `tesseract` and required language data are available for OCR, and that LibreOffice (`soffice`) or Word is available for layout checks. On Windows, check the installed application's path and the account running the binary. If startup still fails, keep the diagnostic and report the missing coverage. A native PDF rasterizer does not replace a Word-layout renderer.

## Extraction or rendering refused the size

Treat archive, image, page, and render limits as containment checks. Check source identity, dimensions and counts, and whether the archive is malformed. Obtain a valid source or agree on preserving the book as smaller source volumes. Never overwrite the original, shrink images silently, or accept a partial book as complete.

## A book write or approval was refused

Wait for any live lock owner to finish. The OS releases the lock if its owner exits. Leave the diagnostic lock file in place. If the book changed after the command read it, review the newer version before retrying.

A refused validation leaves the book unchanged. An interrupted I/O operation can leave recovery evidence alongside a committed book. Preserve `chunks/merge-revisions.json` or `fluency/apply-pending.json` where present and rerun the same merge or fluency application. A conflict means the live book or proposal differs from the recorded states. Keep the competing edits and resolve the conflict before applying later changes.

`qa check` reports `incomplete-signoff` while a required stage is pending or rejected. Use [review evidence and delivery](review-contracts.md) to identify and record the missing stage. Run final typography before approvals and renew affected evidence after an edit.

## CLI execution logs

CLI calls write a unique UTF-8 `revayat-novel_YYYY-MM-DD_HH-mm-ss_UTC.log`, with
a collision suffix when necessary. Logs contain UTC levels, startup/runtime,
exit status and sanitized exception locations; manuscript text, arguments and
exception payloads are not recorded. Handles close on success and failure.

Set `REVAYAT_NOVEL_LOG_DIR` to the translated file's parent directory. Without
it, the CLI does not select a global log location. Every using agent must also
write the workflow log required by [preservation-and-logging.md](preservation-and-logging.md)
in that same output directory. If CLI logging cannot start, the console reports
that limitation and retains the command's real result; the agent must resolve
the logging failure before continuing translation.
Logs are local diagnostic evidence; review them before sharing and remove old
runs when no longer needed.
