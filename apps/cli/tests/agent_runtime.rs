use huige_core::sync::{Origin, PromptPatch, Store, comic_workspace::ComicEdit};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Command, Stdio},
};

#[test]
fn mcp_shares_commits_with_host_without_a_window() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let src = Path::new(env!("CARGO_BIN_EXE_huige-cli"));
    let exe = dir.path().join(src.file_name().unwrap());
    std::fs::copy(src, &exe)?;
    std::fs::write(dir.path().join("portable.flag"), "test")?;
    let root = dir.path().join("data");
    assert_eq!(
        String::from_utf8(Command::new(&exe).arg("--data-dir").output()?.stdout)?.trim_end(),
        root.to_string_lossy()
    );
    let mut host = Store::open(&root.join("projects/storyboard.sqlite"))?;
    let mut child = Command::new(exe)
        .args(["mcp", "--allow-prompt-write", "--allow-studio-read", "--allow-comic-write", "--allow-image-review", "--allow-asset-mark"])
        .env_remove("DISPLAY")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap());
    let mut id = 0;
    let mut rpc = |method: &str, params: Value| -> Value {
        id += 1;
        let mut msg = json!({"jsonrpc":"2.0","method":method,"params":params});
        if !method.starts_with("notifications/") {
            msg["id"] = json!(id);
        }
        writeln!(input, "{}", msg).unwrap();
        if msg.get("id").is_none() {
            return Value::Null;
        }
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        let reply: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(reply["id"], id);
        reply["result"].clone()
    };
    rpc("initialize", json!({"protocolVersion":"2025-11-25"}));
    rpc("notifications/initialized", json!({}));
    assert_eq!(
        rpc("tools/list", json!({}))["tools"]
            .as_array()
            .unwrap()
            .len(),
        12
    );
    let mut call = |name: &str, args: Value| -> Option<Value> {
        let result = rpc("tools/call", json!({"name":name,"arguments":args}));
        if result["isError"] == true {
            return None;
        }
        Some(serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap())
    };
    let patch = json!({"expectedVersion":"0","positive":"light"});
    assert!(call("huige_patch_prompt", patch.clone()).is_none());
    assert_eq!(
        call("huige_saved_prompt", json!({})).unwrap()["version"],
        "0"
    );
    assert!(
        call(
            "huige_patch_prompt",
            json!({"expectedVersion":"0","positive":"x","origin":"gui"})
        )
        .is_none()
    );
    assert_eq!(call("huige_patch_prompt", patch).unwrap()["version"], "1");
    let page = host.prompt_changes(0)?;
    assert_eq!(page.snapshot.positive, "light");
    assert!(matches!(page.events[0].origin, Origin::Mcp));
    host.patch_prompt(
        PromptPatch {
            expected_version: 1,
            positive: None,
            negative: Some("blur".into()),
        },
        Origin::Gui,
    )?;
    assert!(
        call(
            "huige_patch_prompt",
            json!({"expectedVersion":"1","negative":"stale"})
        )
        .is_none()
    );
    let changes = call("huige_prompt_changes", json!({"after":"1"})).unwrap();
    assert_eq!(changes["events"][0]["origin"], "gui");
    assert_eq!(changes["snapshot"]["negative"], "blur");
    assert!(
        call(
            "huige_undo_prompt",
            json!({"expectedVersion":"2","targetVersion":"1"})
        )
        .is_none()
    );
    assert_eq!(
        call(
            "huige_undo_prompt",
            json!({"expectedVersion":"2","targetVersion":"2"})
        )
        .unwrap()["version"],
        "3"
    );
    assert_eq!(host.prompt_changes(2)?.events[0].undo_of, Some(2));
    assert_eq!(host.prompt_snapshot()?.negative, page.snapshot.negative);
    let version = host.snapshot()?.version;
    let (board, _) = host.comic_edit(version, ComicEdit::AddPanel, Origin::Gui)?;
    let panel_id = board.board.panel_id(0, 0).unwrap();
    let (board, _) = host.comic_edit(board.version,
        ComicEdit::SaveNote {id:panel_id.clone(), text:"same project".into()}, Origin::Gui)?;
    let panel = call("huige_read_selected_comic_panel", json!({})).unwrap();
    assert_eq!(panel["version"], board.version.to_string());
    assert_eq!(panel["panel"]["id"], panel_id);
    assert_eq!(panel["panel"]["note"], "same project");
    assert!(call("huige_read_selected_comic_panel", json!({"path":"other"})).is_none());
    assert_eq!(call("huige_list_assets", json!({"kind":"material"})).unwrap()["items"], json!([]));
    assert_eq!(host.snapshot()?.version, board.version);
    let args = json!({"expectedVersion":board.version.to_string(),"panelId":panel_id,"note":"MCP edit"});
    let saved = call("huige_save_selected_comic_note", args.clone()).unwrap();
    assert_eq!(saved["panel"]["note"], "MCP edit");
    assert_eq!(host.snapshot()?.selected_story_note().unwrap().2, "MCP edit");
    assert!(matches!(host.events(board.version)?[0].origin, Origin::Mcp));
    assert!(call("huige_save_selected_comic_note", args).is_none());
    let req = json!({"expectedVersion":saved["version"],"requestId":"isolated"});
    assert!(call("huige_request_image_review", req.clone()).is_none());
    call("huige_saved_prompt", json!({})).unwrap();
    assert_eq!(call("huige_request_image_review", req).unwrap()["status"], "pending");
    assert!(host.generation_changes("local-workbench","illustration",0)?.is_empty());
    drop(input);
    assert!(child.wait()?.success());
    Ok(())
}
