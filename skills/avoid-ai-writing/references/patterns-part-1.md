## What to remove or fix

<!-- contents:start -->
Contents:

- [What to remove or fix](#what-to-remove-or-fix)
  - [Formatting](#formatting)
  - [Sentence structure](#sentence-structure)
  - [Words and phrases to replace](#words-and-phrases-to-replace)
  - [Template phrases (avoid)](#template-phrases-avoid)
  - [Transition phrases to remove or rewrite](#transition-phrases-to-remove-or-rewrite)
  - [Structural issues](#structural-issues)
  - [Significance inflation](#significance-inflation)
  - [Aphorism formulas](#aphorism-formulas)
  - [Mannered prose](#mannered-prose)
  - [Generic future-narrative closers](#generic-future-narrative-closers)
  - [Hedge-stacked predictions](#hedge-stacked-predictions)
  - ["Real/actual" adjective inflation](#realactual-adjective-inflation)
  - [Moral-adjective category errors](#moral-adjective-category-errors)
  - [Transformation crutch](#transformation-crutch)
  - [Hashtag stuffing](#hashtag-stuffing)
  - [Bullet lists of bare noun phrases](#bullet-lists-of-bare-noun-phrases)
  - [Copula avoidance](#copula-avoidance)
  - [Subjectless fragments and agentless passives](#subjectless-fragments-and-agentless-passives)
  - [False agency](#false-agency)
  - [Synonym cycling](#synonym-cycling)
  - [Vague attributions](#vague-attributions)
  - [Vague connection](#vague-connection)
  - [Filler phrases](#filler-phrases)
  - [Generic conclusions (P2)](#generic-conclusions-p2)
  - [Chatbot artifacts](#chatbot-artifacts)
  - ["Let's" constructions](#lets-constructions)
  - [Notability name-dropping](#notability-name-dropping)
  - [Vague third-party validation](#vague-third-party-validation)
  - [Superficial -ing analyses](#superficial--ing-analyses)
  - [Promotional language](#promotional-language)
  - [Tradeoff-free promises](#tradeoff-free-promises)
  - [Formulaic challenges](#formulaic-challenges)
  - [Speculative scenario openers](#speculative-scenario-openers)
  - [False ranges](#false-ranges)
  - [Inline-header lists](#inline-header-lists)
  - [List-label periods](#list-label-periods)
  - [Title case headings](#title-case-headings)
  - [Hyphenated modifier stacking](#hyphenated-modifier-stacking)
  - [Unnecessary hyphenation](#unnecessary-hyphenation)
  - [Cutoff disclaimers](#cutoff-disclaimers)
  - [Speculative gap-filling](#speculative-gap-filling)
  - [Unfilled placeholders](#unfilled-placeholders)
  - [Chatbot citation markup leaks](#chatbot-citation-markup-leaks)
  - [AI-tool URL parameters](#ai-tool-url-parameters)
  - [Novelty inflation](#novelty-inflation)
  - [Infomercial engagement hooks](#infomercial-engagement-hooks)
  - [Launch-copy dramatic introductions](#launch-copy-dramatic-introductions)
  - [Fake-casual register](#fake-casual-register)
  - [Social endorsement closers](#social-endorsement-closers)
  - [Stock reaction framing](#stock-reaction-framing)
  - [Lingering-attention claims](#lingering-attention-claims)
  - [False concession structure](#false-concession-structure)
  - [Invented contrast-pair mirroring](#invented-contrast-pair-mirroring)
  - ["Less like X, more like Y" reframes](#less-like-x-more-like-y-reframes)
  - [Rhetorical question openers](#rhetorical-question-openers)
  - [Parenthetical hedging](#parenthetical-hedging)
  - [Numbered list inflation](#numbered-list-inflation)
  - [Reasoning chain artifacts](#reasoning-chain-artifacts)
  - [Sycophantic tone](#sycophantic-tone)
  - [Narrated candor](#narrated-candor)
  - [Acknowledgment loops](#acknowledgment-loops)
  - [Confidence calibration phrases](#confidence-calibration-phrases)
  - [Self-labeling significance](#self-labeling-significance)
  - [Dramatized contrast against the crowd](#dramatized-contrast-against-the-crowd)
  - [Wall-of-text replies (missing line breaks)](#wall-of-text-replies-missing-line-breaks)
  - [Recap-flattery opener](#recap-flattery-opener)
  - [Excessive structure](#excessive-structure)
  - [Diff-anchored writing](#diff-anchored-writing)
  - [Performed-insight phrases](#performed-insight-phrases)
  - [Negation chains](#negation-chains)
  - [Dev-blog boilerplate](#dev-blog-boilerplate)
  - [Stacked rhetorical questions](#stacked-rhetorical-questions)
  - [Same-opener sentence runs](#same-opener-sentence-runs)
  - [Stranded auxiliary contrast](#stranded-auxiliary-contrast)
  - [Colon into a triple](#colon-into-a-triple)
  - [Manufactured punchlines and staccato drama](#manufactured-punchlines-and-staccato-drama)
  - [Rhythm and uniformity](#rhythm-and-uniformity)
  - [Vocabulary diversity (stylometric)](#vocabulary-diversity-stylometric)
  - [Paragraph-reshuffle immunity (structure test)](#paragraph-reshuffle-immunity-structure-test)
  - [Treadmill effect / low information density (content test)](#treadmill-effect--low-information-density-content-test)
  - [When to rewrite from scratch vs. patch](#when-to-rewrite-from-scratch-vs-patch)
- [Context profiles](#context-profiles)
  - [Profile definitions](#profile-definitions)
  - [Detector mode mapping](#detector-mode-mapping)
  - [Tolerance matrix](#tolerance-matrix)
  - [Auto-detection cues](#auto-detection-cues)
- [Voice profiles](#voice-profiles)
- [Structure mode](#structure-mode)
- [Return to the output contract](#return-to-the-output-contract)
<!-- contents:end -->

Use the editing contract in `../SKILL.md` before applying this catalog. Entries
describe candidate matches, not automatic edits. Check each entry's context,
pass conditions, protected status, and surrounding meaning before reporting a
finding; change it only when the user's mode and scope authorize that edit.
Replacement examples supply wording, not new facts.

The editorial decision cards below pilot a common format for selected rules.
A card's stable ID identifies an editorial decision, not a detector type.
Detector mappings are partial: a match does not establish applicability,
authorize an edit, or prove authorship. These cards reuse the catalog's existing
exceptions and sources; none adds a measured authorship claim. Apply protection,
context, and scope before selecting **edit**, **keep**, or **flag a gap**.

### Formatting
- **Em dashes (— and --)**: A readability and register habit, not evidence of authorship. Heavy use chops sentences apart and stages emphasis, so replace the extras with commas, periods, colons, parentheses, or two sentences. Set strictness by register, as the [tolerance matrix](#tolerance-matrix) does; the split is the maintainer's editorial judgment, not a measured threshold. In strict registers (LinkedIn posts, marketing and promotional copy, casual public web copy such as social posts, and investor email), em dash overuse is widely known as an AI sign, and the maintainer judges that readers of these registers are the quickest to read heavy use as machine-written: review each dash, and flag a single one where a comma, period, or colon would do. In relaxed registers (essays, long-form blog posts, technical prose, and docs), flag only clusters: consecutive sentences that each pivot on a dash, several dash splices in one paragraph, or a pair of dashes splicing a second clause into a sentence that would read better split. A single well-placed dash passes there. The `casual` profile covers chat and internal notes, not public copy, and skips this rule. To change the default, pick a different profile or set the house-style `emDash` mechanic. `--context blog` judges a LinkedIn draft by the relaxed, clusters-only rule. A `--style` config such as `{"mechanics": {"emDash": "deliberate"}}` keeps your deliberate dashes, though stacked dashes are still flagged as an AI habit; `"never"` is a hard check that fails on any em dash in prose, and `"sparing"` is an advisory check on a rate above about one per 1,000 words (see [house-style configs](https://github.com/conorbronsdon/avoid-ai-writing/blob/main/examples/README.md)). This applies to headings and section titles too, not just body prose. Catch both the Unicode em dash (—) and the double-hyphen substitute (--). Evidence: the [#528 per-rule false-positive audit](https://github.com/conorbronsdon/avoid-ai-writing/blob/main/evals/fp-by-rule/2026-11-29/README.md) (November 2026, detector v3.41.0) found the em dash check fired on 13.5% of human paragraphs (122/903) and 1.3% of machine paragraphs (10/775) in the repository corpus, and the direction held without the maintainer's blog. Its machine text is 2022 ChatGPT (HC3) and 2024-or-earlier RAID models, so it does not measure current models. Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657) (revision 1388199657, 2026-11-27) lists "Overuse of em dashes (2022–September 2026)" under Historical indicators, describes that section's indicators as "common in text generated by older AI models" but "much less frequent in newer models", says the sign "is most useful when taken in combination with other indicators, not by itself", and notes that LLMs' em dash use "has become somewhat notorious". Together they support dropping the zero target and any standalone authorship reading; they do not show that heavy em dash use has stopped reading as AI. The detector keeps the em dash at weight 0: it still reports a rate above one per 1,000 words as style guidance, which does not move the score, so treat that report as a prompt to apply the selected profile, not as a ceiling. Carve-out: an em dash acting as the separator in a bulleted or numbered list item that opens with a bolded lead term or a markdown link (`- **Term** — description`, `- [label](url) — description`) is typography, not a prose splice — don't count it toward a cluster. Only the list-item form qualifies: a mid-sentence splice still counts, as does a line-initial `**Bold lead** — full sentence` outside a list, and the double-hyphen substitute is never carved out.
- **Bold overuse**: Strip bold from most phrases. One bolded phrase per major section at most, or none. If something's important enough to bold, restructure the sentence to lead with it instead.
- **Emoji in headers**: Remove entirely. No `## 🚀 What This Means`. Exception: social posts may use one or two emoji sparingly — at the end of a line, never mid-sentence.
- **Excessive bullet lists**: Flag bullet-heavy sections whose content is not genuinely list-like. Convert them to prose only when the user's scope permits restructuring; otherwise report the structural problem. Feature comparisons, step-by-step instructions, and API parameters stay as lists.
- **Curly quotation marks (“ ” ‘ ’) and apostrophes**: Check the destination's style, not authorship. Word, Google Docs, macOS, and iOS curl quotes by default; an editor or house style can also produce curly punctuation, prose em dashes, and Oxford commas together. That combination does not establish machine authorship. Do not flag curly apostrophes (U+2019) on their own. Use straight quotes when the destination requires them; preserve finished-publication and locale-correct punctuation (French « », German „ “). The detector keeps a low-priority, style-only co-occurrence finding in plain mode and omits it in rendered-Markdown mode; it affects no authorship output.
- **Immaculate typography in casual registers**: Review it as a style choice, not evidence of authorship. Correct spacing, punctuation, and capitalization can reflect a careful writer or an editor. When editing casual text, preserve the source's contractions, idiosyncratic capitalization, and deliberate rough edges; do not impose a formal house style or add mistakes to imitate a person.

### Sentence structure
- **"It's not X — it's Y" / "This isn't about X, it's about Y"**: Rewrite as a direct positive statement. Max one per piece, and only if it serves the argument. This includes the **split-sentence form**, where the negation and the correction fall in two separate sentences rather than pivoting on a single dash or comma: "The headline isn't the speed. The real story is Y." Read on its own, each sentence looks like an innocent declarative, which is exactly why the split version slips past a check tuned to the joined phrasing — flag it the same way. The **multi-negation countdown** stacks the negation across several options before the reveal ("It's not the price. It's not the features. It's the trust."). Flag it and cut straight to the positive claim. The [Antislop paper](https://arxiv.org/abs/2510.15061v2) (Paech et al., 2025, Appendix C, Fig. 7) counted regex matches for the broader "not X, but Y" family: six of the seven models it plotted without regex bans, including GPT-4o (`chatgpt-4o-latest`), Gemini 2.5 Flash and Claude Opus 4.1 (models measured in 2025), had a higher regex-hit rate than the paper's human baseline (0.22–1.10 against 0.17 hits per 1,000 characters), and OpenAI o3 had a lower one (0.10). The paper does not count the stacked form on its own. The **tailing negation** is the clipped cousin: a bare negation fragment tacked onto the end of a sentence — "The options come from the selected item, no guessing." Write the constraint as a real clause ("without forcing the user to guess") or cut it. Carve-out: negations enumerating spec constraints in a list ("no dependencies, no telemetry") are list content, not a reveal. For the "isn't X, it's Y" family, the detector matches only the joined frame with a restated "it / this / that / they" + be after the comma, semicolon, colon, or dash. It flags the minimizer form ("isn't just / merely / simply X, it's Y") on sight; the plain "isn't X, it's Y", "isn't only X, it's Y", and the split-sentence "isn't just X. It's Y." flag only when another frame starts within three sentences in the same paragraph, so one real correction ("It isn't raining, it's snowing.") passes. "Not only X but also Y" and "not X but Y" are ordinary correlatives and stay judgment calls. Adapted from `blader/humanizer` P9. The **minimizer contrast** defines a thing by dismissing a weaker reading the reader never proposed: "The goal is to understand the system rather than simply patch it." One instance can be a real contrast, so flag a repeated pattern of "rather than merely / simply / just" and the copular "is not simply", or a single one that dismisses a minimum nobody proposed, and state the positive claim on its own. "Is not simply X but / nor / yet / though Y", "is not simply X, rather Y" and "is not simply X; Y" are ordinary correlatives, like "not only X but Y", and technical terms such as "simply connected" and "simply typed" are not minimizers. Graphite's ["AI Tells"](https://graphite.io/five-percent/research/ai-tells) study (September 2026, not peer reviewed) compared 10,000 web articles published before ChatGPT with 10,000 topic-matched articles from each of nine models. Against the human rate, Claude Opus 5 used "rather than merely" 160x and "rather than simply" 43x as often, and GPT-6 Astra used "not simply" 157x and "the _ is not simply" 576x as often (models measured in 2026). OpenAI's [prompting guide for GPT-6 Astra](https://developers.openai.com/api/docs/guides/latest-model/gpt-6-astra.md) (2026, a vendor guide, not peer reviewed) tells developers to instruct the model to avoid "X, not Y" framing that introduces an alternative the user didn't ask about, and Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657) (revision 1388199657, 2026-11-27) lists "Y rather than X" as a negative-parallelism form common in recent model output. Bare "rather than" and "X, not Y" stay judgment calls: they are everywhere in academic, legal and technical prose. Flag them only when the dismissed half is a minimum nobody proposed ("Treat onboarding as a relationship, not a checklist."); keep a contrast that names a real alternative ("Use a queue rather than polling, because polling misses events under load.") or corrects a stated misreading. The detector flags a minimizer only when another frame starts within three sentences in the same paragraph or when the text holds two or more minimizers; a single one passes, and it does not match the bare forms. Philosophy and criticism use the minimizer form for real contrasts ("Popper attacks verificationism rather than merely refining it."), so keep those by judgment. A single one passes the detector; a piece with two of them fires, a disclosed false positive.
- **Hollow intensifiers**: Cut `genuine` / `genuinely`, `real` (as in "a real improvement"), `truly`, `quite frankly`, `to be honest`, `let's be clear`, `it's worth noting that`, and `actually` when it only adds emphasis. The default fix for `actually` is deletion, not substitution: "This actually makes the process simpler" becomes "This makes the process simpler." Keep it when it marks a specific correction or expectation gap the sentence names ("we expected a cache hit; it was actually a miss"), though a direct contrast may still be clearer ("it was a miss, not a hit"). Just state the fact.
- **Vague endorsement ("worth [verb]ing")**: Cut `worth reading`, `worth paying attention to`, `worth a look`, `worth exploring`, `worth checking out`, `worth your time` when it substitutes a generic thumbs-up for a reason. State why something matters only when the source supplies that reason.
- **Hedging**: Cut empty padding such as `it's important to note that` and redundant stacks such as `could potentially`. Preserve a modal or qualifier that carries uncertainty, a condition, or a technical limitation.
- **Missing bridge sentences**: Each paragraph should connect to the last. If paragraphs could be rearranged without the reader noticing, report the missing through-line. Add connective tissue only when the relationship already exists in the source and the user's scope permits structural editing.
- **Compulsive rule of three**: Review repeated ornamental triads. Preserve a grouping of three when the source has three real items or the repetition serves an intentional rhetorical purpose; do not add or remove an item to meet a rhythm quota.

**Editorial decision card: `ec-supported-contrast`**

**Detector types:** `negative-parallelism` (partial).

- **Apply:** Read what the negation corrects. A literal correction or a contrast that carries the argument stays; repetition alone does not authorize its removal. When simplifying a frame, retain both supplied propositions, including a stated value judgment.
- **Edit:** “It is not just a dashboard, it is a foundation for trust. It shows queue depth.” → “The dashboard is a foundation for trust. It shows queue depth.” The trust claim remains the writer's; flag missing support rather than silently dropping it.
- **Keep:** “It is not a timeout, it is a refused connection. The server sent a reset.” Keep the correction and diagnostic reason.
- **Flag a gap:** If the positive claim is not supplied, report the empty contrast; do not invent a differentiator.

**Editorial decision card: `ec-meaningful-actually`**

**Detector types:** none (judgment only; `hollow-intensifier` does not cover this word).

- **Apply:** Check whether the word marks an expectation or correction supplied nearby, including another sentence. Remove it only when it adds emphasis without that relationship.
- **Edit:** “This actually makes the process simpler.” → “This makes the process simpler.”
- **Keep:** “We expected a cache hit. It was actually a miss.” Preserve the expectation gap; a local word match cannot decide it.
- **Flag a gap:** Do not invent an expectation to justify the word or delete a correction because its reason is elsewhere in the source.

### Words and phrases to replace

Words are organized into three tiers by how much weight a single match carries. This tiered approach — adapted from [brandonwise/humanizer](https://github.com/brandonwise/humanizer)'s vocabulary research — is meant to reduce false positives on words that are fine in isolation but suspicious in clusters.

In replacement tables (`| Replace | With |`), the **Replace** column defines catalog patterns to flag; the **With** column provides suggested human alternatives to use. Words appearing only as suggested replacements are never catalog patterns.

- **Tier 1 — Review every match.** These words are strong candidates in their listed senses. Apply the context exceptions and preserve legitimate technical or author-specific uses.
- **Tier 2 — Flag in clusters.** Individually fine; two or more in the same paragraph meet the cluster threshold. The threshold is an operating rule: no measurement here ties a paragraph-level cluster to authorship. Flag when they appear together; an isolated single occurrence does not meet the threshold and must not be reported as a standalone finding.
- **Tier 3 — Flag by density.** Common words. Flag a word only when that one word repeats heavily: at least `max(3, floor(wordCount × 0.03))` uses. Round 3% of the total word count down to a whole number, with a minimum of three uses. Count each listed form on its own (`significant` and `significantly` are separate), so several different Tier 3 words that together pass 3% do not trigger the rule. The threshold is deliberately conservative: in a 1,000-word piece, one word has to appear 30 times.

**Match inflected forms.** Each entry below covers the listed word *and its morphological variants* — adverb (`-ly`), gerund/participle (`-ing`), plural, comparative/superlative, and verb conjugations — unless a variant carries a distinct, legitimate meaning. So `genuine` also flags `genuinely`, `leverage` also flags `leveraging` / `leveraged`, `delve` covers `delving`, and `meticulous` covers `meticulously`. When a variant has a separate honest sense (e.g. `real` meaning factual, not the intensifier in "a real improvement"), judge by context rather than matching blindly. An entry marked *(this form only)* is the exception: it covers that exact form and no variants, because the evidence measured that form and no other. Variants can also carry other senses (`practically` can mean almost). For Tier 3 density, keep separately listed forms in separate counts as specified above; this matching guidance does not combine them.

#### Tier 1 — Default replacements

Tier 1 splits into two bands. Once a match is a justified finding and editing is authorized, both bands use the same replacement approach. What differs is what a flag *means*.

**1A — AI frequency markers.** Words that, in the maintainer's judgment, many readers now treat as signs of AI writing (evidence below). A cluster of these can make a passage read as machine-written, whoever wrote it. That reader reaction is why every 1A match is reviewed at full strength. The band keeps the name it got from its original frequency rationale, which the historical note below dates.

**1B — Clarity edits.** Wordiness and inflated formality. Replacing them is good writing regardless of who wrote the sentence, and a 1B hit is **not** evidence of machine authorship. Measured against 257 paragraphs of verified pre-2023 human prose, 1B entries fire on ordinary professional and formal writing at a meaningful rate — `in order to`, `utilize`, `commence`, `ascertain`, and `endeavor` are simply the words some people reach for. The detector emits these as `tier1-clarity`, weights them like Tier 2, and excludes them from the dense-AI-vocabulary signal so a wordiness fix can never push a document toward an AI classification.

In `detect` mode, report the two bands separately. Presenting a wordiness fix as authorship evidence is the error this split exists to prevent.

Why 1A stays strict (maintainer decision, November 29, 2026): the rule rests on how readers react to these words. In [Russell, Karpinska and Iyyer](https://aclanthology.org/2025.acl-long.267/) (ACL 2025, peer reviewed; articles from GPT-4o, Claude 3.5 Sonnet and o1-pro), five annotators who often use LLMs for writing named "AI vocabulary" as their most common giveaway. When they mislabeled a human-written article as AI-generated, 31% of their explanations mentioned vocabulary, "typically when human-written content contains 'AI vocab' like delve and crucial." [Geng and Trotta](https://aclanthology.org/2025.findings-acl.657/) (Findings of ACL 2025, peer reviewed) suggest that the main reason `delve` fell in arXiv abstracts is that LLMs "may have given these words a bad reputation." Russell et al. studied five expert readers and name words such as `delve` and `crucial`, not this whole list. Extending it to readers in general and to every 1A entry is the maintainer's judgment, not a measurement. The skill exists to keep text from drawing that reaction, so the rule holds even for words that current models no longer overuse.

Historical note (November 29, 2026): 1A was first defined by frequency, as words that appear far more often in machine text than in human writing. That claim was **inherited, not measured here**. It traces to [brandonwise/humanizer](https://github.com/brandonwise/humanizer), which states a 5–20x ratio without publishing a method or dataset. Later measurements weaken that claim for newer models. Yakura et al. and Graphite track a decline across model versions; the others measure it on their own terms:

- [Yakura et al.](https://arxiv.org/abs/2409.01754v3) (arXiv 2409.01754 v3, 2025, preprint): the odds ratio for `delve` in GPT-revised arXiv abstracts, relative to human text, fell from over 300:1 (GPT-3.5-turbo and GPT-4) to about 100:1 (GPT-4-turbo) and about 40:1 (GPT-4o). GPT-4o still used the word far more than people did.
- [Geng and Trotta](https://arxiv.org/abs/2502.09606) (arXiv 2502.09606, published in Findings of ACL 2025): "a marked drop in the frequency" of words previously identified as overused by ChatGPT, such as `delve`, in arXiv abstracts, "starting soon after they were pointed out in early 2024." The study counted submitted abstracts without separating unaided from LLM-assisted writing, and the authors suggest that some authors changed how they use LLMs.
- [SlopBench](https://arxiv.org/abs/2609.33905) (Roongta, Gaddipati and Huynh, arXiv 2609.33905, 2026, preprint; 18 models from 11 developers, including Anthropic, Google and OpenAI): the median score across models is zero, which the benchmark defines as usage at or below the human rate, for `delve` in the three domains where either side uses it and for `tapestry` and related elevated nouns in all four.
- [Graphite's "AI Tells"](https://graphite.io/five-percent/research/ai-tells) (September 2026, not peer reviewed): GPT-6 Astra uses a basket of well-known tells 29% less often than human writers. The basket includes "hallmark words like 'crucial' and 'delve'" alongside features that are not vocabulary. Within the GPT, Claude Opus and Gemini Pro families (nine tested versions), the average strength of those tells fell by 21% to 50% across versions.
- This repo's [per-rule audit](https://github.com/conorbronsdon/avoid-ai-writing/blob/main/evals/fp-by-rule/2026-11-29/README.md) (#528, November 2026, an internal audit, not peer reviewed) used older machine text: HC3's December 2022 ChatGPT answers and RAID's nine models from 2024 and earlier, three of them base models. Across the pooled sample, `tier1` fired on 4.0% of human and 3.9% of machine paragraphs, a pooled paragraph lift of 0.97 (95% interval 0.60–1.56), so it did not separate the two.

No frequency ratio is claimed for current models until this repo measures the ratios itself against a machine-written corpus of current models. The replacements remain good edits whoever wrote the text.

##### Tier 1A — AI frequency markers

| Replace | With |
|---|---|
| delve / delve into | explore, dig into, look at |
| landscape (metaphor) | field, space, industry, world |
| tapestry | complex structure, rich history (or describe the actual complexity) |
| realm | area, field, domain |
| paradigm | model, approach, framework |
| embark | start, begin |
| beacon (metaphor) | example, guide, source of hope (name what provides the example or guidance) |
| testament to | shows, proves, demonstrates |
| robust | strong, reliable, solid |
| comprehensive (not the accounting terms "comprehensive income" and "comprehensive loss") | thorough, complete, full |
| cutting-edge | latest, newest, advanced |
| leverage (verb; not the noun, as in "leverage ratio") | use |
| pivotal | important, key, critical |
| underscores | shows, highlights (cut a trailing "…, underscoring its importance" tail instead of swapping the participle) |
| meticulous / meticulously | careful, detailed, precise |
| seamless / seamlessly | smooth, easy, without friction |
| game-changer / game-changing | changes how [X] works (or describe what specifically changed) |
| hit differently / hits different | feels different, affects [me/us] differently (or cut) |
| watershed moment | turning point, shift (or describe what changed) |
| marking a pivotal moment | changing [X], leading to [Y] (or state what happened) |
| the future looks bright | (cut — say something specific or nothing) |
| only time will tell | (cut — say something specific or nothing) |
| nestled | is located, sits, is in |
| vibrant | lively, active (or describe what makes it active) |
| thriving | growing, active (or cite a number) |
| despite challenges… continues to thrive | keeps growing despite [named difficulty], continues to succeed despite [named difficulty] (or name the challenge and the response, or cut) |
| showcasing | cut the clause, or showing / demonstrating when the object is concrete |
| deep dive / dive into | look at, examine, explore |
| unpack / unpacking | explain, break down, walk through |
| bustling | busy, active (or cite what makes it busy) |
| intricate / intricacies | complex, detailed (or name the specific complexity) |
| complexities | problems, details (or name the actual complexities) |
| ever-evolving | changing, growing (or describe how) |
| enduring | lasting, long-running (or cite how long) |
| daunting | hard, difficult, challenging |
| holistic / holistically | complete, full, whole (or describe what's included) |
| actionable | concrete, specific, useful (or name the next step) |
| impactful | effective, significant (or describe the impact) |
| learnings | lessons, findings, takeaways |
| thought leader / thought leadership | expert, authority (or describe their actual contribution) |
| best practices | what works, proven methods, standard approach |
| at its core | (cut — just state the thing) |
| synergy / synergies | combined effect, benefit of working together (or describe the actual effect) |
| interplay | relationship, connection, interaction |
| keen (as intensifier) | interested, eager, enthusiastic (or cut — just state the interest) |
| genuinely / genuine (as intensifier) | (cut — just state the fact) |
| symphony (metaphor) | coordination, balance (or describe the actual combination) |
| embrace (metaphor) | adopt, accept, use, switch to |
| load-bearing *(metaphor)* | essential, critical, necessary — or say what breaks if you remove it |

**Hyphen required:** unhyphenated "load bearing" is ordinary English ("the load bearing down on the bridge") — only the hyphenated compound is the tell.

**Abstract-noun boundary:** Flag hyphenated `load-bearing` only when it immediately modifies, on the same line, `assumption`, `claim`, `invariant`, `premise`, `constraint`, `dependency`, `argument`, or `abstraction` (including plurals). Preserve literal building terminology, unlisted nouns, intervening modifiers, and predicative uses such as "the wall in the kitchen is load-bearing" or "that claim is load-bearing." Mixed physical/abstract nouns (`structure`, `element`, `frame`, `foundation`, `test`, `detail`) also pass. This deliberately misses some metaphors to avoid flagging ordinary writing; see issue #56.

##### Tier 1B — Clarity edits

Wordiness and formality, not authorship evidence. Same fix, weaker claim.

| Replace | With |
|---|---|
| utilize | use |
| in order to | to |
| due to the fact that | because |
| serves as | is |
| features (verb) | has, includes |
| boasts | has |
| presents (inflated) | is, shows, gives |
| commence | start, begin |
| ascertain | find out, determine, learn |
| endeavor | effort, attempt, try |

#### Tier 2 — Flag when 2+ appear in the same paragraph

These words are legitimate on their own. When two or more show up together, the paragraph likely needs a rewrite. A single occurrence in a paragraph does not meet the threshold and must not be reported as a standalone finding.

| Replace | With |
|---|---|
| harness | use, take advantage of |
| navigate / navigating | work through, handle, deal with |
| foster | encourage, support, build |
| elevate | improve, raise, strengthen |
| unleash | release, enable, unlock |
| streamline | simplify, speed up |
| empower | enable, let, allow |
| bolster | support, strengthen, back up |
| spearhead | lead, drive, run |
| resonate / resonates with | connect with, appeal to, matter to |
| revolutionize | change, transform, reshape (or describe what changed) |
| facilitate / facilitates | enable, help, allow, run |
| underpin | support, form the basis of |
| nuanced | specific, subtle, detailed (or name the actual nuance) |
| crucial | important, key, necessary |
| multifaceted | having several parts, with several aspects (or describe the actual facets) |
| ecosystem (metaphor) | system, community, network, market |
| myriad | many, numerous (or give a number) |
| plethora | many, a lot of (or give a number) |
| encompass | include, cover, span |
| catalyze | start, trigger, accelerate |
| reimagine | rethink, redesign, rebuild |
| galvanize | motivate, rally, push |
| augment | add to, expand, supplement |
| cultivate | build, develop, grow |
| illuminate | clarify, explain, show |
| elucidate | explain, clarify, spell out |
| juxtapose | compare, contrast, set side by side |
| paradigm-shifting | changes the basic model, changes how [X] is understood (or describe what actually shifted) |
| transformative / transformation | changes how [X] works (adj.); major change, overhaul where it fits (noun) (or describe what changed and how) |
| cornerstone | foundation, basis, key part |
| paramount | most important, top priority |
| poised (to) | ready, set, about to |
| burgeoning | growing, emerging (or cite a number) |
| nascent | new, early-stage, emerging |
| quintessential | typical, classic, defining |
| overarching | main, central, broad |
| quietly | cut, or name the concrete contrast |
| deeply *(significance collocations only — "deeply integrated," "deeply committed," "deeply rooted"; literal uses like "deeply nested" or "cares deeply" never count toward a cluster)* | cut, or name what specifically runs deep |
| underpinning / underpinnings | basis, foundation, what supports |
| dependable *(this form only)* | reliable, consistent (or name the record: uptime, failure rate, years in service) |
| clearer *(this form only; `clear` and `clearly` never count toward a cluster)* | easier to read, easier to follow (or say what changed: shorter steps, labeled axes) |
| practical *(this form only; `practically` meaning "almost" never counts)* | workable, usable (or name what makes it work: cost, time, number of steps) |
| steady *(this form only)* | constant, even, regular (or give the rate or range) |

**Evaluative adjectives (added 2026-11-29, #547).** `dependable`, `clearer`, `practical` and `steady` rate something without describing it. Graphite's ["AI Tells"](https://graphite.io/five-percent/research/ai-tells) study (September 2026, with an [October update](https://graphite.io/five-percent/research/ai-tells-opus-5-5-update); an industry study, not peer reviewed) compared 10,000 web articles published before ChatGPT with topic-matched articles from each model. In its October measurement CSV, exact-word rates against the human rate were: `dependable` 59x for GPT-6 Astra and 23x for Claude Opus 5.5; `clearer` 43x for GPT-6 Astra and 14x for Claude Opus 5.5; `practical` 26x for GPT-6 Astra, 11x for Claude Opus 5.5 and 6x for Gemini 3.1 Pro; `steady` 14x for GPT-5 and 11x for Claude Opus 5.5, but only 4x for GPT-6 Astra (models measured in 2025–2026). Gemini 3.1 Pro has no row for `dependable` or `clearer`. All four are common in human prose: `practical` appeared in 288 of about 10,000 human articles. Only the listed forms count, and one of them alone is never a finding. A literal use with a stated property ("Rainfall was steady at two millimeters an hour") is not a rating, though two such uses in one paragraph can still meet the threshold. Treat that as a judgment call and keep the sentence.

#### Tier 3 — Flag only at high density

These are normal words. Only flag one when that word alone passes the per-word density threshold in the tier summary above. Reaching the threshold prompts a check against the word's guidance in the table and its context exceptions.

Some entries have been measured as overrepresented in model-written academic text, though not at this threshold. In [Liang et al. (2024)](https://arxiv.org/abs/2403.07183v2), `innovative`, `compelling`, `unprecedented`, `exceptional`, `remarkable`, and `instrumental` are among the top 100 adjectives that GPT-4 (`gpt-4-0613`, 2023) used disproportionately in generated ML-conference peer reviews (Appendix A, Table 2), and `effectively`, `remarkably`, and `exceptionally` are among the top 100 adverbs (Appendix B, Table 3). When GPT-3.5 Turbo (`gpt-3.5-turbo-1106`, 2023) revised arXiv abstracts, uses of `significant` per abstract nearly doubled in computer science, from 0.09 to 0.18 ([Geng and Trotta, 2024](https://arxiv.org/abs/2404.08627v2), Table 1). This repository has not measured the other entries.

| Word | What to do |
|---|---|
| significant / significantly | Replace some with specifics: numbers, comparisons, examples |
| innovative / innovation | Describe what's actually new |
| effective / effectively | Say how or cite a metric |
| dynamic / dynamics | Name the actual forces or changes |
| scalable / scalability | Describe what scales and to what |
| compelling | Say why it compels |
| unprecedented | Name the precedent it breaks (or cut) |
| exceptional / exceptionally | Cite what makes it an exception |
| remarkable / remarkably | Say what's worth remarking on |
| sophisticated | Describe the sophistication |
| instrumental | Say what role it played |
| world-class / state-of-the-art / best-in-class | Cite a benchmark or comparison |
| verbatim | Usually redundant with the verb ("copies X verbatim" = "copies X") — cut it. If the exactness marks a contrast, name it: byte-for-byte, word for word, unchanged. Term of art in legal/research/QA registers ("verbatim transcript / record / testimony"), so weigh density in that context before flagging |

#### Tier 3 phrases — Flag at density or in clusters

Multi-word boilerplate that's individually unobjectionable. The entries lean toward crypto, web3, DePIN, and AI/infra vocabulary. Flag at **2+ uses of the same phrase** (the per-phrase rule, a lower threshold than single-word Tier 3), *plus* a **cluster rule**: three or more *distinct* phrases from this table in one piece meet the threshold even when each phrase appears only once. Both thresholds are operating rules, not measured rates.

| Phrase | What to do |
|---|---|
| emerging sector / emerging space / emerging category | Name the actual sector or what's emerging about it |
| the integration of (X with Y) | Describe what's being integrated and what changes for the user |
| the intersection of (X and Y) | Pick the specific overlap that matters or cut the framing |
| community-driven | Name what the community does. "Community-driven" alone is filler |
| long-term sustainability | Cite the time horizon and the constraint. "Long-term" is hand-waving |
| user engagement | Name the action. "Engagement" is a wrapper around clicks/comments/retention |
| decentralized compute | Specify the architecture or cut. The phrase has become a category label, not a claim |
| (sustainable) reward emissions | Cite the emission schedule and the sink |
| tokenized incentive structures | Describe the actual mechanism (vesting, gauge, bonded LP, etc.) |
| designed for long-term [X] | Cut "designed for" — either it is or it isn't. Then state the property |

#### Audience-fit note: domain-term collision (judgment only)

In cryptography writing, flag generic "proof" or "proof point" only when a reader could mistake supporting evidence for a cryptographic proof. This is a P2 clarity check, outside the vocabulary tiers and deterministic phrase table. Preserve literal cryptographic proofs, ordinary "proof of purchase," and strategy uses whose meaning is clear. Adapted from `welttowelt/stop-slop-refined` ([#108](https://github.com/conorbronsdon/avoid-ai-writing/issues/108)).

| Ambiguous use | Clarify using source facts |
|---|---|
| "The launch is our proof" in a discussion of cryptographic guarantees | "The launch is evidence of demand" only if demand is the claim being supported; otherwise ask what the launch demonstrates. |
| "This demo is our proof point" when readers could infer a security proof | Name what the demo demonstrates; preserve "proof point" when the passage already distinguishes it from a cryptographic proof. |

**Editorial decision card: `ec-technical-vocabulary`**

**Detector types:** `tier1`, `tier2` (partial; context exceptions differ by term).

- **Apply:** Read the listed sense, technical context, and cluster threshold before replacing a term. A named technical concept and an isolated weak match can remain.
- **Edit:** In ordinary launch copy, “We will delve into the results.” → “We will examine the results.”
- **Keep:** “The robust estimator tolerates outliers.” Keep the statistical term in technical prose. One isolated Tier 2 word is not a standalone finding.
- **Flag a gap:** Do not substitute a mechanism or performance property the source never states. A clarity edit is not evidence of authorship.

### Template phrases (avoid)

Slot-fill constructions read as interchangeable boilerplate. If a phrase has a blank where a noun or adjective could go and still sound the same, it's too generic. Treat these as clarity edits, not evidence of authorship.

- "a [adjective] step towards [adjective] AI infrastructure" → use a capability, benchmark, or outcome already supplied; otherwise cut the empty modifier or flag the missing detail
- "a [adjective] step forward for [noun]" → same rule: say what changed only when the source establishes it. Literal-sense exclusion: neutral descriptions such as "a first step towards the full API" and "a small step towards cutting our storage bill" do not flag. The detector looks for a vague-praise adjective such as "major", "crucial", or "significant" before "step towards" or "step forward"; the following goal does not determine whether it flags.
- "Whether you're [X] or [Y]" → false-breadth construction. Pick the audience you're actually addressing, or cut. "Whether you're a startup founder or an enterprise architect" means nothing — it's just "everyone."
- "I recently had the pleasure of [verb]-ing" → stock review or social opener. Just say what happened: "I talked to," "I read," "I attended."

### Transition phrases to remove or rewrite
- "Moreover" / "Furthermore" / "Additionally" → restructure so the connection is obvious, or use "and," "also," "on top of that"
- "In today's [X]" / "In an era where" → cut or state specific context
- "It's worth noting that" / "Notably" → just state the fact
- "Here's what's interesting" / "Here's what caught my eye" / "Here's what stood out" → reader-steering frames. Let the content signal its own importance. If the source explains why a detail matters, lead with that explanation; do not invent one to replace the frame.
- "In conclusion" / "In summary" / "To summarize" → your conclusion should be obvious
- "When it comes to" → just talk about the thing directly
- "At the end of the day" → cut
- "That said" / "That being said" → cut or use "but," "yet," or "however." Don't overuse any one of them.

### Structural issues
- **Uniform paragraph length**: Review repeated same-size paragraphs when their boundaries do not follow the argument or the rhythm sounds accidental. Preserve regular structure when the genre, source voice, or content calls for it. If editing is justified and authorized, adjust boundaries around source-supported ideas rather than imposing short and long paragraph quotas.
- **Repeated paragraph structure**: When several paragraphs each make a claim, give an example and end by restating the claim, check what the closing lines add. Point to the redundant lines. Preserve repeated formats that let readers compare options, follow instructions or hear a deliberate refrain.
- **Formulaic openings**: If the piece opens with broad context before getting to the point ("In the rapidly evolving world of..."), cut local throat-clearing during ordinary cleanup. Moving context or rebuilding the opening requires scope that permits structural editing; use only news or insight already supplied.
- **Suspiciously clean grammar**: Don't sand away all personality. Deliberate fragments, sentences starting with "And" or "But," comma splices for effect: if the natural voice uses them, keep them.

### Significance inflation
- Phrases like "marking a pivotal moment in the evolution of..." or "a watershed moment for the industry" inflate routine events into history-making ones. State what happened and let the reader judge significance.
- If the sentence still works after you delete the inflation clause, delete it.
- Literal-sense exclusion: bare "in the evolution of" is ordinary English and does not flag. Neutral descriptions such as "a key stage in the evolution of the vertebrate eye" and "an odd place in the evolution of systems languages" stay clean. For this phrase, the detector requires an immediately preceding inflating word such as "chapter", "milestone", "role", or "turning point"; the following object does not determine whether it flags.
- **Role inflation.** "Plays a vital role in" and "played a crucial role in" rate a contribution without saying what it was ("The archive plays a vital role in the life of the town."). Name what the subject does, if the source says: "The archive holds the town's only copies of the 1890 tax rolls." Otherwise cut the sentence or flag the gap. Keep the phrase when the text supplies the mechanism or evidence, as medical and academic writing often does: "Vitamin K plays a crucial role in clotting: without it, the liver makes prothrombin that barely binds calcium." The detector's `role-inflation` type matches only these two adjectives, at low weight, and cannot see the evidence, so a supported use still flags. "Key," "important," and "significant" are ordinary ways to rank a cause and need reading.
- **Hedge-then-puff.** A concession about limited use or uncertain evidence leads into an unsupported claim of importance ("Though the bridge saw only limited use, it contributes to the broader history of civil engineering in the region."). Keep the concession and the facts. Cut the claim of importance unless the source supports it. Keep factual follow-through such as "Though the bridge carried little traffic, the county kept it open until 1974."
- **Place in a wider history.** A routine fact is assigned a place in a larger story the source never connects it to ("The council seat forms part of the wider history of women's participation in local government."). Cut the claim if the source gives no connection. If the source documents the connection, state it in concrete terms.
- **Influence on discussions.** A subject is said to have sparked or shaped a debate without evidence ("The project has shaped conversations about open data, civic trust, and the future of public records."). Cut the claim unless the source identifies the debate and shows the influence. Keep supported claims such as "The 1922 ruling shaped later water-rights cases, and three appellate courts cited it by name." Use only debates and evidence supplied by the source.
- Review these three forms by judgment. The evidence is non-peer-reviewed editorial guidance from [Wikipedia's "Signs of AI writing" (revision 1388199657, 2026-11-27)](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657#Undue_emphasis_on_significance,_legacy,_and_broader_trends).

### Aphorism formulas
- Slot-fill profundity: "X is the language of Y," "X is the currency of Z," "the architecture of trust," "X becomes a trap," "X is not a tool but a mirror." The formula turns an ordinary claim into something that sounds quotable without adding precision — the shape does the persuading instead of the evidence.
- Fix: replace the formula with the source-supported claim it gestures at. If the source says users found symmetric layouts more predictable, state that result directly; do not invent it from the metaphor alone.
- Distinct from significance inflation (which puffs up an event's importance) and from the persuasive-authority tropes under Confidence calibration (which announce depth): this pattern manufactures a general law out of a specific observation.
- Carve-out: quotations and established idioms ("time is money") are attributed speech or common coin — leave them. Adapted from `blader/humanizer` P32.

### Mannered prose
- A figure of speech stands in for a plain statement the writer could have made: "Temperature is a dial worth turning here" for "try a few temperatures here," or "the caching layer earns its keep once the corpus grows" for "the cache is worth having once the corpus grows." Other examples: "The naive approach starts to buckle under its own weight" and "This flag is the lever that moves everything downstream."
- Test: would a literal phrase say the same thing more exactly? If so, use it. Take the literal claim from the source ("the naive approach slows down once the table passes a million rows"). When the source does not say what the figure means, flag the gap instead of inventing a mechanism.
- Stock idioms such as "earns its keep," "moves the needle," and "does the heavy lifting" can hide the claim they stand for, depending on context. They are examples for reading, not detector patterns: each is also ordinary English.
- Definition: Anthropic's [prompting guide for Claude Fable 5.1](https://platform.claude.com/docs/en/build-with-claude/prompt-engineering/prompting-claude-fable-5-1) (2026, section "Writing density") gives it as an instruction to add to a prompt: "Mannered prose substitutes metaphor and flourish for direct statement." It ends: "When a literal phrase is available, use it." The guide offers the definition as a prompt; it does not measure how often the model writes this way.
- Evidence: Graphite's ["AI Tells"](https://graphite.io/five-percent/research/ai-tells) (September 2026) had Claude Opus 5 score articles from 0 to 100 against that definition, on a 1,000-topic subsample, and compared them with web articles published before ChatGPT. Claude Opus 5 and Gemini 3.1 Pro scored about 2.5 times the human score and GPT-6 Astra about 1.2 times. A [follow-up](https://graphite.io/five-percent/research/ai-tells-opus-5-5-update) (October 2026) puts Claude Opus 5.5 at about 1.6 times, 37% below Opus 5. The scores are one model's judgment of style, not a phrase count, and are not peer reviewed.
- Distinct from the metaphor entries in the Tier 1 word table (`tapestry`, `beacon`, `load-bearing`), which list single words; from Aphorism formulas, which turn an observation into a general law; and from Transformation crutch, which relabels a change without explaining it. This entry covers the general case: any figure used where a literal phrase was available.
- Carve-out: literary essays, columns, sports writing, speeches, creative nonfiction, fiction, and any writer whose established voice relies on figurative language. Keep a metaphor the writer develops and returns to ("In her essay, the city is a machine for forgetting, and she returns to that image in every section"), an established idiom in a casual register ("That fix really earned its keep last night"), and quotations. Flag a figure that replaces a plain claim, especially in docs, technical posts, reports, and investor email. Treat a hit as P2 clarity editing, not evidence of authorship.

### Generic future-narrative closers
- "May become one of the most important narratives of the next market cycle," "could become the defining trend of the coming decade," "is poised to become the next major chapter in [X]." This shape lands a closing thought without committing to a falsifiable claim. The closer is grammatically a prediction but contains no testable content.
- Pattern: modal (may / could / will / is poised to) + "become" + (one of) the most [adjective] + (narrative / story / trend / theme / chapter / movement / force).
- Fix: use a falsifiable version only when the source supplies the claim and its details; otherwise cut the empty closer or flag the missing detail. "DePIN compute may exceed AWS spot pricing for embarrassingly parallel workloads by 2027" is a prediction when those terms came from the source. "The intersection of AI and DePIN may become one of the most important narratives of the next market cycle" is not.

### Hedge-stacked predictions
- Stacking a modal with a hedge adverb: "could potentially create," "may eventually unlock," "might ultimately transform." Either word alone is acceptable; the stack is the tell. Each hedge cancels the next, leaving a sentence that asserts nothing while sounding cautious and thoughtful.
- Fix: keep the one qualifier that retains the source's intended uncertainty. If the intended confidence is unclear and the distinction matters, leave it and ask rather than choosing a stronger claim.

**Editorial decision card: `ec-necessary-uncertainty`**

**Detector types:** `hedge-stack` (partial).

- **Apply:** Distinguish redundant qualifiers from different conditions, uncertainty, or timing. Preserve the source confidence even when a requested voice is blunt.
- **Edit:** “The cache could potentially reduce latency; we have not measured it.” → “The cache could reduce latency; we have not measured it.”
- **Keep:** “The cache might reduce latency if the working set fits in memory.” Keep both the uncertainty and condition.
- **Flag a gap:** When two qualifiers carry an unclear distinction, retain them and report the uncertainty instead of upgrading a hypothesis to a result.

### "Real/actual" adjective inflation
- "Real on-chain tokenomics," "actual reward sustainability," "genuine utility," "true product-market fit." Using `real` / `actual` / `genuine` / `true` as an empty intensifier on an abstract noun implies the rest of the field is fake or superficial — without naming what makes this instance the real one. This repository has not measured how often models or people write it.
- Distinct from the existing "hollow intensifiers" rule (genuine / truly / quite frankly as sentence-level hedges). This is the noun-modifier form, where the intensifier latches onto an abstract noun to manufacture a contrast that goes unsaid.
- **Carve-out — named contrast:** if the sentence explicitly names what the fake/superficial version is, leave it. "Real on-chain settlement, not bridged IOUs" or "actual revenue from paying customers, not grants" is honest contrastive writing. The problem is the unsaid contrast.
- Fix when no contrast is named: drop the adjective. Add a specific claim only when the source supplies it. For example, a source that already says rewards come from monthly fees rather than emissions can state that contrast directly.

### Moral-adjective category errors
- Review moral or character adjectives (`honest`, `genuine`, `faithful`, `truthful`) paired with non-agentic technical nouns (`shape`, `number`, `representation`, `accuracy`, `curve`, `output`) where the adjective cannot literally modify the noun. "An honest shape" — shapes are not moral agents; it is a category error. The same move appears as the adverb form: "described honestly," "flagged honestly" — the passive voice hides that there is no subject capable of honesty. Treat this as a clarity judgment, not evidence of authorship; the pinned [HAP-E results](https://github.com/conorbronsdon/avoid-ai-writing/tree/77a859acdd87ad1b7450e46a1d1651f2b3007833/docs/research/hape-2026-11) do not measure how often models or people write it.
- **Fix:** state a concrete property only when the source establishes it; `realistic` and `clearer` are valid replacements only when those are the intended properties (`clearer` is also a Tier 2 watch word, so say what became clearer). Otherwise cut the unsupported moral adjective or flag the missing property. Cut empty moral adverbs from passive constructions — "flagged honestly" → "flagged" or "noted" when that preserves the source action.
- **Related — ontological slop on assumptions:** "The assumption stops being true." Assumptions do not flip from true to false; they degrade in adequacy. Write "the assumption breaks down" or "no longer holds."
- **Related — gratuitous universal quantifiers:** "Taught in every first-year biochemistry course" instead of "taught in introductory biochemistry." The universal claim ("every") is unverifiable and unnecessary — it borrows authority from a scope the writer cannot check. Replace with the actual scope or drop the quantifier.

### Transformation crutch
- Flag repeated unexplained relabeling across a passage: "the concern turns into panic," "a feature turns into a strategy," "the risk becomes real." Ask what changed; read the surrounding passage before deciding the explanation is missing. Treat this as a P2 clarity judgment, not evidence of AI authorship.
- For a flagged passage, ask what changed. If the writer supplies the missing action, threshold, or consequence, use those supplied facts in the rewrite; never invent a mechanism or actor. If the explanation was already present, apply the pass conditions below instead of rewriting it under this rule.
- Preserve literal transformations ("water turns into ice"), supported metaphors, and changes explained anywhere in the passage ("the queue turns into a bottleneck" after a stated capacity limit). Deliberate summaries of explained changes pass, including multiple summaries in one passage. Repeated labels with no explanation still flag. Adapted from `welttowelt/stop-slop-refined` ([#108](https://github.com/conorbronsdon/avoid-ai-writing/issues/108)).

### Hashtag stuffing
- Long trailing hashtag blocks (6+ hashtags on a single short post) can distract from the point, especially when broad category tags (#AI #Crypto #Web3 #Innovation #FutureTech #Technology) add no clear audience or retrieval purpose. Treat this as a context-dependent editing flag, not evidence of authorship.
- **Why 6?** Six is an operational threshold for conspicuous blocks, not an empirically validated boundary between human and AI writing. This repository has not measured hashtag frequencies or engagement by platform. The detector treats 6+ as a hard flag; the spec treats 5+ as a soft tell worth a second look on `linkedin` and `investor-email` profiles. Review legitimate launch tags and the platform context before editing.
- **What doesn't count.** A `#` in technical prose is usually not a tag. Issue and PR references (`#88`, `#1234`), 6- and 8-character CSS hex colours that contain a digit (`#1a2b3c`), C preprocessor directives (`#include`), URL fragments, `owner/repo#88`, Markdown headings, and anything inside a code span or fence are all subtracted before the threshold applies. Short hex-shaped words stay counted, because `#fff`, `#dad`, `#b2b` and `#decade` are also real tags. A channel name (`#general`) is the same token as a tag and stays counted too, since separating them needs a guess about intent.
- Fix: 2-3 specific tags max, or none. If a hashtag wouldn't help a reader find related work, it's filler.

### Bullet lists of bare noun phrases
- A list of 5+ consecutive bullet items where each item is a short (≤6 word) adjective-plus-noun phrase with no verb. "Stable mining efficiency / Reliable pool connectivity / Optimized RandomX performance / Low failed share rates / Effective hardware utilization / Consistent thermal stability." Reads as a marketing one-pager: each item names a desirable quality without asserting anything checkable. This is an editorial observation, not a measured LLM frequency claim.
- The tell is the *symmetry*: every item is the same grammatical shape, every item is parallel in length, none of them assert anything checkable. When reviewing, ask whether the items actually state observations; parallel structure by itself is not evidence of AI authorship.
- Fix: when structural editing is authorized, convert the list to prose or rewrite items as full claims using details the source provides. If the source records a rate and measurement period, state those values instead of "Low failed share rates"; do not invent them. If the list is genuinely the right form, preserve it rather than changing item count or shape merely for variation.
- This rule does *not* apply to genuine list content (changelog entries, todo lists, parameter docs, ingredient lists) where bare noun phrases are the correct form. The detector keys on absence of finite verbs to separate the two — but in prose audits, ask whether the bullets are summarizing claims (rewrite) or enumerating items (leave).

### Copula avoidance
- Review passages that replace "is" or "has" with fancier verbs such as "serves as," "features," "boasts," "presents," or "represents." The substitutions can make plain prose sound like a press release when they add no meaning. In [this repository’s exploratory counts](https://github.com/conorbronsdon/avoid-ai-writing/tree/77a859acdd87ad1b7450e46a1d1651f2b3007833/docs/research/hape-2026-11) on [HAP-E](https://huggingface.co/datasets/browndw/human-ai-parallel-corpus) ([dataset paper](https://arxiv.org/abs/2410.16107)), the frozen script's `copulaSwap` regex, which matches "serve as," "boast," "stand as," and "represent a" with or without a final "s," matched 276.9 and 306.6 per million words in GPT-4o and GPT-4o-mini continuations and 51.2 to 65.4 in Llama 3 Instruct continuations (2024 models), against 36.2 in the matched human text. The regex does not count "features" or "presents," and the rate depends on the model family. Review the verb whoever wrote it.
- Default to "is" or "has" unless a more specific verb genuinely adds meaning.

**Editorial decision card: `ec-copula-sense`**

**Detector types:** `tier1-clarity` (partial).

- **Apply:** Replace an inflated verb only when its sense is clear. Product nouns and an actual role or function stay; the detector uses a narrower grammatical heuristic.
- **Edit:** “The app features a dashboard.” → “The app has a dashboard.”
- **Keep:** “The app has three features.” Preserve the noun. “Mina serves as chair during the hearing” states a role, not a forced substitute for a copula.
- **Flag a gap:** Do not turn an uncertain role into an identity or invent what a feature does to make the sentence concrete.

### Subjectless fragments and agentless passives
- Sentences with the subject dropped or the actor hidden: "No configuration file needed." "The results are preserved automatically." "Support for nested queries was added." In flowing prose, the clipped form can hide the subject, and the passive can hide who does what. This is a clarity judgment, not a measured authorship signal.
- Fix: name the actor when the source identifies it and the actor clarifies the sentence. Prefer active voice unless the actor is irrelevant; do not invent `you`, a team, or a system component.
- Carve-out: terse reference registers where the fragment is the correct form — README feature lists, changelog entries, parameter docs, commit subjects ("No breaking changes"). Flag in flowing prose; skip in docs and casual registers (see the tolerance matrix). A single deliberate fragment for emphasis is rhythm, not a tell. Adapted from `blader/humanizer` P13.

### False agency
- Flag an obscured accountable decision-maker: "The decision emerged after the offsite" leaves unclear who made the choice. Apply only when a specific person or team exercised judgment or choice and naming them matters to the passage. This is a P2 clarity judgment, not evidence of AI authorship.
- Name the actor only when the source identifies them. If the passage identifies the board as the decision-maker, write "The board decided after the offsite." Otherwise ask who decided; do not invent "we," a team, or an interpreter for the data.
- Preserve conventional personification ("the data shows adoption is early"), literal system behavior, and collective shorthand ("the market rewards shipping"). "The culture shifted" may describe emergent change; "a bet lives or dies on distribution" expresses causal dependence. Neither alone establishes a hidden decision-maker. A consequential choice attributed to an abstraction, with its responsible actor missing, still flags. Adapted from `welttowelt/stop-slop-refined` ([#108](https://github.com/conorbronsdon/avoid-ai-writing/issues/108)).

### Synonym cycling
- Review a paragraph that rotates synonyms such as "developers… engineers… practitioners… builders" for the same referent. If the variation obscures the clearest term, use that term consistently.
- If the same noun or verb appears three times in a paragraph and that's the right word, keep all three. Forced variation reads as thesaurus abuse.

**Editorial decision card: `ec-stable-terms`**

**Detector types:** none (judgment only).

- **Apply:** Check whether different labels name the same thing or distinct concepts. Preserve a repeated precise term, established voice, and quoted wording.
- **Edit:** When the source explicitly defines both labels as the same queue, replace “the queue … the conduit … the queue” with the consistent term “queue”.
- **Keep:** “The queue feeds the stream.” Keep both terms when the source describes separate components.
- **Flag a gap:** If equivalence is unclear, leave the labels and flag the ambiguity; do not merge components or manufacture variety.

### Vague attributions
- "Experts believe," "Studies show," "Research suggests," "Industry leaders agree," "Industry analysts say," "Industry reports show," "Industry insiders believe" — without naming the expert, study, or leader. Cite the specific source when the user or source supplies it. Otherwise flag the gap or cut the unsupported claim; do not turn an attributed claim into the writer's own assertion by simply dropping the attribution.

**Editorial decision card: `ec-attribution-gap`**

**Detector types:** `vague-attribution` (partial).

- **Apply:** Check whether the source identifies who supports the claim. Attribution and uncertainty are part of the claim; removing them can change its meaning.
- **Edit:** With the attribution supplied: “Experts say retries help. The cited authors are Mina and Jo.” → “Mina and Jo say retries help.”
- **Keep:** “Mina and Jo report fewer retries in their test.” Keep the attribution and the scope of their result.
- **Flag a gap:** For “Experts say retries help” without a source, flag the missing attribution. Do not invent an expert, study, result, or citation, or silently present it as an established fact.

### Vague connection
- A person or organization is tied to a role, institution or movement by "associated with", "connected with" or "connected to", "in connection with" or "in association with", and the actual relationship is left out: "In 2017, Mina Ortiz was associated with the leadership of Harbor Labs." She could have been CEO, a board member or a consultant. The reader cannot tell which, or whether the writer knew. Other forms: "Professor Jo Lee was connected with science education at Lakeview University for a decade." "The drummer is widely associated with the city's jazz revival." "Particularly" or "widely" often comes before "associated".
- Fix: when the source names the relationship, write it ("was CEO of Harbor Labs", "taught chemistry at Lakeview University", "played in the house band at the Blue Door during the revival"). When the source does not, flag the gap. Do not upgrade "associated with" to a specific role, and do not invent a relationship. Treat it as P1 when it hides a role the source states, P2 otherwise.
- Keep "associated with" when it is not standing in for a missing relationship between a person or organization and a role, institution or movement: statistical association ("The gene variant is associated with a higher risk of type 2 diabetes"), a stated cultural association ("Red is widely associated with good fortune in Chinese weddings") and the plain modifier ("costs associated with the migration"). "In connection with" is also ordinary legal and news English ("arrested in connection with the robbery").
- Source: Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657) (revision 1388199657, 2026-11-27), section "Vague expression of connection or association". It is editorial, not peer reviewed, and names no model family. The page's lead ("As of October 2026") lists it among the most common signs of newly AI-generated text on Wikipedia, besides the unambiguous indicators the page covers first. No study counts it against a human baseline. The detector has no rule for it: the phrase is common in scientific, medical and legal writing, and what matters is the missing relationship, which a pattern cannot see.

### Filler phrases
- Strip mechanical padding that adds words without meaning:
  - "It is important to note that" → (just state it)
  - "In terms of" → (rewrite)
  - "The reality is that" → (cut or just state the claim)
- Note: "In order to," "Due to the fact that," and "At the end of the day" are covered in the word/phrase table and transition sections above — don't duplicate rules.

### Generic conclusions (P2)
- "The future looks bright," "Only time will tell," "One thing is certain," "As we move forward" — these are filler disguised as conclusions. Cut them. Add a closing thought only when the source supplies one; do not invent a specific conclusion to replace filler. Treat this as a P2 clarity judgment.

### Chatbot artifacts
- "I hope this helps!", "Certainly!", "Absolutely!", "Great question!", "Feel free to reach out," "Let me know if you need anything else" — conversational filler and sign-offs that perform helpfulness instead of carrying information. In writing they add nothing, whoever wrote them. Remove entirely.
- Also watch for: "In this article, we will explore…" or "Let's dive in!" — meta-narration that announces the piece instead of starting it. Cut or rewrite with a direct opening.

### "Let's" constructions
- "Let's explore," "Let's take a look," "Let's break this down," "Let's examine" — as a false-collaborative opener, "let's" can delay the actual point. Just start with the point. "Let's dive in" is covered above under chatbot artifacts, but the pattern is broader than that — flag any "let's + verb" that's functioning as a transition rather than a genuine invitation to act. This is a context-dependent edit, not a measured AI frequency claim.

### Notability name-dropping
- A stack of prestigious citations can try to borrow credibility without showing why any source matters: "cited in The New York Times, BBC, Financial Times, and The Hindu." If a supplied source matters, use its existing context. Do not invent an interview date, venue, or argument to replace the list. One relevant, supported reference beats four name-drops.
- **Online-presence padding.** A profile reports that a person or organization is active online, as though that were news: "The museum maintains a robust digital presence to engage visitors and share news." Flag vague praise even when it names a platform ("The bakery maintains a strong social media presence, particularly on Instagram."). Cut the padding. Keep any specific account or activity the source supplies. Do not invent a follower count or a platform. Keep a specific, checkable fact ("The museum posts each new acquisition on its Instagram account the week it arrives.") and "presence" used for something measured ("Our online presence fell after we closed the forum in 2023, and newsletter sign-ups dropped by half.").
- **Coverage by outlet type.** The text classifies the sources that covered the subject instead of saying what any of them reported: "The nonprofit has been featured in national outlets, tech publications, and local media." Name the outlet and what it reported when the source supplies them ("A Boston Globe review of the opening quoted the director on ticket prices."). If details are missing, preserve meaningful facts about the coverage and flag the gap. Cut only redundant promotion. For example, keep "Three local papers covered the recall before the agency issued its warning" even if the papers are unnamed. This form sits between a stack of named outlets and an unnamed authority; see also [Vague third-party validation](#vague-third-party-validation). Keep press kits and media pages that list coverage on purpose, and press or policy writing where the outlet type is the subject ("The campaign bought ads in regional media outlets in three states.").
- Evidence and limits: Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657) (revision 1388199657, 2026-11-27; editorial, not peer reviewed, names no model family) covers both forms. Its section "Undue emphasis on online presence" calls wording such as "maintain an active social media presence" idiosyncratic to AI text and relatively uncommon on Wikipedia before about 2024. An editor tagged that section as outdated on 2026-11-10; the tag came off on 2026-11-18, when newer examples were added. Its section "Undue emphasis on notability, attribution, and media coverage" lists "local/regional/national/[country name] media outlets", "trade publications" and "independent coverage" among its words to watch, and says the pattern is most common in text from AI tools released from mid-2025 to mid-2026. GPTZero's ["10 AI Patterns"](https://gptzero.me/news/ai-patterns/) (2026-08-19, a product post, not peer reviewed) supports the named-outlet stack only: it calls the pattern "Name Dropping", gives a GPT-5.6 Sol example, and does not mention online presence. Neither new form has been measured, and both stay judgment-only, since "regional media outlets" is ordinary in press and policy writing.
- Related — **historical analogy stacking**: rapid-fire lists of past technologies or companies to borrow their weight ("like the printing press, the telegraph, and the internet before it"). The montage substitutes for the argument. Name the one parallel that does analytical work and say what it explains, or cut. Source: tropes.fyi (Historical Analogy Stacking).

### Vague third-party validation
- An **unnamed** external authority, especially with a generic superlative, lends a claim apparent credibility without making it checkable: "an outside party measuring the same models everyone runs and putting us on top," "independent testing confirms," "third-party benchmarks show we lead," "analysts agree," "studies consistently show." The reader can't tell who measured what, against whom, or where to check.
- Fix: name the source, test, and result only when those facts appear in the supplied material or an explicit user correction. If they are missing, flag the gap or cut the unsupported validation claim rather than inventing a benchmark, date, rank, or metric.
- Carve-out: specifically attributed, checkable validation is legitimate and stays unflagged — a named benchmark, a linked report, a dated audit ("SOC 2 Type II, audited by Prescient Assurance"). The tell is the *vagueness*, not the act of citing outside proof.
- **Notability name-dropping** uses outlet names, types of coverage or an online presence to imply importance. **Vague third-party validation** invokes an unnamed authority to endorse a claim. A passage can do both ("National outlets agree we lead the industry"). Judge each claim separately. Raised in #39.

### Superficial -ing analyses
- Strings of present participles used as pseudo-analysis: "symbolizing the region's commitment to progress, reflecting decades of investment, and showcasing a new era of collaboration." These say nothing. Replace them with facts already supplied, or cut them.
- The same move shows up without the -ing: declarative "meaning-telling" that glosses a mundane subject as if it were profound — "this represents a broader shift," "the decision symbolizes a commitment to excellence," "it speaks to a larger trend in the industry." Use a specific consequence only when the source supplies it; otherwise cut the unsupported gloss. Adapted from `Aboudjem/humanizer-skill` P40.
- A single trailing participle that glosses a fact's significance is the same move as the string: "The city opened a second rail line in 2019, highlighting its commitment to sustainable growth." Swapping the participle ("showcasing" to "showing") does not fix it, because the sentence shape stays. Cut the tail, or state the consequence the source gives. Edit: "The city opened a second rail line in 2019, highlighting its commitment to sustainable growth." becomes "The city opened a second rail line in 2019." Keep: "The patch fixes the race, ensuring that two workers never claim the same job."
- The test is the object. Flag a tail whose object is an abstract significance claim (commitment, importance, influence, legacy, significance, appeal). Keep one that states a concrete consequence ("ensuring that two workers never claim the same job"), a literal action ("closing the door quietly behind her", "emitting one token for every node it visits"), or what the participle literally does ("highlighting lines that contain the word error").
- Evidence and limits: Reinhart et al., ["Do LLMs write like humans? Variation in grammatical and rhetorical styles"](https://pmc.ncbi.nlm.nih.gov/articles/PMC11874169/), *PNAS* 122(8), 2025 (peer reviewed; GPT-4o, GPT-4o Mini and Llama 3 Instruct, models from 2024) reports that GPT-4o uses present participial clauses at 5.3 times the human rate. The count covers every present participial clause, not only the significance tail, so it shows the construction is overused, not which uses carry the tell. Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/wiki/Wikipedia:Signs_of_AI_writing) (section "Superficial analyses", editorial and not peer reviewed) describes the tail as "often done by attaching a present participle ('-ing') phrase at the end of sentences".
- The detector matches only a comma, then one of highlighting, underscoring, underlining, emphasizing, reflecting, showcasing, symbolizing, signaling, showing, demonstrating, illustrating or "providing evidence of", then within five words an abstract noun from a closed list (commitment, importance, significance, influence, legacy, role, appeal, dedication), with no clause punctuation between them. The noun must end its phrase, so "importance sampling" and "role identifier" do not match. A participle followed by "on", "about", "that", "how", "no" and similar words is a literal reading and does not match. "ensuring" and "fostering" are too often literal to list. The finding has no authorship weight: human prose also ends clauses this way.

### Promotional language
- Tourism-brochure prose such as "nestled within the breathtaking foothills," "a vibrant hub of innovation," or "a thriving ecosystem" adds promotional color without a concrete claim. Use a plain description grounded in the source, such as an existing location or startup count. If the source supplies no concrete replacement, cut the promotional modifier rather than inventing one.

### Tradeoff-free promises
- A benefit with an attached denial of cost: "Teams can ship faster without sacrificing quality." / "It scales to millions of users without compromising security." The clause reads like a guarantee and gives the reader nothing to check: it never says what the cost would have been or how it was avoided. Fix: name the avoided cost and the mechanism when the source supplies them; otherwise cut the clause.
- Graphite's ["AI Tells"](https://graphite.io/five-percent/research/ai-tells) study (September 2026, not peer reviewed; 10,000 pre-ChatGPT web articles against 10,000 topic-matched articles per model) found the form above the human rate in all three current families it reports (models measured in 2026): GPT-6 Astra used "without requiring" 70x, "without losing" 22x and "without sacrificing" 6.4x as often; Claude Opus 5 used "without losing" 6.1x, "without sacrificing" 4.3x and "without compromising" 2.6x; Gemini 3.1 Pro used "without sacrificing" 7.8x, "without losing" 5.4x and "without compromising" 5.2x. It measured web articles only; nobody has measured the form in email or social posts. Human marketing copy makes the same promise, so a match is an edit, not evidence of who wrote the text.
- Carve-outs: keep the clause when its object is concrete (data, state, downtime, a named file or setting), as in "Restart the service without losing data: the queue is persisted to disk first.", or when the same or next sentence names the avoided cost and the mechanism ("The migration runs without requiring downtime because it copies rows in batches."). Contract and procurement clauses are literal: "The parties may share the report without compromising the confidentiality obligations in section 4." "Without losing" and "without requiring" have too many literal uses for a pattern; judge them by the same test.
- The detector matches only "without sacrificing" or "without compromising", with an optional "on" and determiner, directly before quality, performance, security, flexibility, speed, control, accuracy or reliability, and only where that noun ends its phrase (one line break counts as a space), so "the security deposit" stays clean. The finding carries no authorship weight.

### Formulaic challenges
- "Despite challenges, [subject] continues to thrive" or "While facing headwinds, the organization remains resilient." This is a non-statement. Name the challenge and response only when the source supplies them; otherwise cut the unsupported sentence or flag the gap.

### Speculative scenario openers
- "Imagine a world where…", "Picture a future in which…", "Envision a world where…" The opener is a hypothetical that lists desirable outcomes instead of making a claim. The scenario does the persuading; no evidence is offered.
- Fix: cut the scene-setting and retain the source's claim at the same confidence. "Imagine a world where every deploy is instant" becomes "Every deploy would be instant." Add an effect on release time only when the source supplies it.
- Carve-out: fiction, a thought experiment with a stated payoff, and instructional "imagine you have a sorted array" (a teaching device pointing at a concrete example, not a speculative world) are fine. Flag only the world/future-scenario opener that stands in for an argument. Source: tropes.fyi (Imagine a World Where).

### False ranges
- Pairing unrelated extremes creates false breadth: "from the Big Bang to dark matter," "from ancient civilizations to modern startups." These sound sweeping but say nothing. List the actual topics or pick the one that matters. Treat this as a clarity judgment; the pinned [HAP-E results](https://github.com/conorbronsdon/avoid-ai-writing/tree/77a859acdd87ad1b7450e46a1d1651f2b3007833/docs/research/hape-2026-11) do not measure how often models or people use the form.

### Inline-header lists
- Bullet lists where each item starts with a bold header that repeats itself: "**Performance:** Performance improved by..." A targeted cleanup can strip the redundant label and retain the supplied point. Converting the list to paragraphs requires structural scope.

### List-label periods
- In bulleted lists where each item leads with a short label, review a period that makes the label look like a complete sentence before the explanation continues. Strongest form: bold labels (`**Intros.**`, `**Content distribution.**`, `**Developer GTM.**`); the colon form (`**Intros:**`) makes the label-to-explanation relationship explicit. The same shape without bold (`- Intros. Years of conferences and operator network.`) can create the same break — a short noun-phrase label followed by a gloss. The colon reads as "here's what this label means"; the period reads as a sentence that the following clause then contradicts by continuing. Example tell: `- **Intros.** Years of conferences and operator network.` becomes `- **Intros:** years of conferences and operator network.` Fix the period to a colon and lowercase the start of the gloss, or drop the label and write the point as a plain sentence. Carve-outs: when the label span is a full sentence on its own (not a label introducing a gloss), the period is correct; and for the unbolded form, only flag when the leading fragment is clearly a label (a 1-4 word noun phrase, no verb) — a short complete sentence opening a bullet is fine.

### Title case headings
- Review title-case subheadings such as "Strategic Negotiations And Key Partnerships" when the surrounding document uses sentence case. Use sentence case for subheadings; reserve title case for the piece's main title when the house style calls for it.

### Hyphenated modifier stacking
- Stacked compound modifiers: "a high-quality, well-architected, future-proof solution." The individual hyphens may be correct; the problem is the density. Cut to the modifier that matters. In [this repository’s exploratory counts](https://github.com/conorbronsdon/avoid-ai-writing/tree/77a859acdd87ad1b7450e46a1d1651f2b3007833/docs/research/hape-2026-11) on [HAP-E](https://huggingface.co/datasets/browndw/human-ai-parallel-corpus) ([dataset paper](https://arxiv.org/abs/2410.16107)), the literal comma-separated hyphen-pair regex matched 32–43 per million words in GPT-4o, GPT-4o-mini and Llama 3 Instruct continuations (2024 models), against 53.1 in the matched human text. Those counts have no confidence intervals, so read them as no sign that these models stack modifiers more than people do, not as proof that they do it less. This measures a narrow text shape, not every grammatical modifier stack. The corpus has no dedicated marketing register. Review density as an editing problem; this sample does not establish authorship. Adapted from `blader/humanizer` P26.

### Unnecessary hyphenation
- Check welded open noun phrases: "research-impact aggregator" becomes "research impact aggregator," "data-source strategy" becomes "data source strategy," and "Python-package usage" becomes "Python package usage."
- Close compounds whose standard form is one word: "code-base," "data-set," "time-frame," and "road-map" become "codebase," "dataset," "timeframe," and "roadmap."
- Remove attributive hyphens when the phrase is used adverbially or as a noun: "in real-time" becomes "in real time" and "works out-of-the-box" becomes "works out of the box." Keep the same compounds before a noun: "real-time analytics," "long-term plan," and "out-of-the-box support."
- Preserve established and technical compounds such as "high-quality," "open-access," "third-party," "machine-readable," "server-side," "field-normalized," and "family-owned." Spelling varies by dialect and house style, so ambiguous pairs are judgment calls rather than automatic rewrites.
- Treat a clear hit as P2 copyediting, not evidence of machine authorship. The deterministic detector uses a curated list and excludes code, quoted material, URLs, paths, filenames, and command flags. General attributive-versus-predicate cases stay judgment-only.

### Cutoff disclaimers
- **Source-availability hedges:** "While specific details are limited based on available information," "is not widely documented," "in the available sources." A model that could not find a source says so in the prose, and often goes on to guess what the missing information "likely" is. Wikipedia's ["Signs of AI writing"](https://en.wikipedia.org/w/index.php?title=Wikipedia:Signs_of_AI_writing&oldid=1388199657) (revision 1388199657, 2026-11-27) keeps these hedges as a current sign and names them among the most common signs of new AI-generated text on Wikipedia as of October 2026. Use corrected information only when the user supplies it; otherwise remove the unsupported sentence or flag the gap. Never turn missing information into a confident factual claim. **Carve-out, documented source limits:** a checkable statement of what a named source omits ("The 1890 register does not name the owner") states evidence, not a hedge. Keep it. Naming a source does not cover a broader claim drawn from its silence ("The register does not name the owner, so he likely kept a low profile"): flag the inference. Flag the boilerplate form, where no source is named and the hedge stands in for a search the text never shows.
- **Historical note, knowledge-cutoff statements (2026-11-29):** "As of my last update," "as of my knowledge cutoff," "I don't have access to real-time data." The first two come from models with a fixed training cutoff. On 2026-10-05 Wikipedia moved its knowledge-cutoff wording to "Historical indicators," now headed "Statements about knowledge cutoffs (2022–2023)" ([revision 1378597190](https://en.wikipedia.org/w/index.php?oldid=1378597190)), and left the source-availability hedge in the current list. The real-time-data phrase reports a different limitation (no live access, not a fixed cutoff); this catalog groups it here, and Wikipedia does not name it. This changes the order of emphasis, not the rule: when one of these phrases appears it is still a near-certain artifact, it gets the same fix, and the detector's `cutoff-disclaimer` type and weight are unchanged.
- **Detector coverage:** `cutoff-disclaimer` matches the knowledge-cutoff phrases, first-person AI self-identification ("as an AI language model"), professional-advice refusals and "based on available information." It has no pattern for most source-availability hedges ("While specific details are limited"), so those need a reader.

### Speculative gap-filling
- Hedged speculation dressed up as background, filling a gap where a fact is missing: "maintains a relatively low public profile," "is believed to have," "likely began his career in," "appears to have studied." These are guesses formatted as statements. Distinct from cutoff disclaimers, which *admit* the gap — this one hides it behind plausible-sounding filler, which is worse because the reader can't tell what's known from what's invented. Cut the speculation, or use a fact supplied in the source or an explicit user correction. Adapted from `blader/humanizer` P21.
- **Documentation hedges.** Product docs hide the same gap behind "typically," "usually," or "is designed to," written because nobody checked what the product does ("The importer typically skips duplicate rows."). If the source or user supplies the behavior, state it. Otherwise flag the sentence for a check; do not delete the hedge and leave a guess that reads as fact. Keep the hedge when the behavior does vary or the sentence is about intent: "Exports usually finish within a minute, but files over 2 GB take longer," or "The cache is designed to survive one node failure, not two." These words are ordinary in accurate docs, so this is a judgment check with no detector rule. Source: [Mintlify's docs style guide](https://github.com/mintlify/docs/blob/2971e4729fbe0f592c3e58f6d5866976601c2471/style-guide/voice-and-tone.md#ai-writing-tells) (2026; editorial guidance, no model family named).

**Editorial decision card: `ec-source-gaps`**

**Detector types:** none (judgment only).

- **Apply:** Preserve a hypothesis the writer actually makes. Flag an unsupported added explanation instead of treating fluent wording as evidence for it.
- **Edit:** Given “The log records a disconnect. The cause is unknown,” remove an editor-added claim that the router failed and retain the unknown cause.
- **Keep:** “The router may have failed, but we have not checked it.” Keep the source hypothesis and its uncertainty.
- **Flag a gap:** When a fix needs a missing name, number, mechanism, or experience, report that gap. Do not invent it; a useful bounded cleanup need not wait for an answer.

### Unfilled placeholders
- Bracketed slot-fillers that were meant to be replaced before publishing: `[Your Name]`, `[INSERT SOURCE URL]`, `[Describe the specific section]`, `2025-XX-XX`, `<!-- Add citation if available -->`. A visible placeholder in publication-ready prose is an editorial bug: fill it only with content the user supplies, or flag the missing value and leave or delete the surrounding sentence as the authorized scope permits. Preserve placeholders in templates and drafts where they are intentional.
- Catch the obvious shapes: `\[(?:Your|Insert|Add|Enter|Describe|Specify|Choose)[^\]]+\]`, `\b\d{4}-XX-XX\b`, HTML/Markdown comments with placeholder verbs (`add`, `fill in`, `todo`, `insert`).

### Chatbot citation markup leaks
- Internal citation tokens that leak through when text is copy-pasted from chat UIs: `citeturn0search0`, `contentReference[oaicite:0]{index=0}`, `oai_citation`, `[attached_file:1]`, `grok_card`. These are not patterns — they are fingerprints. Their presence is essentially proof the text was generated by a specific chat tool and pasted without cleanup.
- The fix is mechanical: strip every markup token. If the source or user supplies the intended reference, insert it; otherwise flag the citation gap rather than fabricating a reference. Don't try to humanize the markup.
- Adapted from `Aboudjem/humanizer-skill` P34. Worth catching even when nothing else in the text reads as AI — the token itself is enough.

### AI-tool URL parameters
- Tracking parameters that AI tools auto-append to URLs they generate, surviving copy-paste into published content: `utm_source=chatgpt.com`, `utm_source=copilot.com`, `utm_source=openai`, `utm_source=claude.ai`, `utm_source=perplexity.ai`, `referrer=grok.com`. Same logic as citation markup leaks — the presence of the parameter is the signature, regardless of what the surrounding text reads like.
- The fix: strip the AI-referrer tracking parameter from every URL that carries one, and leave the rest of the query string alone — the tracking parameter is the signature, and a functional parameter (`?page=2`, `?v=4`) is not evidence of anything. Keep the URL itself if the link is meaningful; lose only the parameter. Adapted from `Aboudjem/humanizer-skill` P35.

### Novelty inflation
- Unsupported novelty claims present established concepts as if the speaker invented or discovered them: "He introduced a term," "She coined the phrase," "a concept nobody's naming," "a failure mode nobody talks about." Wording alone does not establish that an idea is new.
- Two problems. First, the claim is factually risky: if the concept already has a Wikipedia page or conference talks from last year, claiming novelty makes the writer look uninformed. Second, it flatters the subject in a way that reads as promotional rather than analytical.
- The fix: remove the unsupported novelty claim while preserving any supported action and first-person experience. If the source says Michel demonstrated context poisoning, describe that demonstration; the sentence alone does not establish it. When novelty is uncertain, retain the uncertainty or flag the gap rather than assuming either novelty or prior art.
- Related patterns to flag: "the failure mode nobody's naming," "a problem nobody talks about," "the insight everyone's missing," "what nobody tells you about." These are engagement-bait framings that claim scarcity of knowledge where none exists.
- Also flag invented labels: compound terms coined mid-sentence and never defined. Some brand a concept ("the supervision paradox," "the context-collapse problem," "a coordination tax"; source: tropes.fyi, Invented concept labels). Others are descriptive compound labels, nouns stacked into a name the text never explains ("run the exact-head checks before merging," "we moved the editorial-row layouts behind the review gate," "the retry window absorbed the deadline friction"). Naming a concept is not explaining it. Define the term on first use, or state the relationship with plain verbs and prepositions instead of a label.
  - Carve-out: a term defined on first use ("Exact-head check" means the CI run was on the exact commit you are merging), glossary entries, and established domain compounds and terms of art ("a change of control provision," or "the tenant token refresh" in a codebase whose docs define it). Any flagged example could be an established term inside one team, so the test is whether this reader knows what it means. Also keep a term the reader can work out from the surrounding text, an intentional coinage in fiction or an essay, and shorthand the audience already shares. Flag a label this reader cannot decode, especially when it carries the sentence's main claim. Lower priority in casual writing (see the tolerance matrix).
  - Distinct from Hyphenated modifier stacking (several modifiers before one noun) and Unnecessary hyphenation (which corrects the hyphens themselves). This sub-rule is about an undefined meaning, with or without hyphens.
  - Evidence: OpenAI's [guide for GPT-6 Astra](https://developers.openai.com/api/docs/guides/latest-model/gpt-6-astra.md) (2026) tells the model to avoid invented compound labels, naming `exact-head checks` and `editorial-row layouts`, and to "use plain verbs and prepositions to state the actual relationship directly." Clark, Martin and Mahowald, ["Why is AI-generated language so hard to understand?"](https://arxiv.org/abs/2610.29162) (arXiv 2610.29162, 2026; nine Claude, GPT, GLM and Kimi models; a preprint, not peer reviewed), found that most of the models used more stacked nouns than human writing in conversation. Reinhart et al. ([PNAS 2025](https://pmc.ncbi.nlm.nih.gov/articles/PMC11874169/); GPT-4o and Llama 3 Instruct) found instruction-tuned models using nominalizations at 1.5 to 2 times the human rate, in a "noun-heavy" style. Clark et al. counted compounds of three or more nouns in a modifier relationship; Reinhart et al. counted nominalizations, single words included. Neither study measured whether a label was coined or left unexplained. That is the editorial judgment this sub-rule adds; the vendor guide is guidance, not a measurement.

### Infomercial engagement hooks
- Punchy fragment-hooks that tee up a reveal: "The catch?", "The kicker?", "Here's the thing.", "But here's the kicker:", "The best part?", "Plot twist:", "The result?". They fake momentum and manufacture suspense around ordinary information, the prose equivalent of a late-night infomercial.
- Distinct from rhetorical-question openers (which stall before a point) and chatbot artifacts (which perform helpfulness): these are mid-flow teasers that pad the rhythm. The fix is to delete the hook and state the thing. "The catch? It only works on weekends." becomes "It only works on weekends." Adapted from `Aboudjem/humanizer-skill` P41.
- The same move in a fake-candid register: "Honestly?", "Look,", "Real talk:", "Let's be honest —" as standalone openers that stage a pause before an ordinary point. The tell is the theatrical setup-and-reveal, not the word — "honestly" or "look" mid-sentence in casual prose is ordinary English and stays unflagged. Adapted from `blader/humanizer` P33.

### Launch-copy dramatic introductions
- "Enter Flowdesk." / "Meet Flowdesk, your new favorite treasury dashboard" / "Say hello to Flowdesk" / "Think Notion meets Figma" opens some product and launch posts. This repository has not measured how often models or people write it. The move introduces the product like a game-show contestant instead of saying anything about it. Sits next to the stale social-ad tells (unlock, elevate, link in bio), but no other entry names the introduction move itself.
- Fix: state only what the source establishes. "Meet Flowdesk, your new favorite treasury dashboard" becomes "Flowdesk is a treasury dashboard." Add capabilities or an audience only when the source supplies them.
- What the detector actually matches, stated exactly: a sentence-initial `Meet` or `Think`, then **one** capitalized token of 2-30 characters. After `Meet X,` it requires one of four launch-copy heads — "your new favorite", "your new go-to", or "the new home/way/standard", and those last three only when followed by "of" / "to" / "in|for" or by the end of the clause. After `Think X` it requires "meets" and a second capitalized token. Three surfaces stay judgment-only on purpose. "Say hello to X", because "Say hello to Grandma." is ordinary human prose. The bare "Meet X, your new [role]" form, which is how humans introduce colleagues, pets, and babies ("Meet Sarah, your new account manager") — the head list is what keeps that clean. And bare "Enter X.", because it is also how UI and documentation instructions are written: "Enter Password.", "Enter Amount.", "Enter Username — your work email." No terminator class or field-name denylist separates those from "Enter Flowdesk.", and the same shape carries stage directions in dramatic scripts ("Enter Hamlet.") and column-style narrative ("Enter Rashford."). Flag it here by judgment, in launch and announcement copy.
- Disclosed residue and misses, measured. Residue: the heads do not know a product name from a person, so "Meet Alice, your new favorite aunt" and "Think Alice meets Bob at noon" fire. Both are accepted — they are person-name variants of the two surfaces this rule exists to catch, and narrowing them would cost the surfaces themselves. Misses: the name is one token, so a two-token product name is not detected ("Meet North Star", "Think Google Docs meets Microsoft Word"). Before the head nouns required a tail, "Meet Rosa, the new home secretary" and "Meet Emma, the new way station manager" fired — the tail is what separates a launch-copy head from a compound noun. Source: `welttowelt/stop-slop-refined` ([#108](https://github.com/conorbronsdon/avoid-ai-writing/issues/108)).

### Fake-casual register
- A staged lowercase-casual social voice. This repository has not measured how often models or people use these props. Infomercial engagement hooks (above) catch "Plot twist:" and the fake-candid openers. Review these other devices when they impose a casual voice:
  - one-word verdict closers as the whole closing line: "wild." / "insane." / "unhinged."
  - stage directions: "*checks notes*", "*chef's kiss*", "*mic drop*"
  - wink asides: "(yes, really)", "(no, seriously)"
  - label-prefix openers beyond plot twist: "hot take", "fun fact", "pro tip", "PSA", "unpopular opinion" — with or without the colon
  - "because of course it does"
