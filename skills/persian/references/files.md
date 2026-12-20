# Persian book files

Keep the source order and edit the translation worksheet. Preserve note markers and markup.
Build the approved book with `revayat-novel build WORK --out TARGET.docx`.
Keep the bundled Vazirmatn font, paragraph direction and logical start alignment.
Do not reverse letters, pre-shape strings, or flatten tables into paragraphs.

Use `revayat-novel doc-qa check --help` for structural checks and
`revayat-novel wordrender TARGET.docx --out RENDER` to inspect the printed result.
Compare every page with the source. Check embedded fonts, clipped lines, mixed-direction
numbers, links, margins, figures and footnote placement. Retain each source original.
A missing renderer means visual coverage is unknown.
