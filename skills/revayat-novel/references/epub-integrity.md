# EPUB source integrity before translation

The native reader validates the linear spine before translating: an unknown
item, missing chapter, missing image or unresolved explicit footnote refuses the
import instead of producing a shortened success. Restore the source package;
do not delete references or add empty substitutes to silence the refusal.

An EPUB fragment is identified by both its document and its local ID. The reader
resolves cross-document notes before removing their bodies from narrative flow.
Repeated references receive distinct native-note records with the same retained
body, consistent with the builder's one-anchor-per-note contract. For new EPUB,
saved HTML and web imports, explicit `endnote` and `rearnote` roles become Word
endnotes. Explicit footnotes and untyped note targets use Word footnotes. An
existing book retains the note placement already recorded in its IR. Ordinary links
with duplicate IDs in different files are given distinct book-wide anchors.
Images are emitted at their actual DOM position and stored by full content hash;
equal basenames do not imply equal pictures. For pageless EPUB and saved or
imported HTML, raster images without authored width or height attributes are
proportionally reduced, when needed, to fit the default page body without
changing original bytes. Explicit dimensions stay authored; this is not CSS
layout rendering or a guarantee for later custom page geometry. Bare text, nested lists and pre/code
content are retained; source normalization never rewrites a literal span.

`extract --source-lang` defaults to OPF language metadata for EPUB, and uses
`und` for an EPUB without language metadata. An explicit language wins.
Metadata is evidence, not proof that an intermediary edition is the original:
confirm the actual edition using source-languages.md and book-preflight.md.

Inspect source warnings before dispatch. Unsupported note structures or literal
backticks that cannot be represented losslessly are explicit refusals, not a
license to paraphrase source evidence. Non-linear documents remain outside the
linear reading order, but may supply referenced notes. A linked local notes
content document belongs in the EPUB spine, normally with `linear="no"`.
Pictures or other structured content inside a literal pre/code region refuse
rather than disappearing; provide a faithful supported source structure.
Explicit `br` retains line structure within paragraphs, headings, quotes, lists,
captions and notes, including blank lines and edge breaks. `wbr` adds no hard break.
Source-bound segment assembly restores only newline separators proven by a complete
live source partition; ordinary gaps keep the historical one-space join. Recut
an affected older workspace separately and regenerate replies, never relabel stale
responses or overwrite accepted translations. Unselected stale siblings do not
invalidate a current selected owner.
MathML (also namespace-prefixed) is refused before a replacement book is published;
supply a verified supported representation, not flattened expression text.
Note block boundaries retain word separation. Only explicitly identified
backlinks are removed; an arrow-shaped ordinary link is still source content. Ordinary links to entire files or
unavailable targets retain their words and report their unavailable destination.
This is structured book extraction, not a complete HTML/CSS browser: inspect
complex layout and embedded lettering as described in preservation-and-logging.md.

Regression coverage includes both chunk and page routes through the production
Word builder and package validator. Transport fixtures do not certify literary
quality. Keep the bilingual meaning review, independent Persian reading and
source confirmation after real edits; never ask a model to reconstruct omitted
source quantities, passages or captions from context.

Reference: [EPUB 3.3](https://www.w3.org/TR/epub-33/).
