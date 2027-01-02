
## 6. python-docx equivalents

python-docx has no first-class RTL API; set the OOXML elements directly.

```python
from docx import Document
from docx.enum.table import WD_TABLE_DIRECTION
from docx.oxml import OxmlElement
from docx.oxml.ns import qn
from docx.shared import Pt

_PPR_AFTER_BIDI = (
    'w:adjustRightInd', 'w:snapToGrid', 'w:spacing', 'w:ind',
    'w:contextualSpacing', 'w:mirrorIndents', 'w:suppressOverlap', 'w:jc',
    'w:textDirection', 'w:textAlignment', 'w:textboxTightWrap', 'w:outlineLvl',
    'w:divId', 'w:cnfStyle', 'w:rPr', 'w:sectPr', 'w:pPrChange',
)
_RPR_AFTER_SZCS = (
    'w:highlight', 'w:u', 'w:effect', 'w:bdr', 'w:shd', 'w:fitText',
    'w:vertAlign', 'w:rtl', 'w:cs', 'w:em', 'w:lang', 'w:eastAsianLayout',
    'w:specVanish', 'w:oMath',
)
_TRPR_AFTER_CANT_SPLIT = (
    'w:trHeight', 'w:tblHeader', 'w:tblCellSpacing', 'w:jc',
    'w:hidden', 'w:ins', 'w:del', 'w:trPrChange',
)
_TRPR_AFTER_TBL_HEADER = _TRPR_AFTER_CANT_SPLIT[2:]

def _ensure(parent, tag, after):
    """Return existing child <tag> or insert it before the first tag in after."""
    el = parent.find(qn(tag))
    if el is None:
        el = OxmlElement(tag)
        parent.insert_element_before(el, *after)
    return el

def rtl_paragraph(p):
    """bidi paragraph; leave w:jc unset (bidi default start = visual right),
    or set start explicitly. NEVER set alignment RIGHT on a bidi paragraph."""
    pPr = p._p.get_or_add_pPr()
    _ensure(pPr, 'w:bidi', _PPR_AFTER_BIDI).set(qn('w:val'), '1')
    pPr.get_or_add_jc().set(qn('w:val'), 'start')
    return p

def fa_run(p, text, font='Vazirmatn', size=11, bold=False):
    run = p.add_run(text)
    run.bold = bold
    if bold:
        run.font.cs_bold = True                            # CS bold (after w:b)
    run.font.size = Pt(size)
    run.font.rtl = True                                    # complex-script run
    rPr = run._r.get_or_add_rPr()
    rFonts = rPr.get_or_add_rFonts()
    for attr in ('w:ascii', 'w:hAnsi', 'w:cs'):
        rFonts.set(qn(attr), font)
    _ensure(rPr, 'w:szCs', _RPR_AFTER_SZCS).set(qn('w:val'), str(int(size * 2)))
    return run

def rtl_table(table):
    table.table_direction = WD_TABLE_DIRECTION.RTL         # first col = visual right

def rtl_section(section):
    sectPr = section._sectPr
    for existing in sectPr.findall(qn('w:bidi')):
        sectPr.remove(existing)
    # ECMA-376 CT_SectPr order; python-docx omits w15 from nsmap, so
    # verify_docx.py --fix handles w15:footnoteColumns when present.
    sectPr.insert_element_before(
        OxmlElement('w:bidi'),
        'w:rtlGutter', 'w:docGrid', 'w:printerSettings', 'w:sectPrChange',
    )

def keep_with_next(p):
    p.paragraph_format.keep_with_next = True
    p.paragraph_format.keep_together = True

def cant_split(row):
    trPr = row._tr.get_or_add_trPr()
    _ensure(trPr, 'w:cantSplit', _TRPR_AFTER_CANT_SPLIT)

def repeat_header(row):
    trPr = row._tr.get_or_add_trPr()
    _ensure(trPr, 'w:tblHeader', _TRPR_AFTER_TBL_HEADER)   # CT_OnOffOnly: omitted = enabled
```

Notes that bite in python-docx specifically:
- `w:szCs` matters: without it, complex-script text ignores your size.
- `w:bCs` matters: bold Persian needs it, or only Latin runs embolden.
- The unsplittable-card trick is identical: 1×1 table + `cant_split(row)`.
- Same digits/symbols/verification rules as above — they're format rules,
  not library rules.

### 6.1 Three failures the per-paragraph helpers do NOT fix

Setting bidi on every paragraph you create still leaves three holes, because
Word/LibreOffice pull from `styles.xml` and `numbering.xml`, which python-docx
generates from a Latin default template. All three are verified failures, not
theory: without the fix below, a test document rendered `.1` (Latin digit,
wrong side) for list items, a blue Heading nobody asked for, and pulled DejaVu +
OpenSymbol into the PDF. With it: Persian «۱.», black heading, Vazirmatn only.

**Run this once, right after `Document()`, before adding content:**

```python
from docx.shared import Pt, RGBColor

def persianize_styles(doc, font='Vazirmatn', size=11):
    """Fix the document-wide defaults python-docx inherits from its Latin template.
    Without this: Latin list numbers, Word's blue headings, DejaVu fallback."""
    st = doc.styles['Normal']
    st.font.name = font
    st.font.size = Pt(size)
    st.font.rtl = True
    rPr = st.element.get_or_add_rPr()
    rF = rPr.get_or_add_rFonts()
    for a in ('w:ascii', 'w:hAnsi', 'w:cs'):
        rF.set(qn(a), font)                       # cs = the Persian-shaping slot
    _ensure(rPr, 'w:szCs', _RPR_AFTER_SZCS).set(qn('w:val'), str(int(size * 2)))
    # python-docx's template tags complex-script text ar-SA: Persian spell-check
    # and digit shaping need fa-IR.
    _ensure(rPr, 'w:lang', ('w:eastAsianLayout', 'w:specVanish', 'w:oMath')
            ).set(qn('w:bidi'), 'fa-IR')
    _ensure(st.element.get_or_add_pPr(), 'w:bidi', _PPR_AFTER_BIDI)

    # Built-in Heading styles: Persian font, bidi, and NO inherited color.
    # Word's Heading 1-4 default to blue — an accent the user never asked for.
    for i in range(1, 5):
        try:
            h = doc.styles[f'Heading {i}']
        except KeyError:
            continue
        h.font.name = font
        h.font.color.rgb = RGBColor(0, 0, 0)      # neutral; see SKILL.md visual neutrality
        h.font.rtl = True
        hr = h.element.get_or_add_rPr()
        hf = hr.get_or_add_rFonts()
        for a in ('w:ascii', 'w:hAnsi', 'w:cs'):
            hf.set(qn(a), font)
        _ensure(h.element.get_or_add_pPr(), 'w:bidi', _PPR_AFTER_BIDI)
```

**Ready-made alternative:** `scripts/docx_rtl.py` packages the same
rules as importable helpers — `persianize_document(doc)` (styles, `fa-IR`, `szCs`/`bCs` twins,
heading colours removed, section `bidi` in schema order), `add_paragraph(doc, text)` (one run
per script, so a Latin word inside Persian keeps its own direction) and `add_table(doc, rows)`
(with `bidiVisual`). Use it when you don't need the fine control of the snippets above:

```python
import sys; sys.path.insert(0, "scripts")
from docx import Document
from docx_rtl import persianize_document, add_paragraph, add_table
doc = persianize_document(Document())
add_paragraph(doc, "عنوان گزارش", style="Heading 1")
add_paragraph(doc, "متن فارسی با واژهٔ React و Python 3.12.")
add_table(doc, [["نام", "سن"], ["علی", "۳۰"]])
doc.save("out.docx")   # then: python3 scripts/verify_docx.py out.docx
```

`verify_docx.py` validates `w:rtl`, `w:cs`, and `w:szCs` at both run level and style level (`styles.xml`), so documents initialized with `persianize_styles()` pass cleanly without requiring redundant inline properties on every single run.

**Numbered and bulleted lists: do NOT use the built-in list styles.**
`doc.add_paragraph(style='List Number')` writes numbering into `numbering.xml`,
which carries no bidi and renders Latin `1.` on the wrong side; the `List
Bullet` glyph comes from OpenSymbol and drags a fallback font into the PDF.
Number manually instead — the marker becomes a normal Persian run you control:

```python
FA_DIGITS = "۰۱۲۳۴۵۶۷۸۹"
to_fa = lambda n: str(n).translate(str.maketrans("0123456789", FA_DIGITS))

for i, item in enumerate(items, 1):
    p = rtl_paragraph(doc.add_paragraph())
    fa_run(p, f"{to_fa(i)}.  ")     # ۱.  ۲.  ۳. — stays RTL, right side
    fa_run(p, item)

for item in bullets:
    p = rtl_paragraph(doc.add_paragraph())
    fa_run(p, "•  ")                # • verified in Vazirmatn; ▪ is NOT
    fa_run(p, item)
```
Indent with `p.paragraph_format.right_indent` (RTL side), not `left_indent`.

**Headers and footers are separate XML parts** (`header1.xml`, `footer1.xml`)
and inherit nothing from the body — apply `rtl_paragraph` + `fa_run` to each:

```python
for section in doc.sections:
    for part in (section.header, section.footer):
        for p in part.paragraphs:
            rtl_paragraph(p)
            # rebuild text through fa_run so the cs font/rtl flags exist
```
Page numbers in footers: LibreOffice prints a `PAGE` field in Latin digits
whatever its format switch (`hindiNumbers` included). Set every run of the field
to `Vazirmatn FD` (bundled: Vazirmatn with ASCII digits drawn as Persian) and use
a complex field (`fldChar` begin / `instrText` / separate / result / end),
because LibreOffice drops run formatting inside `w:fldSimple`.
`scripts/docx_rtl.py` does this: `add_page_number(doc.sections[0])`. A reader
without Vazirmatn FD installed sees Latin page numbers and nothing else changes,
so send the PDF when the page numbers matter.

Theme fonts: Word templates and pandoc put `w:asciiTheme`, `w:hAnsiTheme`,
`w:cstheme` and similar attributes on `w:rFonts`. A theme attribute wins over the
named font, so Persian text falls back to the theme's font. Delete every
attribute ending in `theme` (any case) when you set fonts (`docx_rtl.py` does);
`verify_docx.py` reports `w:cs` fonts that cannot draw Persian.

**Confirm the fix in the output, not the code:** `pdffonts out.pdf` must list
your Persian font and nothing else (plus `CambriaMath` when the document has
equations). A `DejaVu` or `OpenSymbol` row on prose means a glyph fell back —
usually a list bullet or a symbol from §1.4. `scripts/verify_pdf.py` flags this
automatically.

---

### 6.2 Reports: contents list, English footnotes, dates, text check

All in `scripts/docx_rtl.py`, tested through LibreOffice:

```python
from docx import Document
from docx_rtl import (persianize_document, add_toc, add_paragraph, fill_paragraph,
                      add_english_footnote, add_page_number, keep_order)
doc = persianize_document(Document())
add_toc(doc)                                          # «فهرست مطالب», Heading 1–3
h = add_paragraph(doc, "یافته‌ها", style="Heading 1")
h.paragraph_format.page_break_before = True           # start the body on a new page
p = add_paragraph(doc, "تحلیل حساسیت")
add_english_footnote(p, "Sensitivity Analysis")       # note at the foot of the page
fill_paragraph(p, " نشان داد که قیمت مهم‌ترین فرض است.")
add_paragraph(doc, "تلفن " + keep_order("۰۲۱-۱۲۳۴۵۶۷۸") + " است.")
add_page_number(doc.sections[0])
doc.save("report.docx")
```

- **Contents list.** Word builds it when the file opens and asks once whether to update the
  fields: tell the user to answer yes. LibreOffice's `--convert-to pdf` does **not** build it, so
  the PDF would show only the placeholder. Make the PDF with
  `python3 scripts/update_toc.py report.docx report.pdf`. Use it for documents with about four
  headings or more; a two-page report doesn't need one.
- **New page after the list:** `page_break_before` on the first body paragraph. A separate paragraph
  that holds a page break leaves a blank page when the contents exactly fill theirs.
- **English footnotes:** at the first use of a term the reader may not know; the numbering restarts
  on each page (`restart_each_page=False` for a template that numbers through).
- **Dates and grouped numbers:** `add_paragraph` keeps «۱۴۰۵/۰۹/۲۹» and «۱۴۰۵-۰۹-۲۹» in order by
  itself. Wrap phone numbers and postal codes with `keep_order()`. Never wrap a range.
- **Did layout change the text?** After moving an approved text into a template:
  `python3 scripts/compare_docx.py approved.docx final.docx` (or `approved.txt`, one paragraph per
  line). It compares paragraphs, table cells and footnotes and ignores styling.

## 7. Equations: LaTeX → native Word OMML (`<m:oMath>`)

Writing raw `$x^2 + y^2 = z^2$` into a Word run leaves literal dollar signs in
the document — Word never auto-compiles `$...$` strings stored in XML. Writing
Unicode math (`x² + y² = z²`) inside an RTL Persian paragraph fails differently:
the bidi algorithm reverses operators and parentheses across the Persian line.

Word's native editable equation format is **OMML** (`<m:oMath>` inline,
`<m:oMathPara>` for display blocks). Bundled `scripts/latex_to_omml.py`
(Python stdlib only) converts LaTeX math — fractions, roots, sums/integrals,
limits, matrices, `cases`, `aligned`, accents, Greek letters, `\mathbb`,
`\mathcal`, and `\text{...}` — directly into valid OMML.

Three RTL rules govern equations in a Persian `.docx`:

1. **Math runs use `Cambria Math` (`ascii`/`hAnsi` only) with `w:rtl="0"`.**
   Otherwise `Normal` style's Persian font and `<w:rtl/>` from `persianize_styles()`
   bleed into the equation. Leaving `w:cs` unset on math runs keeps `verify_docx.py`
   happy unless `\text{...}` actually contains Persian words.
2. **Display equation paragraphs set `<w:bidi w:val="0"/>`.** Because `Normal`
   carries `<w:bidi/>`, an unflagged paragraph inherits RTL direction and can
   mirror the entire formula in RTL-enabled Word installations.
3. **Numbered display equations («(۱)» or «(۲-۱)») use a 3-column borderless
   `cantSplit` RTL table** (`15%` empty visual right | `70%` centered LTR
   `<m:oMathPara>` | `15%` Persian label on the visual left). Mixing an LTR
   formula and an RTL Persian number in one paragraph either loses true
   centering or scrambles parentheses around `(۲-۱)`.

### 7.1 In `python-docx`

```python
from scripts.latex_to_omml import add_inline_math, add_display_math

# Inline equation inside an RTL Persian sentence
p = doc.add_paragraph()
rtl_paragraph(p)
fa_run(p, "ضریب همبستگی از رابطه‌ی ")
add_inline_math(p, r"r = \frac{\sum_{i=1}^{n}(x_i - \bar{x})(y_i - \bar{y})}{\sqrt{\sum_{i=1}^{n}(x_i - \bar{x})^2 \sum_{i=1}^{n}(y_i - \bar{y})^2}}")
fa_run(p, " محاسبه می‌شود.")

# Centered LTR display equation (unnumbered)
add_display_math(doc, r"\sigma^2 = \frac{1}{n - 1} \sum_{i=1}^{n} (x_i - \bar{x})^2")

# Numbered display equation — builds the 3-col borderless cantSplit RTL table
# Digits in number= or \tag{...} are automatically converted to Persian: "2-1" → "(۲-۱)"
add_display_math(doc, r"\hat{y}_i = \beta_0 + \sum_{j=1}^{p} \beta_j x_{ij} + \varepsilon_i", number="۲-۱")
```

### 7.2 From `docx-js`, templates, or CLI (`--docx`)

If you generate the `.docx` in JavaScript (`docx-js`) or from a template, write
standard LaTeX delimiters in your text runs — `$...$` for inline equations, and
a standalone `$$...$$` paragraph for display equations (add `\tag{۲-۱}` inside
`$$...$$` when you want a numbered 3-column equation row) — then run the
post-processor before `verify_docx.py`:

```bash
python3 scripts/latex_to_omml.py --docx output.docx
python3 scripts/verify_docx.py output.docx --expect-font Vazirmatn --fix --sanitize
```

`verify_docx.py` reports the `<m:oMath>` count and warns if any raw `$...$` or
`\frac{...}` LaTeX leaked into `<w:t>` runs unconverted, or if an
`<m:oMathPara>` paragraph inherited RTL direction without `<w:bidi w:val="0"/>`.
