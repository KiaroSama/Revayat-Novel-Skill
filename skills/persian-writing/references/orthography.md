# Persian orthography

Adapted from Persian Writing 1.4.0 under its [MIT license](../LICENSE).
Check letters, half-spaces, punctuation, and direction after working on voice.
Use the host file's conventions consistently and preserve protected literals,
note anchors, emphases, and identifiers.

## Half-space

Use the zero-width non-joiner between a verb and its «می» or «نمی» prefix
when it is a verb: «می‌خواهم»، «نمی‌دانست». Use it before common plural
and comparative suffixes: «کتاب‌ها»، «خانه‌هایشان»، «بزرگ‌تر»، «بهترین».
The spelling of a compound is a language decision. Use «هم‌کلاسی»،
«بی‌صدا»، «گفت‌وگو» and «همین‌جا» where those are the intended words.

A similar string can carry a different sense. «موی تر» is wet hair and
«بزرگ‌تر» is an adjective with a comparative suffix. Make these decisions
in context. Use real spaces between separate words such as «به سمت». The
half-space keeps joining forms apart without creating a gap between words.

## Letters and digits

| In editable Persian prose | Use |
| --- | --- |
| Arabic yeh and kaf forms | Persian «ی» and «ک» |
| Arabic-Indic or Latin digits in prose | Persian digits «۰۱۲۳۴۵۶۷۸۹» |
| Code, an address, a web link, an ISBN, or other exact identifier | Its original characters and digit system |
| Kashida added for decoration | Ordinary joined letters without added stretch characters |

Write short approximate counts in words when natural in narration, such as
«دو سه قدم». Use digits for exact years, measurements, and structured
material where the edition calls for them. Preserve the numerical value.

## Punctuation and spacing

- Use «،»، «؛» and «؟» in Persian prose. The full stop, colon, and exclamation
  mark have the same forms as in Latin writing.
- Use «گیومه» for quoted speech. Set off dialogue turns as the book requires.
  Preserve a meaningful interruption or hesitation with appropriate Persian
  punctuation. Use «…» where the edition uses an ellipsis.
- Leave one space after punctuation and no space before it, where followed
  by more prose. Keep parentheses and quotation marks close to their contents.
- Choose a comma, parentheses, or a new sentence when an imported dash
  disrupts Persian reading. Preserve verbatim text and structural markers.

## Ezafe and هکسره

After a silent heh, use the edition's chosen form consistently, such as
«خانهٔ من». After a consonant, the ezafe is usually unwritten. Use the kasre
when it prevents confusion.

The colloquial ending «ـه» can stand for «است». It cannot stand for the
ezafe. Test the phrase by substituting «است». If the meaning breaks, the
ending is probably not the copula.

| Wrong | Right | Explanation |
| --- | --- | --- |
| «کتابه من» | «کتابِ من» | The book belongs to someone. |
| «خونهه مادربزرگ» | «خونهٔ مادربزرگ» | The two words are joined by an ezafe. |
| «چه کتابِ خوبِ» | «چه کتابِ خوبیه» | The second ending stands for «است». |

Keep colloquial spellings legible. «لطفاً» uses the customary tanvin of an
Arabic loan. Use «گاهی» instead of «گاهاً».

## Mixed-script direction

Render Persian in its logical character order. Where natural, lead with
a Persian word so automatic paragraph direction follows it. For example:
«کتابخانهٔ React را نصب کنید.» Keep a Latin run together and punctuate the
surrounding sentence in Persian.

When a sentence must start with Latin text, follow the book's
[mixed-script rules](../../revayat-novel/references/persian-typography.md#mixed-persian-and-latin).
In Word, the paragraph carries direction and logical start alignment. Set the
complex-script font through the document and check actual rendering. Never
reverse or pre-shape strings to correct an appearance problem.

Use `revayat-novel persian-lint --check --style FILE` to inspect plain prose
and `revayat-novel falint lint <work>` to check a book. Review mechanics
findings in context. Do not run arbitrary substitutions through structured
worksheets or the Book IR.
