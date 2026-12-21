---
description: Run the Revayat Novel quality gates over a book or a built Word file
argument-hint: [working directory, default ./work]
---

Run Stage 5 of the [six-stage workflow](../skills/revayat-novel/references/multi-agent-workflow.md) in `${1:-work}`. Check that the Book IR, current meaning and fluency records, locked glossary, and any built Word file refer to the same revision. Use the installed `revayat-novel` help for flags and quote paths containing spaces.

- Run `revayat-novel falint lint <work>` for Persian typography.
- When a DOCX is ready, run `revayat-novel qa docx <file.docx> --work <work> --json` for OOXML structure, links and assets. Read `findings` and `counts`.
- Run `revayat-novel render-qa <file.docx> --out <render-dir>` and open every rendered page. Record the reviewed evidence with `revayat-novel doc-qa review <file.docx> --work <work> --evidence <evidence.json>`.

Collect findings against the same revision. Repair one batch through the coordinator and rebuild and recheck affected evidence if the candidate changed. After recording the current final stage, run `revayat-novel qa check <work>` and `revayat-novel doc-qa check <file.docx> --work <work>`. Require successful exits, the current receipts and no blocking findings before delivery.

Keep results in the workflow log. Explain what each finding means for the reader, where it occurs, and whether it blocks Stage 6. Report the verified scope and any missing coverage.
