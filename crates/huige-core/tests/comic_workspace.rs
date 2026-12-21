use huige_core::sync::{Command, Origin, Store, comic_workspace::ComicEdit};
use std::io::Result;

#[test]
fn new_panels_selected_transactionally_and_never_recycle_the_undone_id() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = tmp.path().join("studio.sqlite");
    let mut gui = Store::open(&db)?;
    let cli = Store::open(&db)?;
    assert!(gui.snapshot()?.board.scenes().is_empty());
    let (one, token) = gui.comic_edit(0, ComicEdit::AddPanel, Origin::Gui)?;
    assert_eq!(one.selected_story_note(), Some((1, 1, "")));
    let first = one.board.panel_id(0, 0).unwrap();
    assert!(first.starts_with("shot-"));
    assert_eq!(cli.snapshot()?.board.panel_id(0, 0).unwrap(), first);
    let (none, _) = gui.comic_edit(
        one.version,
        ComicEdit::Undo {
            target: token.unwrap(),
        },
        Origin::Gui,
    )?;
    assert!(none.board.scenes().is_empty());
    assert!(none.text.selected.is_none());
    let (two, _) = gui.comic_edit(none.version, ComicEdit::AddPanel, Origin::Gui)?;
    let second = two.board.panel_id(0, 0).unwrap();
    assert_ne!(second, first);
    assert!(
        gui.comic_edit(
            two.version,
            ComicEdit::Select {
                scene: 1,
                panel: 1,
                id: first
            },
            Origin::Gui
        )
        .is_err()
    );
    drop(gui);
    drop(cli);
    let reopened = Store::open(&db)?.snapshot()?;
    assert_eq!(reopened.board.panel_id(0, 0).unwrap(), second);
    assert_eq!(reopened.selected_story_note(), Some((1, 1, "")));
    Ok(())
}

#[test]
fn gui_and_agent_share_bubbles_notes_and_exact_undo_without_touching_prompt_or_other_panels()
-> Result<()> {
    let tmp = tempfile::tempdir()?;
    let db = tmp.path().join("storyboard.sqlite");
    let mut gui = Store::open(&db)?;
    let mut agent = Store::open(&db)?;
    let (a, _) = gui.comic_edit(0, ComicEdit::AddPanel, Origin::Gui)?;
    let first = a.board.panel_id(0, 0).unwrap();
    let (b, _) = gui.comic_edit(a.version, ComicEdit::AddPanel, Origin::Gui)?;
    let second = b.board.panel_id(0, 1).unwrap();
    let c = agent.apply(
        b.version,
        Command::Note {
            scene: 1,
            panel: 2,
            text: "中文 · 雨".into(),
        },
        Origin::Agent,
    )?;
    assert!(
        gui.comic_edit(
            b.version,
            ComicEdit::SaveNote {
                id: second.clone(),
                text: "过期".into()
            },
            Origin::Gui
        )
        .is_err()
    );
    assert!(
        gui.comic_edit(
            c.version,
            ComicEdit::SaveNote {
                id: first,
                text: "串格".into()
            },
            Origin::Gui
        )
        .is_err()
    );
    let (d, _) = gui.comic_edit(
        c.version,
        ComicEdit::AddBubble {
            id: second.clone(),
            text: "ありがとう".into(),
        },
        Origin::Gui,
    )?;
    let (e, undo) = gui.comic_edit(
        d.version,
        ComicEdit::MoveBubble {
            id: second.clone(),
            index: 0,
            up: true,
        },
        Origin::Gui,
    )?;
    assert_eq!(agent.snapshot()?.board.panel_canvas(0, 1)?.boxes[0].y, 155);
    let (f, _) = gui.comic_edit(
        e.version,
        ComicEdit::Undo {
            target: undo.unwrap(),
        },
        Origin::Gui,
    )?;
    assert_eq!(f.selected_story_note(), Some((1, 2, "中文 · 雨")));
    assert_eq!(f.board.panel_canvas(0, 1)?.boxes[0].y, 180);
    assert_eq!(f.board.panel_canvas(0, 1)?.boxes[0].text, "ありがとう");
    assert!(f.board.panel_canvas(0, 0)?.boxes.is_empty());
    assert!(
        gui.comic_edit(
            f.version,
            ComicEdit::MoveBubble {
                id: second,
                index: 5,
                up: true
            },
            Origin::Gui
        )
        .is_err()
    );
    let writer = agent.apply(
        f.version,
        Command::Prompt {
            positive: "keep".into(),
            negative: "".into(),
        },
        Origin::Agent,
    )?;
    assert!(
        gui.comic_edit(
            writer.version,
            ComicEdit::Undo {
                target: writer.version
            },
            Origin::Gui
        )
        .is_err()
    );
    assert_eq!(gui.snapshot()?.text.positive, "keep");
    drop(gui);
    drop(agent);
    let reopen = Store::open(&db)?.snapshot()?;
    assert_eq!(reopen.board.panel_canvas(0, 1)?.boxes[0].y, 180);
    assert_eq!(reopen.selected_story_note(), Some((1, 2, "中文 · 雨")));
    Ok(())
}

#[test]
fn legacy_board_reads_without_rewrite_and_moves_only_the_requested_box() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut s = Store::open(&tmp.path().join("storyboard.sqlite"))?;
    let legacy = serde_json::from_str(r#"{"scenes":[{"panels":[""]}]}"#)?;
    let state = s.replace_board(0, legacy, Origin::Cli)?;
    let id = state.board.panel_id(0, 0).unwrap();
    assert_eq!(id, "legacy-1-1");
    let (state, _) = s.comic_edit(
        state.version,
        ComicEdit::Select {
            scene: 1,
            panel: 1,
            id: id.clone(),
        },
        Origin::Gui,
    )?;
    let (state, _) = s.comic_edit(
        state.version,
        ComicEdit::AddBubble {
            id: id.clone(),
            text: "甲".into(),
        },
        Origin::Gui,
    )?;
    let (state, _) = s.comic_edit(
        state.version,
        ComicEdit::AddBubble {
            id: id.clone(),
            text: "乙".into(),
        },
        Origin::Gui,
    )?;
    let (state, _) = s.comic_edit(
        state.version,
        ComicEdit::MoveBubble {
            id,
            index: 1,
            up: false,
        },
        Origin::Gui,
    )?;
    let canvas = state.board.panel_canvas(0, 0)?;
    assert_eq!((canvas.boxes[0].y, canvas.boxes[1].y), (180, 205));
    Ok(())
}

#[test]
fn selection_write_failure_does_not_leave_an_added_panel_or_partial_events() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("studio.sqlite");
    let mut gui = Store::open(&path)?;
    let injector = rusqlite::Connection::open(path).map_err(std::io::Error::other)?;
    injector
        .execute_batch(
            "CREATE TRIGGER reject_select BEFORE INSERT ON events
         WHEN json_extract(NEW.event,'$.change.edit.op') = 'select'
         BEGIN SELECT RAISE(ABORT, 'synthetic selection write failure'); END;",
        )
        .map_err(std::io::Error::other)?;
    assert!(gui.comic_edit(0, ComicEdit::AddPanel, Origin::Gui).is_err());
    assert_eq!(gui.snapshot()?.version, 0);
    assert!(gui.snapshot()?.board.scenes().is_empty());
    assert!(gui.events(0)?.is_empty());
    Ok(())
}

#[test]
fn corrupted_imported_ids_are_rejected_before_replacing_a_healthy_board() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut db = Store::open(&tmp.path().join("studio.sqlite"))?;
    let (valid, _) = db.comic_edit(0, ComicEdit::AddPanel, Origin::Gui)?;
    let mut malformed = serde_json::to_value(&valid.board)?;
    malformed["scenes"][0]["panel_ids"]["0"] = serde_json::Value::String("malformed".into());
    let malformed = serde_json::from_value(malformed)?;
    assert!(
        db.replace_board(valid.version, malformed, Origin::Cli)
            .is_err()
    );
    assert_eq!(db.snapshot()?.board, valid.board);
    assert_eq!(db.snapshot()?.version, valid.version);
    Ok(())
}
