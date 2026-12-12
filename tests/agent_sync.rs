//! Each call runs in a fresh process, without a display or a user database.
#![cfg(target_os = "linux")]
use serde_json::{Value, json};
use std::process::Command;
#[test]
fn headless_selection_approval_and_cursor() {
    let dir = std::env::temp_dir().join(format!(
        "huige-cli-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let run = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_huige-gpui-poc"))
            .env("XDG_DATA_HOME", &dir)
            .env_remove("DISPLAY")
            .args(["agent"])
            .args(args)
            .output()
            .unwrap()
    };
    let read = |args: &[&str]| -> Value {
        let out = run(args);
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        serde_json::from_slice(&out.stdout).unwrap()
    };
    let tool = [
        "tool-call",
        r#"{"name":"read_selected_panel","arguments":{}}"#,
    ];
    assert!(!run(&tool).status.success());
    let select = r#"{"op":"select","selected":{"panel":3}}"#;
    assert!(!run(&["apply", "0", select]).status.success());
    assert_eq!(read(&["snapshot"])["version"], 0);
    read(&["apply", "0", select, "--approve"]);
    read(&[
        "apply",
        "1",
        r#"{"op":"dialogue","panel":3,"text":"雨停了"}"#,
        "--approve",
    ]);
    assert_eq!(
        read(&tool),
        json!({"status":"panel","panel":3,"revision":1,"text":"雨停了"})
    );
    assert_eq!(read(&["events", "1"])["version"], 2);
    assert!(
        !run(&["apply", "1", r#"{"op":"undo"}"#, "--approve"])
            .status
            .success()
    );
    assert_eq!(read(&["snapshot"])["version"], 2);
    std::fs::remove_dir_all(dir).unwrap();
}
