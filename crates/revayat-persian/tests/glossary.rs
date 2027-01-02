use revayat_persian::glossary::{self, AliasTargets, MentionBlock, Translation};

fn names() -> glossary::Glossary {
    let mut entry = glossary::make_entry(1, "Elizabeth Bennet", "person", 2, ["Lizzy".into()]);
    entry.target = "الیزابت بنت".into();
    entry.first_form = "الیزابت بنت (Elizabeth Bennet)".into();
    entry.alias_targets = AliasTargets::Mapped([("Lizzy".into(), "لیزی".into())].into());
    entry.locked = true;
    let mut glossary = glossary::new_glossary();
    glossary.entries.push(entry);
    glossary
}

#[test]
fn a_locked_full_name_and_its_alias_require_separate_renderings()
-> Result<(), Box<dyn std::error::Error>> {
    let glossary = names();
    let mut block = Translation {
        id: "b1",
        source: "Elizabeth Bennet arrived. They called her Lizzy.",
        target: "لیزی آمد.",
    };
    let findings = glossary::check(&glossary, [block])?;
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].source_forms, ["Elizabeth Bennet"]);
    block.target = "الیزابت بنت آمد. او را لیزی صدا زدند.";
    assert!(glossary::check(&glossary, [block])?.is_empty());
    Ok(())
}

fn work_glossary() -> glossary::Glossary {
    let mut glossary = names();
    let mut sam = glossary::make_entry(2, "Sam", "person", 5, []);
    sam.target = "سام".into();
    sam.locked = true;
    let mut nora = glossary::make_entry(3, "Nora", "person", 5, []);
    nora.target = "نورا".into();
    nora.locked = true;
    let missing = glossary::make_entry(4, "Darcy", "person", 9, []);
    glossary.entries.extend([sam, nora, missing]);
    glossary
}

#[test]
fn glossary_work_case() -> Result<(), Box<dyn std::error::Error>> {
    let glossary = work_glossary();
    let prose =
        glossary::prose_of("**Nora** met Lizzy, with `Sam` and https://example.test/Darcy.")?;
    for (limit, expected) in [
        (0, vec!["Elizabeth Bennet", "Nora"]),
        (1, vec!["Elizabeth Bennet", "Nora"]),
        (2, vec!["Elizabeth Bennet", "Nora", "Sam"]),
        (4, vec!["Elizabeth Bennet", "Nora", "Sam"]),
    ] {
        let entries = glossary::entries_for_text(&glossary, &prose, limit);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.source.as_str())
                .collect::<Vec<_>>(),
            expected
        );
    }
    for limit in [2, 3] {
        let entries = glossary::entries_for_text(&glossary, "Nobody", limit);
        assert_eq!(
            entries
                .iter()
                .map(|entry| entry.source.as_str())
                .collect::<Vec<_>>(),
            if limit == 2 {
                vec!["Sam"]
            } else {
                vec!["Sam", "Nora"]
            }
        );
    }
    Ok(())
}

#[test]
fn glossary_work_control() -> Result<(), Box<dyn std::error::Error>> {
    let glossary = work_glossary();
    let block = Translation {
        id: "b1",
        source: "**Elizabeth Bennet** met Lizzy and Nora. `Sam`",
        target: "الیزابت بنت و `لیزی` آمدند.",
    };
    let findings = glossary::check(&glossary, [block])?;
    assert_eq!(
        findings
            .iter()
            .map(|f| f.entry.as_str())
            .collect::<Vec<_>>(),
        ["g0001", "g0003"]
    );
    assert_eq!(findings[0].source_forms, ["Lizzy"]);
    assert_eq!(findings[0].expected, "لیزی");
    assert_eq!(findings[0].used, ["Elizabeth Bennet", "Lizzy"]);
    assert_eq!(findings[1].source_forms, ["Nora"]);
    assert_eq!(findings[1].accepted, ["نورا"]);
    let owed = glossary::obligations_for(&glossary.entries[0], block.source, true)?;
    assert_eq!(
        owed.iter().map(|item| item.source_form).collect::<Vec<_>>(),
        ["Elizabeth Bennet", "Lizzy"]
    );
    for target in [
        "الیزابت بنت و لیزی و نورا آمدند.",
        "نورا و لیزی و الیزابت بنت آمدند.",
    ] {
        let done = Translation { target, ..block };
        assert!(glossary::check(&glossary, [done])?.is_empty());
    }
    Ok(())
}

#[test]
fn glossary_alias_case() -> Result<(), Box<dyn std::error::Error>> {
    let mut glossary = names();
    glossary.entries[0].aliases.push("Bennet".into());
    if let AliasTargets::Mapped(mapped) = &mut glossary.entries[0].alias_targets {
        mapped.insert("Bennet".into(), "بنت".into());
    }
    let source = "Elizabeth Bennet arrived. They called her Bennet.";
    for target in ["الیزابت بنت آمد.", "الیزابت بنت آمد. `بنت`"] {
        let findings = glossary::check(
            &glossary,
            [Translation {
                id: "b1",
                source,
                target,
            }],
        )?;
        assert_eq!(findings.len(), 1, "{target}");
        assert_eq!(findings[0].source_forms, ["Bennet"]);
    }
    Ok(())
}

#[test]
fn glossary_alias_control() -> Result<(), Box<dyn std::error::Error>> {
    let mut glossary = names();
    glossary.entries[0].aliases = vec!["Miss Elizabeth Bennet".into(), "Lizzy".into()];
    glossary.entries[0].alias_targets = AliasTargets::Mapped(
        [
            ("Miss Elizabeth Bennet".into(), "بنت".into()),
            ("Lizzy".into(), "لیزی".into()),
        ]
        .into(),
    );
    for (source, target) in [
        (
            "Elizabeth Bennet arrived. They called her Miss Elizabeth Bennet.",
            "الیزابت بنت آمد. بنت رفت.",
        ),
        (
            "Elizabeth Bennet arrived. They called her Miss Elizabeth Bennet.",
            "بنت آمد. الیزابت بنت رفت.",
        ),
        (
            "Elizabeth Bennet arrived. They called her Lizzy.",
            "الیزابت بنت آمد. او را لیزی صدا زدند.",
        ),
        ("Elizabeth Bennet met Elizabeth Bennet.", "الیزابت بنت آمد."),
    ] {
        assert!(
            glossary::check(
                &glossary,
                [Translation {
                    id: "b1",
                    source,
                    target
                }]
            )?
            .is_empty(),
            "{target}"
        );
    }
    Ok(())
}

#[test]
fn first_mention_keeps_markup_and_ignores_names_inside_urls()
-> Result<(), Box<dyn std::error::Error>> {
    let glossary = names();
    let mut blocks = [
        MentionBlock {
            id: "b1".into(),
            chapter: "c1".into(),
            target: "https://example.test/الیزابت بنت".into(),
        },
        MentionBlock {
            id: "b2".into(),
            chapter: "c1".into(),
            target: "**الیزابت بنت** آمد.".into(),
        },
        MentionBlock {
            id: "b3".into(),
            chapter: "c1".into(),
            target: "**الیزابت بنت** (Elizabeth Bennet) برگشت.".into(),
        },
    ];
    let report = glossary::enforce_first_mentions(&glossary, &mut blocks)?;
    assert_eq!(
        report.introduced.get("g0001").map(String::as_str),
        Some("b2")
    );
    assert_eq!(report.flattened, 1);
    assert_eq!(blocks[0].target, "https://example.test/الیزابت بنت");
    assert_eq!(blocks[1].target, "**الیزابت بنت (Elizabeth Bennet)** آمد.");
    assert_eq!(blocks[2].target, "**الیزابت بنت** برگشت.");
    let once = blocks.clone();
    assert_eq!(
        glossary::enforce_first_mentions(&glossary, &mut blocks)?.flattened,
        0
    );
    assert_eq!(blocks, once);
    Ok(())
}

#[test]
fn term_intro_case() -> Result<(), Box<dyn std::error::Error>> {
    for (target, expected) in [
        (
            "**الیزابت** بنت آمد.",
            "**الیزابت** بنت (Elizabeth Bennet) آمد.",
        ),
        (
            "الیزابت **بنت** آمد.",
            "الیزابت **بنت (Elizabeth Bennet)** آمد.",
        ),
    ] {
        let glossary = names();
        let mut blocks = [MentionBlock {
            id: "b1".into(),
            chapter: "c1".into(),
            target: target.into(),
        }];
        let report = glossary::enforce_first_mentions(&glossary, &mut blocks)?;
        assert_eq!(
            report.introduced.get("g0001").map(String::as_str),
            Some("b1"),
            "{target}"
        );
        assert_eq!(blocks[0].target, expected);
        assert_eq!(
            glossary::enforce_first_mentions(&glossary, &mut blocks)?.flattened,
            0
        );
        assert_eq!(blocks[0].target, expected);
    }
    Ok(())
}

#[test]
fn term_intro_control() -> Result<(), Box<dyn std::error::Error>> {
    for (target, policy) in [
        ("لیزی آمد.", glossary::ParentheticalPolicy::FirstMention),
        ("**الیزابت** بنت آمد.", glossary::ParentheticalPolicy::Never),
        (
            "**الیزابت** بنت (Elizabeth Bennet) آمد.",
            glossary::ParentheticalPolicy::FirstMention,
        ),
        (
            "https://example.test/الیزابت-بنت",
            glossary::ParentheticalPolicy::FirstMention,
        ),
    ] {
        let mut glossary = names();
        glossary.policy.original_parenthetical = policy;
        let mut blocks = [MentionBlock {
            id: "b1".into(),
            chapter: "c1".into(),
            target: target.into(),
        }];
        glossary::enforce_first_mentions(&glossary, &mut blocks)?;
        assert_eq!(blocks[0].target, target);
    }
    Ok(())
}

#[test]
fn term_scripts_case() -> Result<(), Box<dyn std::error::Error>> {
    for (name, alias, text) in [
        ("김민수", "민수", "민수는 책을 읽었다."),
        ("박수진", "수진", "박수진에게 편지를 보냈다."),
    ] {
        let mut entry = glossary::make_entry(1, name, "person", 1, [alias.to_owned()]);
        entry.locked = true;
        entry.target = "نام".into();
        let glossary = glossary::Glossary {
            entries: vec![entry],
            ..Default::default()
        };
        let entries = glossary::entries_for_source(&glossary, text, 0, "ko-KR");
        assert_eq!(
            entries.first().map(|entry| entry.source.as_str()),
            Some(name)
        );
    }
    Ok(())
}

#[test]
fn term_scripts_control() -> Result<(), Box<dyn std::error::Error>> {
    for (name, text, language, ambiguous) in [
        ("Ali", "Alice went home.", "en", false),
        ("长安", "新长安街", "zh-Hans", true),
        ("علی", "علی‌پور آمد.", "fa", false),
        ("민수", "민수는 책을 읽었다.", "", false),
    ] {
        let mut entry = glossary::make_entry(1, name, "person", 1, []);
        entry.locked = true;
        entry.target = "نام".into();
        let glossary = glossary::Glossary {
            entries: vec![entry],
            ..Default::default()
        };
        assert!(
            glossary::entries_for_source(&glossary, text, 0, language).is_empty(),
            "{text}"
        );
        assert_eq!(
            glossary::ambiguous_source_terms(&glossary, text, language)?.contains(&name),
            ambiguous,
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn scanner_keeps_proper_name_aliases_and_ignores_sentence_openers()
-> Result<(), Box<dyn std::error::Error>> {
    let entries = glossary::scan(
        [
            (
                "b001",
                "Then Elizabeth Bennet arrived. I saw Elizabeth Bennet there.",
            ),
            (
                "b002",
                "Then the guests saw Elizabeth. Then everybody went home.",
            ),
        ],
        1,
        10,
    )?;
    let mut glossary = glossary::new_glossary();
    glossary.entries = entries;
    let found = glossary::lookup(&glossary, "ÉLIZABETH").next();
    assert_eq!(
        found.map(|entry| entry.source.as_str()),
        Some("Elizabeth Bennet")
    );
    assert_eq!(
        found.map(|entry| entry.first_block_id.as_str()),
        Some("b001")
    );
    assert!(glossary::lookup(&glossary, "Then").next().is_none());
    Ok(())
}

#[test]
fn glossary_store_round_trips_persian_and_aliases() -> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("names and terms.json");
    assert!(glossary::load(&path)?.entries.is_empty());
    let glossary = names();
    glossary::save(&glossary, &path)?;
    assert_eq!(glossary::load(&path)?, glossary);
    Ok(())
}

#[test]
fn worksheet_glossary_prioritizes_relevant_aliases_and_marks_only_the_owned_introduction()
-> Result<(), Box<dyn std::error::Error>> {
    use glossary::ParentheticalPolicy::*;
    let mut book = names();
    book.entries[0].first_block_id = "intro".into();
    book.entries[0].aliases.push("Miss Bennet".into());
    let mut frequent = glossary::make_entry(9, "Netherfield", "place", 10, []);
    frequent.later_form = " ندرفیلد ".into();
    book.entries.push(frequent);
    book.entries
        .push(glossary::make_entry(10, "Mr Darcy", "person", 11, []));

    let entries = glossary::entries_for_text(&book, "Lizzy and Mr Darcy went walking.", 3);
    assert_eq!(
        entries
            .iter()
            .map(|entry| entry.id.as_str())
            .collect::<Vec<_>>(),
        ["g0001", "g0010", "g0009"]
    );
    let first = glossary::render_term_table(&entries, &book.policy, &["intro"]);
    let rows: Vec<_> = first.lines().collect();
    assert!(rows[2].contains("Netherfield") && rows[2].contains("ندرفیلد"));
    assert!(first.contains("Lizzy → لیزی، Miss Bennet"));
    assert!(first.contains("الیزابت بنت (Elizabeth Bennet)  ← first mention"));
    assert!(!first.contains("Mr Darcy"));
    let later = glossary::render_term_table(&entries, &book.policy, &["after-intro"]);
    assert!(later.contains("الیزابت بنت") && !later.contains("first mention"));
    assert!(glossary::render_term_table(&[], &book.policy, &[]).is_empty());
    assert_eq!(
        glossary::parenthetical_policy("first_mention")?,
        FirstMention
    );
    assert_eq!(
        glossary::parenthetical_policy("first_per_chapter")?,
        FirstPerChapter
    );
    assert_eq!(glossary::parenthetical_policy("never")?, Never);
    assert!(glossary::parenthetical_policy("always").is_err());
    Ok(())
}

#[test]
fn voice_cards_follow_aliases_and_refuse_ambiguous_or_stale_entity_ids()
-> Result<(), Box<dyn std::error::Error>> {
    let mut book = names();
    let named = glossary::Voice {
        character: "Elizabeth Bennet".into(),
        register: "casual".into(),
        speech_style: "short replies".into(),
        ..Default::default()
    };
    let explicit = glossary::Voice {
        character: "Lizzy".into(),
        entry: "g0001".into(),
        persian_policy: "جمله‌های کوتاه".into(),
        ..Default::default()
    };
    let free = glossary::Voice {
        character: "Narrator".into(),
        register: "formal".into(),
        speech_style: "measured".into(),
        ..Default::default()
    };
    assert_eq!(
        glossary::voice_entry(&book, &named).0,
        Some(&book.entries[0])
    );
    assert!(glossary::voice_entry(&book, &free).1.is_empty());
    book.voices.extend([named.clone(), explicit, free]);
    let cards = glossary::render_voice_cards(&book, "**Lizzy** greeted the Narrator.")?;
    for expected in [
        "register: casual; short replies",
        "register: ?; جمله‌های کوتاه",
        "register: formal; measured",
    ] {
        assert!(cards.contains(expected));
    }
    assert!(
        glossary::render_voice_cards(&book, "`Lizzy` https://example.test/Narrator")?.is_empty()
    );

    let mut collision = book.entries[0].clone();
    collision.id = "g0002".into();
    book.entries.push(collision);
    book.voices.push(glossary::Voice {
        entry: "missing".into(),
        ..Default::default()
    });
    book.voices.push(glossary::Voice::default());
    assert!(glossary::voice_entry(&book, &named).0.is_none());
    let problems = glossary::voice_problems(&book);
    assert_eq!(problems.len(), 3);
    assert!(problems[0].contains("matches 2"));
    assert!(problems[1].contains("missing"));
    assert!(problems[2].contains("no character name"));
    Ok(())
}

#[test]
fn first_mention_respects_chapter_scope_never_policy_and_unplaceable_names()
-> Result<(), Box<dyn std::error::Error>> {
    use glossary::{MentionBlock, ParentheticalPolicy};
    let mut book = names();
    book.entries[0].first_block_id = "preferred".into();
    book.policy.original_parenthetical = ParentheticalPolicy::FirstPerChapter;
    let mut other = glossary::make_entry(2, "Darcy", "person", 1, []);
    other.target = "دارسی".into();
    other.first_form = "دارسی (Darcy)".into();
    other.locked = true;
    other.id.clear();
    book.entries.push(other);
    book.entries
        .push(glossary::make_entry(3, "Wickham", "person", 1, []));
    let block = |id: &str, chapter: &str, target: &str| MentionBlock {
        id: id.into(),
        chapter: chapter.into(),
        target: target.into(),
    };
    let mut blocks = [
        block(
            "competing",
            "c1",
            "الیزابت بنت (Elizabeth Bennet) رفت.[[fn:fn0001]]",
        ),
        block("preferred", "c1", "الیزابت بنت برگشت."),
        block(
            "next",
            "c2",
            "الیزابت بنت آمد، ولی `دارسی` در متن نقل‌شده بود.",
        ),
    ];
    let report = glossary::enforce_first_mentions(&book, &mut blocks)?;
    assert_eq!(report.introduced["g0001"], "preferred");
    assert_eq!(report.unplaceable, ["Darcy"]);
    assert_eq!(report.flattened, 1);
    assert_eq!(report.skipped, 1);
    assert_eq!(blocks[0].target, "الیزابت بنت رفت.[[fn:fn0001]]");
    assert!(blocks[1].target.contains("(Elizabeth Bennet)"));
    assert!(blocks[2].target.contains("(Elizabeth Bennet)"));
    book.policy.original_parenthetical = ParentheticalPolicy::Never;
    let report = glossary::enforce_first_mentions(&book, &mut blocks)?;
    assert!(report.introduced.is_empty() && report.unplaceable.is_empty());
    assert_eq!(report.flattened, 2);
    assert!(blocks[2].target.contains("`دارسی`"));
    Ok(())
}

#[test]
fn alias_obligations_allow_legacy_spellings_only_when_policy_permits_them()
-> Result<(), Box<dyn std::error::Error>> {
    let mut book = names();
    let entry = &mut book.entries[0];
    entry.aliases.extend(["Bennet".into(), "Unmapped".into()]);
    entry.alias_targets = AliasTargets::Legacy(vec!["لیزی".into(), "".into(), "لیزی".into()]);
    let (owed, accepted) =
        glossary::owed_forms(entry, "Elizabeth Bennet, Lizzy, and Unmapped.", false)?;
    assert_eq!(owed, ["Elizabeth Bennet", "Unmapped", "Lizzy"]);
    assert_eq!(
        accepted,
        [
            "الیزابت بنت",
            "لیزی",
            "الیزابت بنت",
            "لیزی",
            "الیزابت بنت",
            "لیزی"
        ]
    );
    let (owed, accepted) = glossary::owed_forms(entry, "Elizabeth Bennet", true)?;
    assert_eq!(owed, ["Elizabeth Bennet"]);
    assert_eq!(accepted, ["الیزابت بنت"]);
    glossary::count_frequencies(
        &mut book,
        [
            "**Elizabeth Bennet** and Lizzy",
            "Unmapped but not SurBennet",
        ],
    );
    assert_eq!(book.entries[0].frequency, 4);
    Ok(())
}

#[test]
fn glossary_allocation_does_not_change_proposals_on_conflicting_or_exhausted_ids()
-> Result<(), Box<dyn std::error::Error>> {
    let mut existing = names().entries;
    let mut proposed = [glossary::make_entry(0, "Jane", "person", 1, [])];
    existing[0].id = "g0040".into();
    glossary::allocate_ids(&existing, &mut proposed)?;
    assert_eq!(proposed[0].id, "g0041");
    let prior = proposed.clone();
    assert!(
        glossary::allocate_ids(&[existing[0].clone(), existing[0].clone()], &mut proposed)
            .is_err_and(|error| error.to_string().contains("duplicate"))
    );
    existing[0].id = format!("g{}", usize::MAX);
    assert!(
        glossary::allocate_ids(&existing, &mut proposed)
            .is_err_and(|error| error.to_string().contains("exhausted"))
    );
    assert_eq!(proposed, prior);
    Ok(())
}

#[test]
fn glossary_store_refuses_wrong_schema_malformed_data_and_directory_targets()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("glossary.json");
    let mut book = names();
    book.schema = "revayat-novel/glossary@9999".into();
    std::fs::write(&path, serde_json::to_vec(&book)?)?;
    assert!(
        glossary::load(&path)
            .is_err_and(|error| error.to_string().contains("unsupported glossary schema"))
    );
    std::fs::write(&path, b"{")?;
    assert!(
        glossary::load(&path)
            .is_err_and(|error| error.to_string().contains("invalid glossary JSON"))
    );
    assert!(glossary::load(dir.path()).is_err());
    assert!(glossary::save(&names(), dir.path()).is_err());
    assert_eq!(std::fs::read(&path)?, b"{");
    Ok(())
}

#[test]
fn scanner_classifies_places_and_speakers_inside_long_context_without_counting_openers()
-> Result<(), Box<dyn std::error::Error>> {
    let source = format!(
        "Then she walked {} in London and waited. Then she said London was quiet. Once more they stood in London. We heard Rowan said {}. They returned Rowan's letter. Then they went home.",
        "past the shops and into the streets ".repeat(5),
        "something about the shops and yesterday's news ".repeat(5),
    );
    let entries = glossary::scan([("opening", source.as_str())], 2, 10)?;
    assert!(entries.iter().any(|entry| entry.source == "London"
        && entry.category == "place"
        && entry.frequency == 3));
    assert!(entries.iter().any(|entry| entry.source == "Rowan"
        && entry.category == "person"
        && entry.frequency == 2));
    assert!(!entries.iter().any(|entry| entry.source == "Then"));
    Ok(())
}

#[test]
fn legacy_entry_fields_load_without_losing_alternative_spellings()
-> Result<(), Box<dyn std::error::Error>> {
    let work = tempfile::tempdir()?;
    let path = work.path().join("glossary.json");
    let mut stored = serde_json::to_value(glossary::new_glossary())?;
    stored["entries"] = serde_json::json!([{
        "id": "g0004", "term": "Sofia", "translation": "سوفیا",
        "variants": ["Sophia"], "alias_targets": ["صوفیا"], "locked": true
    }]);
    std::fs::write(&path, serde_json::to_vec(&stored)?)?;
    let parsed = glossary::load(&path)?;
    let entry = glossary::lookup(&parsed, "sophia")
        .next()
        .ok_or("missing legacy alias")?;
    assert_eq!(
        (
            entry.id.as_str(),
            entry.category.as_str(),
            entry.gender.as_str()
        ),
        ("g0004", "unknown", "unknown")
    );
    assert_eq!(glossary::canonical(entry), "سوفیا");
    assert_eq!(glossary::alias_accepted(entry), ["صوفیا"]);
    assert_eq!(glossary::alias_map(entry).count(), 0);
    glossary::save(&parsed, &path)?;
    let current: serde_json::Value = serde_json::from_slice(&std::fs::read(&path)?)?;
    assert_eq!(current["entries"][0]["source"], "Sofia");
    assert!(current["entries"][0].get("term").is_none());
    assert_eq!(glossary::load(&path)?, parsed);
    Ok(())
}

#[test]
fn chapter_lookup_maps_visible_table_cells_and_note_bodies_to_their_chapter()
-> Result<(), Box<dyn std::error::Error>> {
    use revayat_core::{
        Block, BookDocument, Chapter, Footnote, SourceFormat, TableCell, TableRow, TextRun,
        sha256_bytes,
    };
    let text = |id: &str, text: &str, note: Option<&str>| Block::Paragraph {
        page_break_before: None,
        id: id.into(),
        runs: vec![TextRun {
            text: text.into(),
            footnote_ref: note.map(str::to_owned),
            ..Default::default()
        }],
        style: None,
        align: None,
        rtl: false,
    };
    let mut book = BookDocument::new(SourceFormat::Docx, sha256_bytes(b"source"), "Book", "en");
    book.chapters.push(Chapter {
        id: "c1".into(),
        title: "Chapter".into(),
        blocks: vec![Block::Table {
            id: "table".into(),
            rows: vec![TableRow {
                cells: vec![TableCell {
                    blocks: vec![
                        text("visible-cell", "Entry", Some("fn0001")),
                        text("blank", "  ", None),
                    ],
                    ..Default::default()
                }],
                ..Default::default()
            }],
        }],
        ..Default::default()
    });
    book.footnotes.push(Footnote {
        id: "fn0001".into(),
        number: 1,
        origin_chapter: Some("c1".into()),
        anchor_block: Some("visible-cell".into()),
        blocks: vec![text("note-body", "A source note.", None)],
        ..Default::default()
    });
    book.validate()?;
    let map = glossary::chapters_by_block(&book);
    assert_eq!(
        map.keys().map(String::as_str).collect::<Vec<_>>(),
        ["c1", "note-body", "visible-cell"]
    );
    assert!(map.values().all(|owner| owner == "c1"));
    Ok(())
}
