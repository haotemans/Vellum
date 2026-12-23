use super::*;
use huige_core::sync::Command;

fn fixture() -> Workspace {
    Workspace {
        db: None,
        scratch: Some(tempfile::tempdir().unwrap()),
        ..Default::default()
    }
}

#[test]
fn dropped_references_become_managed_materials_only() {
    let mut ws = fixture();
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icon.png").canonicalize().unwrap();
    let uri = url::Url::from_file_path(source).unwrap();
    let card = ws.import_reference(uri.as_str()).unwrap();
    assert!(card.asset_id.is_some() && card.thumbnail.is_some());
    assert_eq!(ws.shelf("materials", "icon", 0).unwrap().cards, vec![card]);
    let again=ws.shelf("materials","ico",0).unwrap();
    assert_eq!(again.cards.len(),1);
    let path=ws.scratch.as_ref().unwrap().path().to_owned();
    let gallery=huige_core::gallery::Gallery::new(path);
    let item=gallery.managed_item(again.cards[0].asset_id.as_ref().unwrap()).unwrap();
    std::fs::write(item.thumbnail,b"bad").unwrap();
    assert!(ws.shelf("materials","",0).unwrap().cards[0].thumbnail.is_none());
    let original = ws.canvas_original(again.cards[0].asset_id.as_ref().unwrap()).unwrap();
    assert_eq!(url::Url::parse(&original.uri).unwrap().to_file_path().unwrap(), item.original);
    assert_eq!((original.width, original.height), (item.width, item.height));
    assert!(ws.canvas_original("../outside.png").is_err());
    for raw in ["file://server/path/p.png", "https://example.invalid/p.png", "data:text/plain,abc"] {
        assert!(ws.import_reference(raw).is_err());
    }
}

#[test]
fn bundled_style_pages_need_no_workspace_and_match_core() {
    use huige_core::artist_presets::{self, Version};
    for (section, version) in [("style_v5", Version::V5), ("style_v45", Version::V45)] {
        let expected = artist_presets::search(version, "");
        for (index, chunk) in expected.chunks(12).enumerate() {
            let page = Studio::style_page(section.into(), String::new(), (index * 12) as u32).unwrap();
            assert_eq!(page.more, (index + 1) * 12 < expected.len());
            assert_eq!(page.cards.len(), chunk.len());
            for (card, preset) in page.cards.iter().zip(chunk) {
                assert_eq!(card.detail, preset.prompt);
                assert!(card.thumbnail.is_none() && card.asset_id.is_none());
            }
        }
    }
    assert!(Studio::style_page("outputs".into(), String::new(), 0).is_err());
}

#[test]
fn versions_roundtrip_above_js_safe_integer() {
    assert_eq!(revision("9007199254740993").unwrap(), 9_007_199_254_740_993);
    for bad in ["", "-1", "01", " 0", "1.0", "+1", "9223372036854775808"] {
        assert!(revision(bad).is_err());
    }
}

#[test]
fn manual_to_agent_and_back_persists_after_reopen() -> io::Result<()> {
    let mut ws = fixture();
    let initial = ws.snapshot()?;
    let manual = ws.patch(Edit {
        expected_version: initial.version.clone(),
        positive: None,
        negative: Some("blur".into()),
    })?;
    assert_eq!(manual.positive, initial.positive);
    let updated = ws.write_brief(&manual.version, "anima", "主体：雪地\n画师：ask")?;
    let page = ws.changes(&manual.version)?.unwrap();
    assert_eq!(page.origin.as_deref(), Some("agent"));
    assert_eq!(page.snapshot, updated);
    assert_eq!(page.snapshot.negative, "blur");
    assert!(page.snapshot.positive.contains("@ask"));
    assert!(ws.changes(&page.next_version)?.is_none());
    ws.db.take();
    assert_eq!(ws.snapshot()?, updated);
    let undone = ws.undo(&updated.version, updated.undo_version.as_ref().unwrap())?;
    assert_eq!(undone.positive, manual.positive);
    assert_eq!(undone.negative, "blur");
    assert_eq!(
        ws.changes(&updated.version)?.unwrap().origin.as_deref(),
        Some("gui")
    );
    assert!(ws.undo(&updated.version, &updated.version).is_err());
    assert!(ws.changes(&undone.version)?.is_none());
    Ok(())
}

#[test]
fn external_writer_blocks_stale_commands_without_leaking_other_data() -> io::Result<()> {
    let mut ws = fixture();
    let base = ws.snapshot()?;
    let mut cli = Store::open(
        &ws.scratch
            .as_ref()
            .unwrap()
            .path()
            .join("projects/storyboard.sqlite"),
    )?;
    cli.apply(
        0,
        Command::Prompt {
            positive: "山".into(),
            negative: "fog".into(),
        },
        Origin::Cli,
    )?;
    let err = ws
        .patch(Edit {
            expected_version: base.version,
            positive: Some("河".into()),
            negative: None,
        })
        .unwrap_err();
    assert_eq!(err.kind(), ErrorKind::WouldBlock);
    assert!(ws.write_brief("0", "novelai", "主体：河").is_err());
    assert!(ws.write_brief("1", "unknown", "主体：河").is_err());
    assert!(ws.write_brief("1", "novelai", "未指定字段").is_err());
    let page = ws.changes("0")?.unwrap();
    assert_eq!(page.origin.as_deref(), Some("cli"));
    assert_eq!(page.snapshot.positive, "山");
    assert_eq!(page.next_version, "1");
    assert!(ws.changes("99")?.unwrap().reset);
    assert!(ws.changes("1")?.is_none());
    let next = ws.patch(Edit {
        expected_version: "1".into(),
        positive: None,
        negative: Some(String::new()),
    })?;
    assert_eq!(cli.prompt_snapshot()?.negative, "");
    assert_eq!(next.positive, "山");
    Ok(())
}

#[test]
fn shelf_is_local_and_cannot_supply_a_path() -> io::Result<()> {
    let mut ws = fixture();
    ws.store()?.apply(0, Command::AddScene, Origin::Gui)?;
    ws.store()?.apply(
        1,
        Command::Note {
            scene: 1,
            panel: 1,
            text: "夜晚".into(),
        },
        Origin::Gui,
    )?;
    let comic = ws.shelf("comic", "夜", 0)?;
    assert_eq!(comic.cards[0].detail, "夜晚");
    assert_eq!(ws.shelf("style", "", 0)?.cards.len(), 12);
    assert!(ws.shelf("style", "", 0)?.more);
    let style_v5 = ws.shelf("style_v5", "", 0)?;
    assert_eq!(style_v5.cards.len(), 12);
    assert!(style_v5.cards.iter().all(|c| c.title == "NovelAI 5"));
    let style_v45 = ws.shelf("style_v45", "", 0)?;
    assert_eq!(style_v45.cards.len(), 12);
    assert!(style_v45.cards.iter().all(|c| c.title == "NovelAI 4.5"));
    assert!(ws.shelf("outputs", "", 0)?.cards.is_empty());
    assert!(ws.shelf("../", "", 0).is_err());
    assert_eq!(ws.snapshot()?.version, "2");
    Ok(())
}

#[test]
fn normal_studio_rejects_samples_before_opening_user_data() {
    let mut ws = Workspace::default();
    assert_eq!(
        ws.sample_chart("1", "anima").unwrap_err().kind(),
        ErrorKind::PermissionDenied
    );
    assert!(ws.db.is_none());
}

#[test]
fn sample_uses_latest_manual_prompt_once_and_reloads_its_exact_output() -> io::Result<()> {
    use huige_core::sync::generation::{GenerationKey, GenerationPhase};
    let mut ws = fixture();
    let first = ws.write_brief("0", "anima", "主体：雪山\n负面：雾")?;
    assert!(
        ws.store()?
            .generation_changes("offline-sample", "chart", 0)?
            .is_empty()
    );
    assert!(ws.shelf("outputs", "", 0)?.cards.is_empty());
    let mine = ws.patch(Edit {
        expected_version: first.version.clone(),
        positive: Some("雪山，暮色".into()),
        negative: None,
    })?;
    assert_eq!(
        ws.sample_chart(&first.version, "anima").unwrap_err().kind(),
        ErrorKind::WouldBlock
    );
    assert!(ws.sample_chart(&mine.version, "other").is_err());
    assert!(
        ws.store()?
            .generation_changes("offline-sample", "chart", 0)?
            .is_empty()
    );
    let card = ws.sample_chart(&mine.version, "anima")?;
    assert!(
        card.thumbnail
            .as_ref()
            .unwrap()
            .starts_with("data:image/png;base64,")
    );
    let events = ws
        .store()?
        .generation_changes("offline-sample", "chart", 0)?;
    assert_eq!(
        events.iter().map(|e| e.phase).collect::<Vec<_>>(),
        vec![
            GenerationPhase::Queued,
            GenerationPhase::AwaitingReceipt,
            GenerationPhase::Succeeded,
        ]
    );
    let key = GenerationKey {
        project_id: "offline-sample".into(),
        session_id: "chart".into(),
        operation_id: events[0].operation_id.clone(),
    };
    let (order, receipt) = ws.store()?.generation(&key)?;
    assert_eq!(order.positive, "雪山，暮色");
    assert_eq!(order.negative, "雾");
    assert_eq!(order.prompt_model, PromptModel::Anima);
    assert_eq!(order.quote.amount, 0);
    assert_eq!(receipt.charged.unwrap(), order.quote);
    ws.db.take();
    assert_eq!(ws.snapshot()?, mine);
    assert_eq!(ws.sample_chart(&mine.version, "anima")?, card);
    assert_eq!(ws.shelf("outputs", "", 0)?.cards.len(), 1);
    assert_eq!(
        ws.store()?
            .generation_changes("offline-sample", "chart", 0)?
            .len(),
        3
    );
    let undo = ws.undo(&mine.version, mine.undo_version.as_ref().unwrap())?;
    assert_eq!(undo.positive, first.positive);
    assert_eq!(undo.negative, first.negative);
    let next = ws.sample_chart(&undo.version, "anima")?;
    assert_ne!(card.thumbnail, next.thumbnail);
    assert_eq!(ws.shelf("outputs", "", 0)?.cards.len(), 2);
    assert_eq!(ws.store()?.generation(&key)?.1, receipt);
    Ok(())
}

#[test]
fn natural_language_brief_never_queues_an_image_job() -> io::Result<()> {
    let mut ws = fixture();
    let initial = ws.snapshot()?;
    let text = "海边日落，保留人物动作，不发送参考图。";
    let saved = ws.write_brief(&initial.version, "natural", text)?;
    assert_eq!(saved.positive, text);
    assert_eq!(
        ws.changes(&initial.version)?.unwrap().origin.as_deref(),
        Some("agent")
    );
    assert!(
        ws.store()?
            .generation_changes("local-workbench", "illustration", 0)?
            .is_empty()
    );
    assert!(ws.shelf("outputs", "", 0)?.cards.is_empty());
    Ok(())
}

#[test]
fn tag_search_uses_local_catalog_and_preserves_english_token() -> io::Result<()> {
    let mut ws = fixture();
    let tags = ws.search_tags("hatsune_miku", "character")?;
    assert!(
        tags.iter()
            .any(|tag| tag.name == "hatsune_miku" && tag.token == "hatsune miku")
    );
    assert!(ws.search_tags("", "all")?.is_empty());
    assert!(ws.search_tags("miku", "../").is_err());
    assert!(ws.db.is_none());
    Ok(())
}
