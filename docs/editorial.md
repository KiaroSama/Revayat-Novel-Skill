# Editorial review and delivery

Build translation worksheets before dispatching work. Keep the source snapshot, manifests, and replies in the work directory.

```text
revayat-novel chunk build <work> --glossary glossary.json --voice voice.md --neighbors 2
revayat-novel pages build <work> --glossary glossary.json --voice voice.md --neighbors 2
```

All three options are optional. `--glossary` takes an approved glossary JSON file, `--voice` takes a UTF-8 brief, and `--neighbors` supplies up to three original source excerpts on either side. The worksheet includes applicable locked entries, voice cards, the supplied brief, and the selected excerpts in a read-only JSON frame. Translate only the units headed by `@@`. Echo the request line and unit headers. Leave the context frame out of the reply.

`--max-chars` and `--max-tokens` include the rendered worksheet and the minimum reply envelope when context is enabled. Reserve model capacity for the translated answer. Neighbor excerpts are bounded and identified by source unit. Oversized guidance or indivisible prose produces a named refusal. The builder keeps complete translatable prose.

The manifest records the dependency files and their hashes. A changed or missing file blocks status, merge, and later verification. A changed source neighbor also blocks a page reply. Keep the old worksheets and replies in their original work directory when rebuilding for changed inputs. Use a fresh work directory with the original source, and obtain replies bound to the new request. Existing context-free worksheets retain their request format. Final QA checks locked glossary obligations when the translation bound an explicit glossary.

## Meaning and fluency

Every translator and fluency reviewer reads both required [Persian
guides](../skills/revayat-novel/references/writing-voice.md) before starting.
Review natural written narration, each character's dialogue, and humor across
worksheet boundaries.

Run `revayat-novel meaning sheets <work>` and distribute the numbered JSON files. After reviewing their source and target text, write a claims JSON file with `request` from the manifest, `sheets` containing every numbered sheet request in order, and `reviewed` listing the unit IDs that were actually read. Supply findings separately as a JSON array. An empty findings array still requires complete coverage.

```text
revayat-novel meaning record <work> --claims meaning-claims.json --findings findings.json
revayat-novel meaning status <work>
revayat-novel fluency sheets <work>
revayat-novel fluency record <work> --claims fluency-claims.json --edits edits.json
revayat-novel fluency status <work>
```

Make separate fluency claims from the fluency sheets. Fluency records bind to the current meaning approval. Each proposed edit has `id` and `text`. Apply accepted proposals with `revayat-novel fluency apply <work>`. If the application was interrupted, rerun the same command to reconcile the pending journal. A conflict requires inspecting the retained book and proposal. After any text change, obtain a fresh meaning approval and complete fluency review for the updated revision.

## Sign off the current revision

Use the current `revision` from the editorial manifest. Record each stage separately with `revayat-novel pages record-stage <work> <evidence.json>`, in this order.

| `stage` | Evidence required |
| --- | --- |
| `initial_translation` | Current source coverage and clean Book IR checks |
| `typesetting_layout` | Checked candidate DOCX |
| `independent_review` | Current complete meaning and fluency approvals |
| `apply_edits` | Current approvals, including renewed review if edits changed the book |
| `recheck_and_repair` | Checked DOCX and complete rendered page review |
| `final_review_delivery` | Checked delivery DOCX and complete rendered page review |

Each JSON object has `stage`, `revision`, `document`, `rendering`, and `reviewed_pages`. File entries are `{"path":"<absolute path>","sha256":"<lowercase SHA-256>"}`. Use `null` for a file that the stage does not require and `[]` when the stage does not review rendered pages. Maintain one evidence file per stage.

Run `revayat-novel render-qa <candidate.docx> --out <render-dir>` to produce `render-evidence.json`. Copy its `document` entry into the stage evidence. Set `rendering` to the path and SHA-256 of `render-evidence.json`. Open each PNG before recording its hash in `reviewed_pages`, in report order. PDF-source delivery also requires all source pages to have current acceptance evidence. Record each visual stage with `pages record-stage` or `doc-qa review <candidate.docx> --work <work> --evidence <evidence.json>`. After delivery review, run `doc-qa check <candidate.docx> --work <work>` against the exact file you intend to deliver.
