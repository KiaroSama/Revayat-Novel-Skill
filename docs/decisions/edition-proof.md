# Independent reading PDF review

## Evidence

The Word delivery flow at `51fc1f8` bound the final review to the DOCX digest
and its reviewed PNG files. The raster check now reproduces every physical PDF
page from the evidence PDF. Optional font and illustration profiles add their
own render review for the applied roles and placements. The reading PDF may
have different navigation or a different page layout from that render.

The optional reading PDF check reopens the exact DOCX and final PDF, the
published revision and source digest, the ordered physical raster map, and the
resolved PDF navigation. Internal destinations include the physical page and
the view coordinates. Named destinations, bookmark nesting, external URI
targets and link annotation rectangles are recorded. An independent reviewer
checks that these destinations lead to the intended content and that the final
PDF was produced from the reviewed Word edition.
The destination model follows the PDF 1.7 definitions for explicit and named
destinations, document outlines, and link annotations.
[ISO 32000-1 sections 12.3 and 12.5.6.5](https://opensource.adobe.com/dc-acrobat-sdk-docs/standards/pdfstandards/pdf/PDF32000_2008.pdf#page=373)

## Alternatives

| Option | Effect |
| --- | --- |
| Keep the current Word workflow alone | Deliver the approved DOCX. Any additional PDF has no approval recorded by the workflow. |
| Require a paired receipt | One final review would couple Word delivery to a PDF export, even when a user has requested only an editable edition. |
| Offer a separate PDF receipt | A reader can verify both artifacts when requested, and an editor can complete Word-only delivery on its own. |

## Cases

| Input | PDF verdict | Reason |
| --- | --- | --- |
| Approved Word-only delivery | Unreviewed | The PDF receipt is absent and the checked DOCX can be delivered. |
| Matching DOCX and PDF with a complete review | Approved | Source revision, reviewed files, navigation, physical page map and any applied profile reviews agree. |
| Internal link label stays the same and its destination moves on the same page | Refused | The resolved coordinate changes even when the source annotation and its label appear identical. |
| Physical pages or their submitted raster evidence are reordered | Refused | The recorded PDF page order and re-rendered pixels must agree with the reviewed map. |
| A visible heading bookmark is missing | Refused | The visible heading sequence must appear in the PDF's outlines. |
| A generated chapter label has no outline, or its equivalent visible heading has one outline | Eligible for review | The automatic requirement follows visible headings. A chapter title label alone adds no extra expected outline. |
| The final PDF changes after approval | Refused | File identity or digest differs from the independent review. |
| A DOCX rebuild produces the same visible pages | Refused | The Word lineage is checked again, including the recorded file modification time. |
| A profiled edition has only its Word render review | Refused unless the same exact PDF and physical rasters are covered | The applied font and artwork reviews must name the final PDF and every ordered raster. |

## Decision

Keep Word-only delivery and provide `edition-pdf prepare`, `edition-pdf record`
and `edition-pdf check` for the optional reading PDF. Use the same `book.json`
revision and final Word sign-off. Store approval in `work/edition-proof.json`
and retain the final PDF, generated raster evidence, and cited profile reviews
for subsequent checks. Replace either edition file and repeat the PDF review.
The recorded modification time is an additional stale-state check for a
byte-identical rebuild or replacement.

The tool can compare named destinations, outlines, PDF links, image pixels
and digests. The reviewer's claims cover the semantic destination of each
link, the PDF's derivation from the DOCX, and the visual quality of the pages.
When the source proves an authored navigation-only title and the DOCX includes
it in its contents list, the PDF must retain the local link annotations. The
automatic check counts reachable local link annotations for the static
contents and the authored internal links. The reviewer follows each title
link to its chapter opening and confirms the intended destination. The receipt records
the actual outline and link destinations. Generated and legacy chapter title
metadata alone adds no required bookmark.
The automated verdict depends on those claims and the checked file identities.
Unsupported navigation, unavailable rasters, and missing required profile
reviews prevent approval. Synthetic tests exercise receipt transitions and
navigation changes. They cover synthetic pages. Actual rendering coverage
depends on the renderer, installed faces, and the individual edition.

## Revisit

Revisit if a supported renderer cannot export a usable authored bookmark
sequence, if a requested PDF needs a different navigation action, or if two
independent tools can verify lineage for an export without relying on a human
claim. A change to normalization or the evidence fields needs a versioned
receipt and explicit tests for existing approvals.
