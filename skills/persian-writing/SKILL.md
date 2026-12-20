---
name: persian-writing
description: "Write and independently review natural Iranian Persian with source-matched narration, spoken dialogue, clear rhythm, consistent orthography, and correct bidirectional presentation."
license: MIT
metadata: {"version":"1.4.0","adaptation":"revayat-novel-native"}
---

# Persian Writing

Read [Writing style](references/writing-style.md) and
[Orthography](references/orthography.md) before writing or reviewing Persian.
For a translated book, also read the bundled [Persian translation
skill](../persian/SKILL.md) or, in a standalone book installation, use both
guides in [Writing voice](../revayat-novel/references/writing-voice.md).

## Draft

1. Choose the register for each voice. A narrator can use clear written Persian
   while the characters speak as they would aloud. Follow the user's brief and
   the source's shifts in intimacy, formality, and point of view.
2. Write from the meaning. Build sentences in Persian order. Read them aloud
   to catch translated collocations, stiff verbs, excessive ceremony and a
   rhythm that gives every sentence the same weight.
3. Keep the timing of an interruption or a joke. Carry recurrent wording
   through to its later payoff. Preserve deliberate formality, repetitions,
   ambiguities, and roughness where they characterize a speaker or narrator.
4. Check the spelling, punctuation, and direction. For books, preserve locked
   terms, notes, emphasis, literals, and exact worksheet ownership.

## Review

Read complete scenes in Persian, including neighboring worksheet fragments.
Check whether the narrator sounds natural in written Persian and each character
sounds like themself. Listen for a dropped setup, flat punch line, or a register
that changes accidentally at an assignment boundary. Suggest the smallest
repair that restores the effect. Record uncertainty by unit ID and renew meaning
review after substantive changes.

Use `revayat-novel persian-lint --check --style FILE` on plain prose. For book
projects use `revayat-novel falint lint <work>` and the book's existing locked
edit flow. Inspect Word output using the
[native document checks](../revayat-novel/references/docx-and-ooxml.md). The
native tools check mechanics. Prose judgment and rendered page review are
separate steps.

This is the Revayat Novel adaptation of Persian Writing 1.4.0. The [MIT
license](LICENSE) applies to this guide and its references.
