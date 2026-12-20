# Bundled skills

[Revayat Novel](revayat-novel/SKILL.md) translates books into Persian through a
[six-stage workflow](revayat-novel/references/multi-agent-workflow.md). The bundle
includes the book skill and the three editorial skills below. Choose an editorial
skill by the language of the prose you are writing, regardless of the source
language. Claude Code exposes the skills under the `revayat-novel` namespace.

| Language | Skill | Upstream revision | License |
| --- | --- | --- | --- |
| Persian | [persian](persian/SKILL.md) | [Mojtaba-Alehosseini/persian-skill](https://github.com/Mojtaba-Alehosseini/persian-skill/tree/d7bab9cb741baa74e50c1aaba66d25b5c4280f79) | [MIT](persian/LICENSE), [NOTICE](persian/NOTICE) |
| English | [humanizer](humanizer/SKILL.md) | [blader/humanizer v5.0.2](https://github.com/blader/humanizer/tree/772ddef05eaca885ea74a24eb3ff56c96a200a3b) | [MIT](humanizer/LICENSE) |
| Russian | [great-russian](great-russian/SKILL.md) | [frolin/great-russian-skill](https://github.com/frolin/great-russian-skill/tree/c9ba8661768927c21b7ba5608e63dce832c568b5) | [MIT](great-russian/LICENSE) |

The Rust `1.100.1` workspace in `crates/` provides `persian-lint` and
`persian-lookup` through `bin/revayat-novel` or `bin/revayat-novel.exe`.
Use `revayat-novel persian-lint --help` or `revayat-novel persian-lookup --help`
for CLI options. The [bundled font](revayat-novel/assets/fonts/vazirmatn/) is
Vazirmatn v33.003; read its [OFL license](revayat-novel/assets/fonts/vazirmatn/OFL.txt)
for redistribution terms. The standalone installer stages the book skill,
its fonts, and the binary.

The [host packages](../README.md#plugin-formats) include native manifests and standalone installation guides. See the
[writing guide](revayat-novel/references/writing-voice.md) for host-specific skill
keys and the fallback for standalone installations.
