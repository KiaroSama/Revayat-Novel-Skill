# Speech and inner thought review

21 December 2026. Baseline `51fc1f8`. Implemented as an opt-in review for edition 3.6.0.

## Evidence

The [writing guide](../../skills/revayat-novel/references/writing-voice.md#dialogue-and-inner-speech)
asks reviewers to follow a voice across page and worksheet boundaries. The
fluency sheets identify ordinary units. The book typography check tracks
quotation order and protects typed literals. Neither cue gives editorial
intent. A quotation may be a title, and italics may emphasize a word.

## Alternatives

Keep the current fluency review alone. The reviewer can read the scene in order,
but must track spans and invalidate old decisions by hand. An optional view
groups cues and binds decisions to the reviewed revision while leaving the
editorial judgment with the reviewer.

## Cases

These original examples illustrate review decisions. Their linguistic outcomes
depend on the scene and should be checked with both Persian guides. The
structural behavior can be tested with synthetic fixtures.

| Input | Outcome | Reason |
| --- | --- | --- |
| «ببخشید، می‌شه یه لحظه صبر کنین؟» | `spoken` | Polite address can still use spoken verb endings. |
| «گفتم که نمی‌تونم بیام.» split across a page | `spoken` | Keep the two spans together so the reviewer can assess the whole turn. |
| The italic word *همین* in a narrative sentence | `narrative` or `unknown` | Emphasis alone cannot establish inner speech. |
| *حالا از کجا پیداش کنم؟* in italic runs across a page | `inner_thought` when the scene supports it | Direct inner thought can be colloquial and unquoted. |
| «خانهٔ خاموش» used as a book title | `title` | Keep the title's spelling and register. |
| لحظه‌ای مکث کرد و به در خیره شد. between two turns | `narrative` | Preserve the written register of the bridge. |
| An unmatched quotation or unclear speaker | `unknown` when uncertain | The reviewer needs context and can preserve uncertainty. |

## Decision

Run `revayat-novel speech-review view <work>` to get a JSON view of the current
book. The `candidates` have an ID and an ordered list of `spans`. Each span has a
stable `unit` ID and inclusive start, exclusive end UTF-8 byte offsets into
the unit's concatenated text runs. Page breaks preserve continuity. Chapter,
scene, table cell, heading, caption, and footnote boundaries separate streams.
Protected runs contribute no cues. Quotation marks and italics locate
candidates. The classification comes from the reviewer.

In a separate JSON file, copy the `request` from the view and provide a
`reviewer` name and one `decisions` entry for each candidate. Each entry takes
the candidate ID as `candidate` and a `classification` from the cases above.

```json
{
  "request": "<request from view>",
  "reviewer": "Reader name",
  "decisions": [{"candidate": 1, "classification": "unknown"}]
}
```

Run `revayat-novel speech-review record <work> --review <review.json>` to save
the classifications in `speech-review.json` inside the work directory. The
record contains the request and decisions, with no copy of the text spans.
`revayat-novel speech-review status <work>` checks the stored review against the
current revision and reports unresolved candidates. It exits with status 1
when the review contains `unknown` decisions or the saved review is stale.
Revise text through the existing editorial workflow, then generate a fresh
speech view. The view and status read the book. Recording writes the sidecar.
Delivery uses its existing gates.

## Revisit

Revisit if reviewers frequently miss unmarked dialogue or cannot follow turns
interrupted by narration, or if reviewing the candidates takes longer than
reading the scene directly. Synthetic checks establish span mapping, review
binding, and refusal on a changed revision. Literary quality and reviewer
agreement on real books remain unmeasured.
