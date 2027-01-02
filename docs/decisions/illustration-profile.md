# Localized illustrations in Word editions

Baseline revision `51fc1f8`, 2026-12-20. This proposal was approved for the
3.6.0 implementation. Acceptance applies to an individual edited placement
and its rendered edition.

## Evidence

The base writer packages the retained artwork and uses the Book IR dimensions
for each placement. The PDF ingestion checks distinguish decoded and cropped
display assets from original encoded assets. Those checks establish which
image and geometry the edition inherited. They leave lettering quality to
the editor reviewing the actual page.

The illustration profile binds one placement to its source bytes, native
pixels, drawing geometry, separate edited PNG, mask, localized text,
accessible description and approval reviewer. Pixel comparison uses decoded
RGBA samples at the source resolution, including the alpha channel. The
eight-bit grayscale mask uses white for every permitted pixel and black for
every protected pixel. An all-white mask offers no preservation evidence and
is refused. Keep the original if a localized lettering mask cannot protect
any source pixels. Amend the approved mask when antialiasing extends the
lettering area.

## Alternatives

| Option | Reason to choose it |
| --- | --- |
| Keep the source artwork | Use the default edition when lettering is unrequested, the protection mask is uncertain, or review is unavailable. |
| Display a reviewed flattened PNG | Compare against the retained artwork at native resolution. Bind the accessible description and unchanged placement in Word. Keep editable art files privately where they are useful. |
| Layer editable lettering in Word | An editor could change the lettering in the document. Supporting this would require evidence for each layer, font, alpha, transform, glyph and renderer. |

## Cases

| Synthetic fixture | Expected outcome | Evidence and limit |
| --- | --- | --- |
| Angled translucent lettering | Accept only when the texture, alpha, band border and angle survive and the localized baseline follows the band. | The diagonal pixel test checks the approved area and alpha values. A human checks lettering on the exact render. |
| Printed title on textured paper | Accept when the title follows the intended axis and the paper has no halo or rectangular seam. | Unmasked paper samples must match. A human checks the reconstructed grain, axis and seam. |
| Unmodified logo beside edited credits | Keep the protected logo and unchanged placements byte-identical. | A fixture packages the same source twice and applies its approved derivative to one placement. |
| One foreign pixel or displaced letter | Refuse any changed pixel outside the mask and report its coordinates. | The byte-different synthetic PNG changes just one protected sample. A reviewer localizes an edit that stays within the mask but changes the wrong glyph. |
| Entirely white mask | Refuse even with matching approval hashes; no source pixels are protected. | A CLI fixture tries to authorize a changed lettering pixel and a damaged protected mark by making both mask pixels white. A mixed mask remains valid. |
| Clipped glyph | Refuse visual approval even if the image passed the pixel check. | Inspect the stroke edges and dots on the exact generated pages and confirm they remain visible. |
| Visible seam or halo | Refuse visual approval until the repair blends with the adjacent art. | The pixel comparison checks protected samples. Human review covers the transition inside the approved mask. |
| Missing accessible description | Refuse the profile. | The package check also compares the actual Word drawing description with the approved value. |
| Changed book, derivative, Word file, PDF or raster | Require current approval bound to the changed artifact. | Source approval and render review carry distinct digests. A rebuild that changes the Word bytes or rendered evidence invalidates the old receipt. |

## Decision

Use a reviewed flattened PNG in an opt-in Word edition. Keep the original
asset in the work directory and in the Word package. The profile selects the
edited image by block ID, so repeated uses of the same source can retain their
own identities. Existing editions continue to use the source artwork. The
package records the exact profile digest and checks it against the independent
approval file supplied by the work directory.

The package check also requires approved illustrations to use the full
rectangular picture fill. A changed shape, tiled fill or nonzero fill-rectangle
offset is refused even when the image bytes and outer drawing dimensions still
match. These checks supplement rather than replace visual render review.

The human render review covers every selected placement and the exact Word,
PDF and page rasters. Its lettering, surrounding art, geometry, description
and clipping checks are separate from the pixel and package tests. A named
reviewer confirms the intended localized text and visual details before
delivery. Optional comic tooling can prepare the localized art and mask in
private local storage.

## Revisit

Reconsider editable lettering when Word and LibreOffice can preserve the
agreed layers, glyphs, transforms and accessibility, with reproducible
evidence for the rendered pages. If a source format or color treatment cannot
be compared losslessly, keep the original display or obtain a verified
native-resolution source before proposing an edit. The synthetic tests cover
the stated contracts. Real artwork and aesthetic review belong to the edition
reviewer.
