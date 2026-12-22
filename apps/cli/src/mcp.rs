//! Local stdio transport. Only an explicit host flag grants saved prompt access.
use huige_core::{
    artist_presets::{Version, matching},
    prompt_tokens::tokens,
    sync::Store,
};
use serde_json::{Value, json};
use std::io::{self, BufRead, Read, Write};

const CURRENT: &str = "2025-11-25";
const MAX_LINE: u64 = 128 * 1024;

fn tools(saved: bool) -> Vec<Value> {
    let mut tools = vec![
        json!({"name":"huige_search_styles","description":"搜索绘格内置 NovelAI 画师串，每页最多 12 条。","inputSchema":{"type":"object","properties":{"version":{"enum":["5","4.5"],"type":"string"},"query":{"type":"string","maxLength":256},"offset":{"type":"integer","minimum":0,"maximum":10000}},"required":["version"],"additionalProperties":false}}),
        json!({"name":"huige_parse_prompt","description":"解析传入的提示词片段及权重，偏移量为 UTF-16 单元。","inputSchema":{"type":"object","properties":{"text":{"type":"string","maxLength":4096}},"required":["text"],"additionalProperties":false}}),
    ];
    if saved {
        tools.push(json!({"name":"huige_saved_prompt","description":"读取本地工作室已保存的正负提示词及版本，不含未保存草稿。","inputSchema":{"type":"object","properties":{},"additionalProperties":false}}));
    }
    for t in &mut tools {
        t["annotations"] = json!({"readOnlyHint":true,"openWorldHint":false});
    }
    tools
}
fn call(name: &str, args: &Value, saved: bool) -> Result<Value, &'static str> {
    let invalid = "工具名称或参数无效";
    let obj = args.as_object().ok_or(invalid)?;
    match name {
        "huige_parse_prompt" if obj.len() == 1 => {
            let text = args["text"]
                .as_str()
                .filter(|s| s.chars().count() <= 4096)
                .ok_or(invalid)?;
            Ok(json!(tokens(text)))
        }
        "huige_search_styles"
            if obj
                .keys()
                .all(|k| matches!(k.as_str(), "version" | "query" | "offset")) =>
        {
            let version = match args["version"].as_str() {
                Some("5") => Version::V5,
                Some("4.5") => Version::V45,
                _ => return Err(invalid),
            };
            let query = match obj.get("query") {
                None => "",
                Some(q) => q
                    .as_str()
                    .filter(|s| s.chars().count() <= 256)
                    .ok_or(invalid)?,
            };
            let offset = match obj.get("offset") {
                None => 0,
                Some(i) => i.as_u64().filter(|&i| i <= 10000).ok_or(invalid)?,
            };
            let mut rows = matching(version, query).skip(offset as usize);
            let styles: Vec<_> = rows.by_ref().take(12).map(|p| &p.prompt).collect();
            Ok(json!({"styles":styles,"more":rows.next().is_some()}))
        }
        "huige_saved_prompt" if saved && obj.is_empty() => {
            let p = Store::local_prompt_snapshot().map_err(|_| "尚无可读的已保存提示词")?;
            Ok(json!({"version":p.version.to_string(),"positive":p.positive,"negative":p.negative}))
        }
        _ => Err(invalid),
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
fn handle(req: &Value, phase: &mut Phase, saved: bool) -> Option<Value> {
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
        "tools/list" => json!({"tools":tools(saved)}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return Some(error(id, -32602, "Invalid params"));
            };
            let (failed, text) =
                match call(name, params.get("arguments").unwrap_or(&json!({})), saved) {
                    Ok(data) => (false, data.to_string()),
                    Err(msg) => (true, msg.to_owned()),
                };
            json!({"content":[{"type":"text","text":text}],"isError":failed})
        }
        _ => return Some(error(id, -32601, "Method not found")),
    };
    Some(json!({"jsonrpc":"2.0","id":id,"result":result}))
}
pub fn serve(mut input: impl BufRead, mut output: impl Write, saved: bool) -> io::Result<()> {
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
            Ok(req) => handle(&req, &mut phase, saved),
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
    serve(&req[..], &mut out, false).unwrap();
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
    assert!(call("huige_parse_prompt", &json!({"text":"a","path":"x"}), false).is_err());
    assert_eq!(tools(true).len(), 3);
    assert!(serve(&vec![b'a'; MAX_LINE as usize + 1][..], Vec::new(), false).is_err());
}
