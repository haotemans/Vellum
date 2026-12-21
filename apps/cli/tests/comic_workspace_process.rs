//! Actual CLI process + same Core entry used by the native comic workspace.
//! The temporary portable root contains only synthetic text and coordinates.
use huige_core::sync::{Origin, Store, comic_workspace::ComicEdit};
use serde_json::Value;
use std::{path::Path, process::Command};

#[test]
fn released_cli_shape_observes_real_panel_and_cannot_overwrite_a_stale_note() -> anyhow::Result<()>
{
    let tmp = tempfile::tempdir()?;
    let binary = Path::new(env!("CARGO_BIN_EXE_huige-cli"));
    let cli = tmp.path().join(binary.file_name().unwrap());
    std::fs::copy(binary, &cli)?;
    std::fs::write(tmp.path().join("portable.flag"), "synthetic")?;
    let mut gui = Store::open(&tmp.path().join("data/projects/storyboard.sqlite"))?;
    let (shot, _) = gui.comic_edit(0, ComicEdit::AddPanel, Origin::Gui)?;
    let id = shot.board.panel_id(0, 0).unwrap();
    let call = |args: &[&str]| Command::new(&cli).arg("agent").args(args).output();
    let read = call(&["snapshot"])?;
    assert!(
        read.status.success(),
        "{}",
        String::from_utf8_lossy(&read.stderr)
    );
    let snapshot: Value = serde_json::from_slice(&read.stdout)?;
    assert_eq!(snapshot["board"]["scenes"][0]["panel_ids"]["0"], id);
    assert_eq!(snapshot["text"]["selected"]["panel"], 1);
    let cmd = r#"{"op":"note","scene":1,"panel":1,"text":"CLI 新备注"}"#;
    let v = shot.version.to_string();
    let saved = call(&["apply", &v, cmd, "--approve"])?;
    assert!(
        saved.status.success(),
        "{}",
        String::from_utf8_lossy(&saved.stderr)
    );
    assert!(!call(&["apply", &v, cmd, "--approve"])?.status.success());
    assert!(
        gui.comic_edit(
            shot.version,
            ComicEdit::SaveNote {
                id: id.clone(),
                text: "GUI 旧稿".into()
            },
            Origin::Gui
        )
        .is_err()
    );
    let now = gui.snapshot()?;
    assert_eq!(now.selected_story_note(), Some((1, 1, "CLI 新备注")));
    let (bubble, _) = gui.comic_edit(
        now.version,
        ComicEdit::AddBubble {
            id,
            text: "山田さん".into(),
        },
        Origin::Gui,
    )?;
    let post: Value = serde_json::from_slice(&call(&["snapshot"])?.stdout)?;
    assert_eq!(post["version"], bubble.version);
    assert_eq!(
        post["board"]["scenes"][0]["canvases"]["0"]["boxes"][0]["text"],
        "山田さん"
    );
    Ok(())
}
