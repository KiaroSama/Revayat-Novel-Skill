# Review evidence and delivery

Read this before meaning or fluency review, after a refusal, and when resuming an older work directory. A review covers the revision and units the reviewer actually examined. Structural checks and benchmark matches cannot certify meaning.

## Make complete review claims

Run `revayat-novel meaning sheets <work>` and read the manifest and the numbered JSON sheets. Each sheet has a distinct request token and an ordered list of units. Compare the full source and target, and write a claims JSON object with:

- `request` from the manifest
- `sheets` containing each numbered sheet request in order
- `reviewed` containing the unit IDs actually examined

Write findings separately as a JSON array. A finding needs `severity` (`error` or `warning`), `code`, `unit`, and `detail`. Keep the issue code stable for the same problem through repairs. A no-findings review still needs complete claims and an empty findings array.

```text
revayat-novel meaning record <work> --claims meaning-claims.json --findings findings.json
revayat-novel meaning status <work>
revayat-novel fluency sheets <work>
revayat-novel fluency record <work> --claims fluency-claims.json --edits edits.json
revayat-novel fluency status <work>
```

You can prepare the first fluency sheets before meaning approval. Record the fluency review only after meaning is accepted. If the accepted meaning review changes after a fluency review has been recorded, issue fresh fluency sheets and review them before recording a new response. Replaying the same response while the approval is current leaves the record unchanged.

The fluency reviewer must read and apply all four `persian`, `persian-writing`, `avoid-ai-writing`, and `ux-writing` through [Writing voice](writing-voice.md). Read connected narration and dialogue across unit boundaries, then record findings against the exact unit IDs. Each proposed edit has `id` and `text`. Use an empty edits array only after a complete no-change review. Flag uncertainty separately by source unit ID. Preserve protected literals, footnote references, and locked terms in edits. Keep each literal’s bold and italic formatting on that literal. Moving the same styling to a different word fails the preservation check.

## Apply and recheck

Use `revayat-novel fluency apply <work>` for recorded edits. It checks the live proposal and meaning approval under the book lock. Rerun it after an interruption to reconcile the pending application. If it reports a conflict, inspect the retained book, review, and journal before making further changes.

New text, typography, metadata, or layout can change the published revision. Set these before the approval you intend to use for delivery, and obtain fresh meaning and fluency approval after changes. Keep the previous review records and the source snapshot. Older requests and approvals require new evidence.

Meaning review carries unresolved error findings across revisions. Recording the same review again does not spend a repair attempt. Repeated unresolved wording, oscillation, and exhausted repair attempts produce a refusal. Diagnose the finding and record a complete new review with evidence for its resolution before advancing.

## Check the exact delivered file

Record separate evidence for `initial_translation`, `typesetting_layout`, `independent_review`, `apply_edits`, `recheck_and_repair`, and `final_review_delivery`, in that order. Use the current `revision` from the editorial manifest in every stage file. Each JSON file has `stage`, `revision`, `document`, `rendering`, and `reviewed_pages`. A file entry contains its absolute `path` and lowercase `sha256`. Use `null` for inapplicable files and an empty array when the stage does not review rendered pages.

Record stages with `revayat-novel pages record-stage <work> <evidence.json>`. Typesetting and both visual stages require a checked DOCX in `document`. Independent review and subsequent stages require the current meaning and fluency records.

Run `revayat-novel render-qa <candidate.docx> --out <render-dir>` for the candidate. Copy the `document` entry in `render-evidence.json` into the visual stage evidence. Set `rendering` to the path and hash of that report. Open every PNG before recording its hash in `reviewed_pages`, in report order. Use `revayat-novel doc-qa review <candidate.docx> --work <work> --evidence <evidence.json>` to record either visual stage. Use `revayat-novel qa docx <candidate.docx> --work <work> --json` to check the package against the current Book IR. The report contains `findings` and `counts`. After recording the final visual stage, require successful `revayat-novel qa check <work>` and `revayat-novel doc-qa check <candidate.docx> --work <work> --json`. The latter first verifies the current stage receipts and the exact candidate, then returns the package report. Clear all error findings before delivery.

For a pair of PNGs, `render-qa --source <source.png> --target <target.png>` checks blank-page status and aspect ratio. The numeric difference measurements help locate changes. Inspect layout and font selection yourself.

Use a fresh render output directory for each DOCX review. `render-qa` refuses
an occupied PDF, raster directory, or evidence filename and leaves the
previous review files intact. An unrelated file or a differently named
reference PDF can already be in that directory. A failed attempt that produced
a PDF keeps its available diagnostics under a separate `render-attempt-*`
directory and reports that path. Only successful comparisons publish
`render-evidence.json` beside the final PDF and raster files.

For PDF sources, preview and render each source-page job with `pages preview` and `pages render`. Inspect the source and target sheets before using `pages review` and `pages accept`. Missing or changed files invalidate review. Report unavailable rendering or OCR coverage separately.

## Size and context

Each numbered review sheet holds up to twenty units and 32 KiB of encoded JSON, including source text, target text, and locked terms. If a single unit exceeds that limit, reduce the locked terms or split the unit before issuing the review. Measure any separately supplied glossary, approved voice choices, and context against the model's remaining budget. Use real surrounding passages when the reviewer needs context for a split clause.
