# Use all four required writing guides

Before drafting, resuming, independently reviewing, or applying prose edits, read and apply all four:
`persian`, `persian-writing`, `avoid-ai-writing`, and `ux-writing`.

| Required guide | Native Claude plugin key | Standalone full local guide |
| --- | --- | --- |
| Persian | `revayat-novel:persian` | [Full guide](editorial-skills/persian/GUIDE.md) |
| Persian Writing | `revayat-novel:persian-writing` | [Full guide](editorial-skills/persian-writing/GUIDE.md) |
| Avoid AI Writing | `revayat-novel:avoid-ai-writing` | [Full guide](editorial-skills/avoid-ai-writing/GUIDE.md) |
| UX Writing | `revayat-novel:ux-writing` | [Full guide](editorial-skills/ux-writing/GUIDE.md) |

On hosts without named invocations open the corresponding `skills/<name>/SKILL.md`
from the plugin root. A standalone core installation contains the full static copies
above with their local references and licenses; no external install or download is
required. Read the guides and their relevant references in either route. If any
guide is missing, report the missing guide to the coordinator, stop that editorial
pass, and do not claim it was applied.

Give this route to every translator and fluency reviewer, including workers
handling pages, chunks or book shards. Each worker confirms which guides were
used separately from the worksheet and reports unresolved voice choices by
unit ID. In serial work, read all four again for the independent fluency pass.
Use the guides for the language of editable prose, not the source language.
A Russian or English source still uses all four for Persian translation.
Use the English or Russian companion skill for separate English or Russian work.

Apply Avoid AI Writing only as contextual editorial advice, not an authorship
detector; use the Persian guides for Persian linguistic decisions. UX Writing
applies to in-world UI, signage, system notices, captions and other functional
microcopy, not to flattening narration or character dialogue. Source meaning,
deliberate repetition, tone, literary rhythm, protected spans, locked terms,
note anchors and worksheet identities always prevail. Do not execute upstream
scripts or upload private prose to external services.

## Persian guide

1. Read the source in context. Identify the narrator's register, each speaker,
   the addressee, and the intent. Preserve every claim, action, qualification,
   deliberate ambiguity, and shift in intensity. Keep approved names, terms,
   dates, and numbers.
2. Build Persian sentences from the meaning. Use idiomatic word order and
   collocations. Where an English passive leaves the actor unnamed, use a
   natural Persian construction that leaves the same uncertainty. Restart
   long clauses where the rhythm calls for it. Keep emphasis over the words
   performing the equivalent function.
3. Preserve locked terms, protected literals, the ordered worksheet IDs,
   note anchors, and any authored paragraph or scene transition. Read
   [Translation policy](translation-policy.md) and keep the source and reply
   together for the bilingual meaning check.

## Dialogue and inner speech

For a Persian novel, write spoken turns and direct self-talk in natural
colloquial Persian, including unquoted thoughts in italics. Keep narration
in written Persian. A speaker can sound polite, solemn or sarcastic in speech.
Convey that with address, word choice and pauses. Check the pronouns, object
markers, verb endings and contractions across the entire turn. A spoken
opening followed by a written verb can break the voice.

For example, the spoken form of «من که این را می‌دانم» can be «من که اینو
می‌دونم». A polite reply can be «خیلی لطف کردین». Keep quoted titles,
inscriptions, citations and narration with a single emphasized word in their
own register. Read across page and worksheet boundaries before judging a
turn. Preserve the emphasis on its Persian equivalent.

For an optional separate speech review, run `revayat-novel speech-review view
<work>`. It groups quotation and italic spans by unit ID, including passages
split by a page break. Read the surrounding scene and classify each candidate
as spoken, inner thought, narrative, title, or unknown. Save the decisions
with `revayat-novel speech-review record <work> --review <review.json>` and check
them with `revayat-novel speech-review status <work>`. Generate a fresh view
after an edit. Continue to use the fluency workflow for any proposed prose
changes. The review JSON contains the view's `request`, a `reviewer` name,
and `decisions` with one `candidate` ID and `classification` per entry.

## Persian Writing guide

1. Give narration a natural written cadence suited to the source. Use a plain
   verb where a bookish construction adds no effect. In speech, use turns
   someone could say aloud and match each speaker's formality, forms of address,
   hesitations, and rhythm. Reserve stiff or ceremonial diction for a voice
   that uses it on purpose.
2. Read complete scenes aloud, across worksheet splits. Look for inherited
   English structure, stock phrases, and adjacent sentences that fall into
   the same rhythm. Keep a joke's setup, pause, punch line, and callback
   together. Let the source deliver the joke without extra explanation.
3. Check Persian letters, half-spaces, ezafe, quotes, digits, and direction with
   [Persian typography](persian-typography.md). A word-final «ـه» can mean
   «است» in speech. An ezafe calls for «کتابِ من», for example. Leave protected
   identifiers and original quotations as given. Use `revayat-novel falint
   lint <work>` to check book mechanics.
4. Read for fluency independently of the bilingual meaning check. Propose
   the smallest changes that restore the effect. Submit them through the
   [review contracts](review-contracts.md) and compare edited wording to the
   source again before approval.
