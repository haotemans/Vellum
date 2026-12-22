//! Local stdio transport. Grants come only from process launch options.
use huige_core::{
    agent_tools::runtime::{self, Access, Mutation},
    storage::LocalStore,
    sync::{PromptPatch, Store},
};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const CURRENT: &str = "2025-11-25";
const MAX_LINE: u64 = 128 * 1024;

fn tools(access: Access) -> Vec<Value> {
    let mut tools = runtime::public_tools();
    let version = json!({"type":"string","pattern":"^(0|[1-9][0-9]{0,18})$"});
    let mut add = |name: &str,
                   description: &str,
                   properties: Value,
                   required: Value,
                   read: bool| {
        tools.push(json!({"name":name,"description":description,
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":read,"destructiveHint":!read,"openWorldHint":false}}));
    };
    if access != Access::Public {
        add(
            "huige_saved_prompt",
            "读取工作室已保存提示词、version 和 undoVersion，不含临时草稿。",
            json!({}),
            json!([]),
            true,
        );
    }
    if access == Access::Collaboration {
        add(
            "huige_prompt_changes",
            "从 after 版本读取增量。用 nextVersion 继续，reset 时以 snapshot 为准。",
            json!({"after":version}),
            json!(["after"]),
            true,
        );
        add(
            "huige_patch_prompt",
            "按已读版本保存提示词。省略保留，空字符串清空。冲突时重新读取并核对，不自动重试。",
            json!({"expectedVersion":version,"positive":{"type":"string","maxLength":6000},"negative":{"type":"string","maxLength":6000}}),
            json!(["expectedVersion"]),
            false,
        );
        add(
            "huige_undo_prompt",
            "撤销当前栈顶提示词。使用最新 version 和 undoVersion，可能撤销用户修改。",
            json!({"expectedVersion":version,"targetVersion":version}),
            json!(["expectedVersion", "targetVersion"]),
            false,
        );
    }
    tools
}
const INVALID: &str = "工具名称或参数无效";
fn version(v: &Value) -> Result<i64, &'static str> {
    let s = v.as_str().ok_or(INVALID)?;
    s.parse::<i64>()
        .ok()
        .filter(|v| *v >= 0 && v.to_string() == s)
        .ok_or(INVALID)
}
struct Session {
    access: Access,
    project: Option<(std::path::PathBuf, Store)>,
    seen: Option<i64>,
}
impl Session {
    fn new(access: Access) -> Self {
        Self {
            access,
            project: None,
            seen: None,
        }
    }
    fn call(&mut self, name: &str, args: &Value) -> Result<Value, &'static str> {
        let obj = args.as_object().ok_or(INVALID)?;
        if !matches!(
            name,
            "huige_saved_prompt"
                | "huige_prompt_changes"
                | "huige_patch_prompt"
                | "huige_undo_prompt"
        ) {
            return runtime::public_call(name, args);
        }
        let read = name == "huige_saved_prompt" && obj.is_empty();
        if read && self.access == Access::Saved {
            return Store::local_prompt_snapshot()
                .map(|p| json!(p))
                .map_err(|_| "尚无可读的已保存提示词");
        }
        if self.access != Access::Collaboration {
            return Err("未授权此项目操作");
        }
        let changes = name == "huige_prompt_changes" && obj.len() == 1;
        let root = LocalStore::default_root().ok_or("项目不可用")?;
        if self.project.is_none() && (read || changes) {
            self.project = Some((
                root.clone(),
                Store::open(&root.join("projects/storyboard.sqlite"))
                    .map_err(|_| "无法打开工作室")?,
            ));
        }
        let (bound, db) = self.project.as_mut().ok_or("请先读取项目快照")?;
        if *bound != root {
            return Err("数据目录已切换，请重启连接");
        }
        if read {
            let p = db.prompt_snapshot().map_err(|_| "读取失败")?;
            self.seen = Some(p.version);
            return Ok(json!(p));
        }
        if changes {
            let page = db
                .prompt_changes(version(&args["after"])?)
                .map_err(|_| "读取变更失败")?;
            self.seen = Some(page.snapshot.version);
            return Ok(json!(page));
        }
        let expected = version(&args["expectedVersion"])?;
        if self.seen != Some(expected) {
            return Err("请先读取对应版本的项目状态");
        }
        let action = match name {
            "huige_patch_prompt" => Mutation::Patch(
                serde_json::from_value::<PromptPatch>(args.clone()).map_err(|_| INVALID)?,
            ),
            "huige_undo_prompt" if obj.len() == 2 => Mutation::Undo {
                expected,
                target: version(&args["targetVersion"])?,
            },
            _ => return Err(INVALID),
        };
        let p = self
            .access
            .commit(db, action)
            .map_err(|err| match err.kind() {
                io::ErrorKind::WouldBlock => "版本冲突，请重新读取并核对修改",
                io::ErrorKind::InvalidInput => "字段无效或目标不再可撤销",
                _ => "操作失败，请重新读取项目状态",
            })?;
        self.seen = Some(p.version);
        Ok(json!(p))
    }
}
#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    New,
    Negotiated,
    Ready,
}
fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}
fn handle(req: &Value, phase: &mut Phase, session: &mut Session) -> Option<Value> {
    let id = &req["id"];
    let method = req["method"].as_str();
    if req["jsonrpc"] != "2.0"
        || method.is_none()
        || (!id.is_null() && !id.is_string() && !id.is_i64() && !id.is_u64())
    {
        return Some(error(&Value::Null, -32600, "Invalid Request"));
    }
    if req.get("id").is_none() {
        if method == Some("notifications/initialized") && *phase == Phase::Negotiated {
            *phase = Phase::Ready
        }
        return None;
    }
    let params = &req["params"];
    let result = match method? {
        "ping" => json!({}),
        "initialize" if *phase == Phase::New => {
            let Some(requested) = params["protocolVersion"].as_str() else {
                return Some(error(id, -32602, "Invalid params"));
            };
            let version = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => requested,
                _ => CURRENT,
            };
            *phase = Phase::Negotiated;
            json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":false}},"serverInfo":{"name":"huige","version":env!("CARGO_PKG_VERSION")}})
        }
        _ if *phase != Phase::Ready => return Some(error(id, -32002, "Not initialized")),
        "tools/list" => json!({"tools":tools(session.access)}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "Invalid params"));
            };
            let (failed, text) =
                match session.call(name, params.get("arguments").unwrap_or(&json!({}))) {
                    Ok(data) => (false, data.to_string()),
                    Err(msg) => (true, msg.to_owned()),
                };
            json!({"content":[{"type":"text","text":text}],"isError":failed})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(mut input: impl BufRead, mut output: impl Write, access: Access) -> io::Result<()> {
    let mut session = Session::new(access);
    let mut phase = Phase::New;
    let mut line = Vec::new();
    loop {
        line.clear();
        let n = input
            .by_ref()
            .take(MAX_LINE + 1)
            .read_until(b'\n', &mut line)?;
        if n == 0 {
            return Ok(());
        }
        if n as u64 > MAX_LINE {
            return Err(io::Error::other("MCP message too large"));
        }
        let response = match serde_json::from_slice(&line) {
            Ok(req) => handle(&req, &mut phase, &mut session),
            Err(_) => Some(error(&Value::Null, -32700, "Parse error")),
        };
        if let Some(message) = response {
            writeln!(output, "{message}")?;
            output.flush()?
        }
    }
}

#[test]
fn rpc_is_scoped_and_flushes_only_responses() {
    let req=br#"{"jsonrpc":"2.0","id":0,"method":"tools/list"}
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}
{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":2,"method":"tools/list"}
{"jsonrpc":"2.0","id":"3","method":"tools/call","params":{"name":"huige_search_styles","arguments":{"version":"5"}}}
{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"huige_saved_prompt"}}
"#;
    let mut out = Vec::new();
    serve(&req[..], &mut out, Access::Public).unwrap();
    let rows: Vec<Value> = out
        .lines()
        .map(|l| serde_json::from_str(&l.unwrap()).unwrap())
        .collect();
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[0]["error"]["code"], -32002);
    assert_eq!(rows[1]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(rows[2]["result"]["tools"].as_array().unwrap().len(), 2);
    assert_eq!(rows[3]["result"]["isError"], false);
    assert_eq!(rows[4]["result"]["isError"], true);
    assert!(runtime::public_call("huige_parse_prompt", &json!({"text":"a","path":"x"})).is_err());
    assert_eq!(tools(Access::Saved).len(), 3);
    for access in [Access::Public, Access::Saved] {
        for name in [
            "huige_patch_prompt",
            "huige_prompt_changes",
            "huige_undo_prompt",
        ] {
            assert!(
                Session::new(access)
                    .call(name, &json!({"expectedVersion":"0","allow":true}))
                    .is_err()
            );
        }
    }
    assert!(
        serve(
            &vec![b'a'; MAX_LINE as usize + 1][..],
            Vec::new(),
            Access::Public
        )
        .is_err()
    );
}
