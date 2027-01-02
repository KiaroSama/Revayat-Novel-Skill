# Bundled skills

[Revayat Novel](revayat-novel/SKILL.md) translates books into Persian through a
[six-stage workflow](revayat-novel/references/multi-agent-workflow.md). The bundle
includes the book skill and the six editorial skills below. Read all four required
writing guides when drafting or independently reviewing Persian prose,
regardless of the source language. Claude Code exposes the skills under the
`revayat-novel` namespace.

| Language | Skill | Upstream revision | License |
| --- | --- | --- | --- |
| Persian | [persian](persian/SKILL.md) | [Mojtaba-Alehosseini/persian-skill](https://github.com/Mojtaba-Alehosseini/persian-skill/tree/d7bab9cb741baa74e50c1aaba66d25b5c4280f79) | [MIT](persian/LICENSE), [NOTICE](persian/NOTICE) |
| Persian | [persian-writing](persian-writing/SKILL.md) | [ali2000hos/persian-writing](https://github.com/ali2000hos/persian-writing/tree/960d70a3cb3eff2a16f26bcdcc835bdcd2ea3c9f) | [MIT](persian-writing/LICENSE), [Third-party notices](persian-writing/THIRD_PARTY_NOTICES.md) |
| Editorial | [avoid-ai-writing](avoid-ai-writing/SKILL.md) | [conorbronsdon/avoid-ai-writing](https://github.com/conorbronsdon/avoid-ai-writing/tree/48cd2aa4a556f3d28b497bc25f3b7a5579e7abe4) | [MIT](avoid-ai-writing/LICENSE), [NOTICE](avoid-ai-writing/NOTICE.md) |
| Microcopy | [ux-writing](ux-writing/SKILL.md) | [batuhankarasakal/Skills](https://github.com/batuhankarasakal/Skills/tree/36b162c1db8272ccd529eab8fb6636c07c2740ba/skills/ux-writing) | [MIT](ux-writing/LICENSE) |
| English | [humanizer](humanizer/SKILL.md) | [blader/humanizer v5.0.2](https://github.com/blader/humanizer/tree/772ddef05eaca885ea74a24eb3ff56c96a200a3b) | [MIT](humanizer/LICENSE) |
| Russian | [great-russian](great-russian/SKILL.md) | [frolin/great-russian-skill](https://github.com/frolin/great-russian-skill/tree/c9ba8661768927c21b7ba5608e63dce832c568b5) | [MIT](great-russian/LICENSE) |

The Rust `1.101.0` workspace in `crates/` provides `persian-lint` and
`persian-lookup` through `bin/revayat-novel` or `bin/revayat-novel.exe`.
Use `revayat-novel persian-lint --help` or `revayat-novel persian-lookup --help`
for CLI options. The [bundled font](revayat-novel/assets/fonts/vazirmatn/) is
Vazirmatn v33.003; read its [OFL license](revayat-novel/assets/fonts/vazirmatn/OFL.txt)
for redistribution terms. The standalone installer stages the book skill,
its fonts, the binary, and the four full local static guides as part of the book's
[Writing voice](revayat-novel/references/writing-voice.md) reference.

The [host packages](../README.md#plugin-formats) include native manifests and standalone installation guides. See the
[writing guide](revayat-novel/references/writing-voice.md) for host-specific skill
keys and the route for standalone installations.

The upstream editorial skills are vendored as static text and data only. Their original guides and over-length references are retained in full; split reference parts reconstruct the pinned originals (one nonsemantic trailing space in the translation reference is normalized). Runtime scripts, optional services and upstream font packs are deliberately not bundled. Existing Novel Persian Rust lookup data and native typography remain authoritative.
