# Web Novel Intake

Use this route for one web chapter or a set of saved HTML chapters. A prepared
EPUB uses the ordinary extraction route and follows its own spine order.

## Record the source and reading order

Manually record the requested chapter range, reading order and source URL or
saved filename for each chapter. Verify titles, chapter boundaries and original
illustrations. Keep the UTF-8 chapter bytes and assets in private storage. Ask
about uncertain scope or order before collecting the chapters. Record access
restrictions or unavailable chapters as gaps.

## Import and inspect

| Source | Command |
| --- | --- |
| One public HTTP(S) chapter | `revayat-novel web-import "https://example.org/novel/chapter-01" --out "translation work"` |
| Saved HTML chapters | `revayat-novel extract "saved chapters" --out "translation work"` |
| Prepared EPUB | `revayat-novel extract "novel.epub" --out "translation work"` |

Use the canonical chapter URL. Chapter redirects must stay on its host.
Illustrations can use the chapter host or additional exact hostnames you
approve with `--allow-image-host <HOST>`. Repeat the option for each additional
host. Image redirects follow the same allowed list. HTTPS intake refuses HTTP
destinations.

The URL command imports one chapter and retains its original response bytes as
`source.html` in the work directory. `source.html.json` records the digest and
received content type, including its declared encoding when supplied. Keep
both files with `book.json` and `assets/`. Use a new work directory for a changed
source. The saved chapter route reads `.html` and
`.htm` files in lexical path order. Use zero-padded filenames such as
`01.html` and `02.html`. Prepare a faithful HTML chapter set or EPUB when a
serialized source arrives as multiple text files. Keep your acquisition record
and preserve your own source copies for saved HTML and EPUB intake.

Inspect chapter order, prose, emphasis, illustrations, links and notes against
the retained sources before dispatch. Compare ruby annotations in parentheses
with the original. Keep a faithful supported edition for content the importer
cannot represent.

Continue at [Stage 1](multi-agent-workflow.md#stage-1-initial-translation) and use `revayat-novel chunk build`. Verify the title, character names and specialized terms online and record the sources in the locked glossary. Website
viewports do not establish physical book dimensions; record the chosen output trim
and check the final document. Write agent progress and corrections beside the
translated file as required by preservation-and-logging.md. Offer optional parallel
translation/editing through [parallel-work.md](parallel-work.md).

## Preserve source nodes, not just visible words

A source link or note reference remains one semantic node across its styled
text runs. Do not split a formatted note label into multiple notes, manufacture
duplicate IDs from one source element, or flatten nested list depth. Literal
`pre`/`code`/`kbd`/`samp`/`tt` text keeps its original whitespace and one literal
span; unsupported structured literal content is refused, not silently discarded.
Formatting can repeat across a paragraph/image boundary, but its source ID is
emitted once. Real duplicate IDs on different source nodes remain invalid.
Empty link destinations are attached to the next real Book IR block; a trailing
destination uses the final block because Book IR bookmarks are block-level.
Check retained chapter content and referenced destinations before dispatch.
Choose a visible chapter even if a hidden article is longer. Skip hidden table
captions, row groups, rows and cells. Content inside hidden, navigation, form or
template ancestors is excluded. A visible sibling remains usable. MathML, including namespace-prefixed elements,
is refused in native EPUB and web intake: the current IR cannot faithfully
represent its expression structure. Retain the source and prepare a verified
supported representation rather than concatenating mathematical leaves.
An explicit `br` stays a newline in its original block, including repeated and
edge breaks; `wbr` is an optional wrap point, not a hard break or a new paragraph.

Both `chunk build` and `pages build` accept `--neighbors` from 0 to 3.
The value sets how many adjacent units may appear on each side. Use
`--neighbors 0` for no adjacent excerpts. Set the independent `--max-chars`
budget for the complete worksheet and reserved reply space.
Page and chunk routes share the worksheet comment/escape grammar: generated
illustration descriptions are not prose, while author-written comment/header-like
lines remain payload. Rebuild old page worksheets after this transport fix; do
not relabel old answers as current or remove author text to satisfy a parser.

## Commands for the six stages

Use the chunk route for pageless input. Choose page scheduling for a PDF
whose pages need individual review.

| Stage | Example |
| --- | --- |
| Initial translation, chunk route | `revayat-novel chunk build <work> --neighbors 0 --max-chars 6000` |
| Initial translation, PDF page route | `revayat-novel pages build <work> --neighbors 0 --max-chars 6000` |
| Typesetting and layout | `revayat-novel build <work> --out <candidate.docx>` |
| Independent meaning review | `revayat-novel meaning record <work> --claims <claims.json> --findings <findings.json>` |
| Independent terminology review | `revayat-novel glossary check <work> --glossary <glossary.json> --json` |
| Apply edits | `revayat-novel fluency apply <work>` |
| Re-check typography | `revayat-novel falint lint <work> --json` |
| Re-check the DOCX package | `revayat-novel qa docx <candidate.docx> --work <work> --json` |
| Record visual evidence | `revayat-novel doc-qa review <candidate.docx> --work <work> --evidence <stage.json>` |
| Final book check | `revayat-novel qa check <work> --json` |
| Final document check | `revayat-novel doc-qa check <candidate.docx> --work <work> --json` |

## Resume without overwriting translation

Open the existing work directory. Check the current Book IR, worksheet
identities, editorial approvals and workflow log. Compare the local source with
the chapter order and bytes you retained at intake. That confirms the retained
edition's identity. Checking for remote changes requires a separate comparison.

For revised or additional chapters, import the supported source into a new work
directory. Compare source units, literal spans, note counts and destinations
before carrying forward verified matching translations. Rebuild worksheets and
renew the affected meaning, fluency, package and visual evidence.
