# Persian typography and bidirectional text

## The rule everything else follows from

**Never reverse a string, and never pre-shape letters.**

Persian is stored in *logical* order - the order you say the words in. Visual
order is produced at render time by the Unicode bidirectional algorithm, given
a base direction. Word is told that base direction with `w:bidi` on the
paragraph and `w:rtl` on the run; the reader's text engine does the rest.

Reversing a string produces text that happens to look right in one viewer, and
is broken in every other, unsearchable, uncopyable and impossible to edit. If a
tool's Persian output shows disconnected letters or words in reverse order, its
renderer lacks bidi and shaping - that is a bug in the renderer, and the fix is
never to pre-mangle the text.

This is also why the sentence-final full stop needs no special handling. `.` is
a neutral character; with the correct base direction it lands on the left of a
Persian sentence automatically.

## Mixed Persian and Latin

A Latin name inside a Persian sentence stays left-to-right *within* the
right-to-left paragraph:

> او در سال ۱۹۸۴ با John Smith دیدار کرد.

Use `w:bidi` on the paragraph, `w:rtl` for Persian runs, and logical start alignment (`<w:jc w:val="start"/>`). Latin runs keep their reading order.

When a Persian sentence starts with an English word, put `RLI` (`U+2067`) before the word and `PDI` (`U+2069`) after the final punctuation. In plain text or a `dir="auto"` container, prepend `RLM` (`U+200F`) before `RLI` to set paragraph direction. Leave purely English lines unwrapped. An isolate does not replace OOXML direction or script-specific runs.

The same applies in HTML if you ever render a preview: set
`<html lang="fa" dir="rtl">`, use logical CSS properties
(`padding-inline-start`, `border-inline-start`) rather than left/right, and
isolate Latin fragments with `<bdi>` or `unicode-bidi: isolate`.

## What `revayat-novel falint fix` changes

| From | To | Note |
| --- | --- | --- |
| `ي` `ى` | `ی` | Arabic yeh → Persian yeh |
| `ك` | `ک` | Arabic kaf → Persian keheh |
| `ـ` | removed | tatweel/kashida is decorative |
| `٠`–`٩` | `۰`–`۹` | Arabic-Indic → Persian digits |
| `0`–`9` | `۰`–`۹` | only outside identifiers. Use `falint fix <work> --keep-digits` to preserve digit forms |
| `,` `;` `?` | `،` `؛` `؟` | only after a Persian letter or digit |
| `"…"` | `«…»` | review quotation changes |
| `...` | `…` | review ellipsis changes |
| ` ،` | `،` | no space before punctuation |
| `،x` | `، x` | one space after |

For standalone UTF-8 text, `persian-lint --digits` accepts `persian`,
`latin` and `keep`. Use `falint lint <work>` to inspect the Book IR before
applying changes. Preserve authored Arabic quotations in their original
letterforms and review any affected unit individually before committing edits.

## Zero-width non-joiner (نیم‌فاصله)

U+200C is a real orthographic character in Persian, not decoration. `می‌رود`
and `می رود` are different; so are `کتاب‌ها` and `کتاب ها`.

Because it carries meaning, the fixer only inserts it for patterns that are
unambiguous:

- verb prefixes: `می` and `نمی`, and only when the following word can be a
  finite verb. `می` is also the noun *wine*, so `می ناب` (fine wine) and
  `می رود` (goes) are the same shape - and the word after it decides.

  **A join needs positive evidence, and the absence of evidence preserves the
  text.** The word must read as a finite verb form: a stem from the closed list in
  the linter's recognized stems plus a personal ending, present (`می‌رود`, `می‌نویسم`) or past
  (`می‌رفت`, `می‌رفتند`). Anything else is left exactly as written and reported as
  `zwnj-prefix-undecided` for a reader to settle.

  This replaced a test on the **last letter** of the following word, on the
  reasoning that every finite `می`-form ends in م/ی/د/ت. True, and not enough:
  `سفید` and `تلخی` do too, so `می سفید نوشید` - *he drank white wine* - came out
  as `می‌سفید نوشید`. A verb outside the list is a missing ZWNJ somebody has to
  add; a wrongly joined one is a changed sentence nobody notices.
- plural and possessive suffixes: `ها`, `های`, `هایی`, `هایم`, `هایت`, `هایش`,
  `هایمان`, `هایتان`, `هایشان`
- comparatives: `تری` and `ترین` only

**Bare `تر` is reported, not joined.** On its own it is also the adjective
*wet*, so `موی تر` (wet hair) and `بزرگ تر` (bigger) differ only in the part of
speech of the word before them, which this pass cannot know. `falint lint`
reports it as `zwnj-comparative` and a reader decides; joining it blindly turned
`دست تر را خشک کرد` into a comparative that says nothing.

**`تری` and `ترین` are declined after a function word.** They are suffixes on an
adjective, and a preposition has no comparative: `از تری موهایش` is *from the
wetness of her hair*, not *from-er*. The excluded set is a closed class -
prepositions, conjunctions, determiners, particles - which is what makes the check
defensible, and everything outside it is allowed to be an adjective. A declined
join is reported as `zwnj-comparative-undecided`.

It never removes an existing ZWNJ, and it never guesses at `بی`, `ای`, `تان`,
`شان` or `مان`, where a blind rule would corrupt real words. Anything beyond
this list is a translator's judgement, not a regex's.

## What is protected from every rule

The fixer decomposes text with the markup parser first, so it never sees
emphasis markers, verbatim spans or footnote tokens. Within the remaining
prose it also masks:

- URLs and email addresses
- digit groups joined by `.` `:` `/` `-` - versions, dates, ISBNs
- any Latin word

So `https://example.com/a,b?x=1`, `978-0-19-953556-9` and `COVID-19` come
through a Persian paragraph untouched, while the Persian comma two words later
is still corrected.

## What `revayat-novel falint lint` reports but will not fix

These need a human or a re-translation:

| Code | Meaning |
| --- | --- |
| `untranslated` | a long Latin passage, or no Persian at all |
| `arabic-forms` | Arabic letterforms survived the fix pass |
| `guillemets` | unbalanced `«` / `»` |
| `latin-quotes` | straight or curly Latin quotes in Persian prose |
| `double-punctuation` | repeated `،` `؛` `؟` `!` |
| `script-collision` | a Latin and a Persian letter with no space between them |

## Fonts

The default Persian face is static Vazirmatn, bundled under `skills/revayat-novel/assets/fonts/vazirmatn/`. The OOXML writer sets `w:cs="Vazirmatn"` for complex-script runs and embeds the font. Check the resulting font table, embedded parts, and the actual render. A machine with only the variable font installed may substitute another face; a successful open is not proof of the rendered font.

A font lacking Persian glyphs causes missing characters. A renderer lacking shaping separates or reverses glyphs. Diagnose these separately rather than rewriting the stored text.
