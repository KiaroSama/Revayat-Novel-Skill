# Optional Persian font profiles

Accepted for opt-in implementation on 2026-12-21. Baseline revision `51fc1f8`.

## Evidence

The native writer already embeds four static Vazirmatn faces with the bundled SIL
Open Font License 1.1. Their PostScript names are `Vazirmatn-Regular`,
`Vazirmatn-Bold`, `Vazirmatn-Medium`, and `Vazirmatn-Light`. The default
writer uses Vazirmatn and logical start alignment. Word intake preserves supported
effective emphasis across mixed scripts, and package QA compares emphasized and
linked text with the Book IR. A verified package gives no evidence about the
font used by an external renderer.

## Alternatives

- **Keep the default.** This needs no profile, and remains appropriate when the
  source shows little useful typographic contrast.
- **Store a sidecar.** An approved role map can describe the source and the
  translated edition without changing the Book IR schema or old request
  identities. The builder and reviewers must have the same role map.
- **Version the IR.** Font and size fields on each run could retain more
  source detail, including several visual roles inside one paragraph. This
  would change the persisted request, worksheet, and merge contracts and
  require an explicit migration.

## Cases

The figures below are synthetic examples in points. For each role, sample the
source family, size, weight, posture, alignment, and purpose. Record which
attributes were legible in a raster source. Every target face in the table uses
the bundled OFL 1.1 pack. Verify joined Persian glyphs in the rendered passage
for each role. A substituted or unavailable face requires review and a fresh
render. The native validator has no approved fallback for a missing face.

| Role | Source evidence to record | Synthetic target | Expected result |
| --- | --- | --- | --- |
| Title | Title page family, size, alignment, and weight | Vazirmatn Bold, 28 pt, upright, center | The title separates clearly from body text and its glyphs remain joined. |
| Chapter opening | Heading or opening paragraph, including visible contrast in a scan | Vazirmatn Medium, 22 pt, upright, center | The heading stays distinct. An explicit block assignment can cover an opening paragraph. |
| Body | Representative page at reading size | Vazirmatn Regular, 12 pt, upright, logical start | Ordinary text keeps its reading alignment. Mixed Latin and Persian text keeps its logical order and paragraph direction. |
| Spoken text | Dialogue and where any emphasis starts and ends | Vazirmatn Regular, 12.5 pt, upright, logical start | An italic dialogue span stays italic. Adjacent unitalicized dialogue stays upright. |
| Internal thought | Whether the source marks thoughts with a different posture or weight | Vazirmatn Light, 11 pt, upright, logical start | The selected contrast survives. No italic posture is inferred from the fact that the text is a thought. |
| Credits | Credit line hierarchy and alignment | Vazirmatn Light, 9 pt, upright, center | Only the selected credit line receives the centered alignment. |
| Linked text | Link text and its destination | Vazirmatn Medium, 13 pt, upright, surrounding paragraph alignment | The link receives its own face and keeps the original destination and emphasis. |
| Absent embedding rights | A role requesting an unknown face or omitting the pack declaration | No licensed mapping | The builder refuses before publishing. |
| Renderer substitutes a face | Word XML asks for Medium, but the drawn PDF glyphs use another face | The actual PDF lacks the required Medium font program or shows fallback in that role | Refuse delivery. An approved profile stamp does not substitute for a verified render. |
| Default build | A work directory without an approved profile | Existing native Vazirmatn and logical start | Building and checking the ordinary edition still works. |

## Decision

Store `font-profile.json` in the work directory. Its published Book IR
revision, typed role map, and source evidence define a profile digest. The
DOCX carries that digest. QA takes its expectations from the independent
sidecar and compares the actual face, size, alignment, and emphasis. Use the
bundled licensed faces only. The implementation offers a requested italic
posture using Word run formatting. A true italic face is not included in the
licensed pack, so inspect the actual rendering.

The approval route checks the font programs used by visible PDF glyphs, rejects
unknown or unexpected face names and absent required faces, and verifies the
ordered page rasters against the PDF. Face presence across the PDF cannot
attribute each glyph to its editorial role. An editor must check each applied
role in the rendered pages for fallback, joined letters, dots, clipping,
posture, and reading order. Record that review against the exact profile,
DOCX, PDF, and page digests in `font-review.json`. A new build, altered role
map, changed render or fallback finding invalidates the corresponding review.

## Revisit

Move roles into a versioned IR only when source typography must follow
individual runs through editing or a reproducible study shows that block
roles and the linked-text override omit necessary contrast. Add a new
licensed face only after verifying its provenance, embedding terms, and
Persian shaping. Reopen the decision if ordinary Word and LibreOffice exports
cannot consistently expose the required font programs. Synthetic tests verify
the checks and their refusal paths. They do not supply a human glyph review
for a real edition.
