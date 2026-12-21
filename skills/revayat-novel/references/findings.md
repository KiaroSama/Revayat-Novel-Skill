# Findings from book, package and raster checks

Run the checks against one revision and keep the result with its command in the
workflow log. Use the location and detail of each reported finding to verify a
repair against the source. Resolve blocking findings before final delivery.

## Book content and sign-off

`revayat-novel qa check <work> --json` reports `revision`, `signoff` and a
`report` object containing `findings` and `counts`. The revision identifies
the book even when sign-off is incomplete. A finding carries severity, code,
unit and detail. An error finding makes the command exit with status 1.

| Code | What to check |
| --- | --- |
| `invalid-book`, `empty-book`, `invalid-units`, `missing-title` | Inspect the imported book, title and named units. Reimport the preserved source into a new work directory if the structure is incomplete. |
| `untranslated-book`, `untranslated-unit`, `copied-source` | Read the target beside the source and repair the named worksheet units. |
| `unknown-source-coverage`, `missing-unit`, `translation-structure` | Compare the retained source inventory and current worksheets with the book. Restore missing units or structure through a supported merge. |
| `worksheet-glossary` | Verify which glossary was bound to the worksheet. Check locked renderings and issue fresh requests when the approved glossary changes. |
| `asset-not-preserved`, `asset-byte-mismatch` | Restore or reimport the original asset and verify its identity. |
| `incomplete-signoff` | Find the pending or rejected stage in the detail. Restore the current review, rebuild and render if needed, and record evidence for the exact candidate. |

## Word package

`revayat-novel qa docx <candidate.docx> --work <work> --json` reports
`findings` and `counts` at the top level. The work path enables comparison
with Book IR. A malformed package or missing required part can exit before a
JSON report is available. Read the stderr diagnostic and rebuild the candidate.

| Code | What to check |
| --- | --- |
| `font-embedding`, `font-default`, `font-run` | Check the font table, embedded Vazirmatn bytes, default style and script-specific run font. Verify the installed payload and rebuild. |
| `publication-text`, `raw-run-control` | Compare published wording and ordered controls with the book. Rebuild native Word breaks and runs. |
| `table-structure`, `table-cell-terminal-paragraph` | Compare the grid, merged cells, nested blocks and final paragraph in the affected cell. |
| `page-geometry`, `rtl-alignment`, `no-rtl`, `no-rtl-run`, `no-section-rtl`, `no-table-rtl` | Inspect the relevant page dimensions, paragraph or run direction, section, table and logical alignment. |
| `nested-footnote`, `missing-footnote`, `duplicate-footnote-reference`, `invalid-footnote-id`, `orphan-footnote`, `footnote-count`, `wrong-footnote-anchor` | Compare the note marker, identity, anchor and body with the book. Restore the binding before rebuilding. |
| `missing-bookmark`, `invalid-hyperlink` | Compare the published anchor or link target and label with the source. |
| `image-integrity` | Check the original drawing bytes and placement against the current book. |

`revayat-novel doc-qa check <candidate.docx> --work <work> --json` first
requires current delivery sign-off for the exact candidate, then returns the
package report. A refusal at that first step appears on stderr.
[Review evidence and delivery](review-contracts.md) gives the required sequence.

## Raster comparison

`revayat-novel render-qa --source <source.png> --target <target.png> --json`
reports dimensions, blank and aspect checks, difference measurements, and
`findings` as a list of code strings.

| Code | What to check |
| --- | --- |
| `page-aspect-mismatch` | Verify that the two rasters represent the intended pages at the correct aspect ratios. |
| `unexpected-blank-page`, `unexpected-content-on-blank-page` | Inspect the source and rendered page for missing content or ink on a blank. |

Review each rendered page for text, layout and font selection. Keep the measured
raster difference with that review.

Older reports may contain retired names such as `semantic-unverified`,
`docx-invalid`, `font-fallback` or `text-unverified`. Use the original
diagnostic and a fresh run of the current command to assess the old finding.
