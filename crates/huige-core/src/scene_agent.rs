//! Ask a configured text API for an append-only proposal for one scene.
use crate::storyboard::{MAX_PANELS, Storyboard};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{io, time::Duration};

const MAX_NEW: usize = 12;
const MAX_DETAIL: usize = 1_500;
const MAX_TASK: usize = 4_000;
const MAX_CONTEXT: usize = 48_000;
const MAX_RESPONSE: usize = 160_000;
const SYSTEM: &str = include_str!("../prompts/scene-planner.zh-CN.md");

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SceneSnapshot {
    pub(crate) index: usize,
    pub(crate) notes: Vec<String>,
}
impl SceneSnapshot {
    pub fn scene_number(&self) -> usize { self.index + 1 }
    pub fn existing_count(&self) -> usize { self.notes.len() }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenePlan {
    pub(crate) source: SceneSnapshot,
    pub(crate) additions: Vec<String>,
}
impl ScenePlan {
    pub fn source(&self) -> &SceneSnapshot { &self.source }
    pub fn additions(&self) -> &[String] { &self.additions }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenePlanReceipt(pub(crate) ScenePlan);
impl ScenePlanReceipt {
    pub fn plan(&self) -> &ScenePlan { &self.0 }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal { panels: Vec<Panel> }
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel { note: String }

pub fn parse_proposal(snapshot: SceneSnapshot, text: &str) -> io::Result<ScenePlan> {
    let text = text.trim();
    // Some local chat models fence an otherwise valid JSON response.
    let text = text.strip_prefix("```json").or_else(|| text.strip_prefix("```"))
        .and_then(|body| body.strip_suffix("```")).unwrap_or(text).trim();
    let Proposal { panels } = serde_json::from_str(text).map_err(|_| invalid("模型没有返回有效的分镜提案，请重试"))?;
    if panels.is_empty() || panels.len() > MAX_NEW || snapshot.notes.len() + panels.len() > MAX_PANELS {
        return Err(invalid("模型须提出 1–12 个新分镜，且不得超过本幕容量"));
    }
    let mut additions = Vec::with_capacity(panels.len());
    for panel in panels {
        let note = panel.note.trim();
        if note.is_empty() || note.chars().count() > MAX_DETAIL ||
            note.chars().any(|c| c.is_control() && !matches!(c,'\n'|'\r'|'\t')) {
            return Err(invalid("模型返回了空白、过长或无效的分镜备注"));
        }
        additions.push(note.to_owned());
    }
    Ok(ScenePlan { source: snapshot, additions })
}

pub fn request_plan(board: &Storyboard, scene: usize, port: u16, model: &str, task: &str) -> io::Result<ScenePlan> {
    let snapshot = board.scene_snapshot(scene)?;
    request_from_snapshot(snapshot, port, model, task)
}

pub fn request_from_snapshot(snapshot: SceneSnapshot, port: u16, model: &str, task: &str) -> io::Result<ScenePlan> {
    if port == 0 { return Err(invalid("无效的本机端口")); }
    let url = zed_reqwest::Url::parse(&format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .map_err(|_| invalid("无效的本机端口"))?;
    request_at(snapshot, url, None, model, task)
}

fn api_endpoint(base: &str) -> io::Result<zed_reqwest::Url> {
    let mut url = zed_reqwest::Url::parse(base.trim()).map_err(|_| invalid("请输入有效的 HTTPS API 地址"))?;
    if url.scheme() != "https" || url.host_str().is_none() ||
        !url.username().is_empty() || url.password().is_some() ||
        url.query().is_some() || url.fragment().is_some() {
        return Err(invalid("API 地址必须用 HTTPS，不能内嵌凭证、查询或片段"));
    }
    let path = url.path().trim_end_matches('/');
    let path = if path.ends_with("/chat/completions") { path.to_owned() }
        else { format!("{path}/chat/completions") };
    url.set_path(&path);
    Ok(url)
}

pub fn request_api_plan(snapshot: SceneSnapshot, base: &str, key: &str, model: &str, task: &str)
    -> io::Result<ScenePlan>
{
    let url = api_endpoint(base)?;
    let key = key.trim();
    if key.is_empty() || key.len() > 2_048 || !key.bytes().all(|b| (33..=126).contains(&b)) {
        return Err(invalid("请填写有效的 API Key"));
    }
    request_at(snapshot, url, Some(key), model, task)
}

fn request_at(snapshot: SceneSnapshot, url: zed_reqwest::Url, key: Option<&str>, model: &str, task: &str)
    -> io::Result<ScenePlan>
{
    let model = model.trim();
    let task = task.trim();
    if model.is_empty() || model.len() > 160 || model.chars().any(char::is_control) {
        return Err(invalid("请填写有效的对话模型 ID"));
    }
    if task.is_empty() || task.chars().count() > MAX_TASK {
        return Err(invalid("请填写创作任务（最多 4000 字）"));
    }
    let context = json!({
        "scene_number": snapshot.scene_number(),
        "existing_notes": &snapshot.notes,
        "task": task,
    }).to_string();
    if context.len() > MAX_CONTEXT { return Err(invalid("这幕备注过长；请缩短备注后再试")); }
    let body = json!({
        "model": model,
        "stream": false,
        "messages": [
            {"role":"system", "content": SYSTEM},
            {"role":"user", "content": context},
        ],
    }).to_string();
    // No redirects: never forward the configured key or project data to a different host.
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all()
        .build().map_err(|_| invalid("无法启动模型 API 连接"))?;
    let text = runtime.block_on(async move {
        let client = zed_reqwest::Client::builder()
            .no_proxy().redirect_policy(zed_reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(90))
            .build().map_err(|_| invalid("无法初始化模型 API 连接"))?;
        let request = client.post(url).header("content-type","application/json").body(body);
        let request = if let Some(key) = key { request.bearer_auth(key) } else { request };
        let mut response = request.send().await.map_err(|error| invalid(if error.is_timeout() {
                "模型 API 响应超时"
            } else {
                "连不上模型 API，请检查 HTTPS 地址和网络"
            }))?;
        if !response.status().is_success() {
            return Err(io::Error::other(format!("模型 API 返回 HTTP {}，请检查 Key、模型 ID、额度或服务状态", response.status().as_u16())));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| invalid("模型 API 回复中断"))? {
            if bytes.len().saturating_add(chunk.len()) > MAX_RESPONSE { return Err(invalid("模型 API 回复过大")); }
            bytes.extend_from_slice(&chunk);
        }
        let result: Value = serde_json::from_slice(&bytes).map_err(|_| invalid("模型 API 回复不是 JSON"))?;
        result.pointer("/choices/0/message/content").and_then(Value::as_str).map(str::to_owned)
            .ok_or_else(|| invalid("模型 API 没有返回文字提案"))
    })?;
    parse_proposal(snapshot, &text)
}

fn invalid(message: &'static str) -> io::Error { io::Error::new(io::ErrorKind::InvalidInput, message) }

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::{BufRead, BufReader, Read, Write}, net::TcpListener, thread};

    #[test]
    fn only_structured_new_notes_are_accepted_and_never_written_by_the_model() {
        let mut board = Storyboard::default();
        board.add_scene().unwrap();
        board.add_scene().unwrap();
        board.set_note(0,0,"原对白不能动".into()).unwrap();
        board.set_note(1,0,"另一个场景".into()).unwrap();
        let before = board.clone();
        let snapshot = board.scene_snapshot(0).unwrap();
        assert!(parse_proposal(snapshot.clone(),r#"{"panels":[{"note":"近景","overwrite":true}]}"#).is_err());
        let plan = parse_proposal(snapshot,r#"{"panels":[{"note":"近景"},{"note":"车灯扫过"}]}"#).unwrap();
        assert_eq!(board, before);
        let receipt = board.apply_scene_plan(&plan).unwrap();
        assert_eq!(board.scenes()[0].panels, ["原对白不能动","近景","车灯扫过"]);
        assert!(board.apply_scene_plan(&plan).is_err());
        board.set_note(1,0,"用户编辑了别的幕".into()).unwrap();
        board.undo_scene_plan(&receipt).unwrap();
        assert_eq!(board.scenes()[0].panels, ["原对白不能动"]);
        assert_eq!(board.scenes()[1].panels, ["用户编辑了别的幕"]);
        let receipt = board.apply_scene_plan(&plan).unwrap();
        board.set_note(0,1,"用户随后改了分镜".into()).unwrap();
        assert!(board.undo_scene_plan(&receipt).is_err());
        assert_eq!(board.scenes()[0].panels[1],"用户随后改了分镜");
    }

    #[test]
    fn confirmed_plan_and_undo_round_trip_through_sqlite() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("draft.sqlite");
        let empty = Storyboard::default();
        let mut started = empty.clone();
        started.add_scene().unwrap();
        started.save(&path,&empty).unwrap();
        let plan = parse_proposal(started.scene_snapshot(0).unwrap(),r#"{"panels":[{"note":"窗外下雨"}]}"#).unwrap();
        let mut applied = started.clone();
        let receipt = applied.apply_scene_plan(&plan).unwrap();
        applied.save(&path,&started).unwrap();
        let mut restored = Storyboard::load(&path).unwrap();
        assert_eq!(restored.scenes()[0].panels,["","窗外下雨"]);
        restored.undo_scene_plan(&receipt).unwrap();
        assert!(restored.save(&path,&started).is_err());
        restored.save(&path,&applied).unwrap();
        assert_eq!(Storyboard::load(&path).unwrap(),started);
    }

    #[test]
    fn endpoint_requires_https_and_normalizes_base_or_full_chat_route() {
        for bad in ["http://example.test/v1","https://user:pass@example.test/v1",
            "https://example.test/v1?token=x","https://example.test/v1#fragment","file:///secret"] {
            assert!(api_endpoint(bad).is_err());
        }
        for base in ["https://example.test/custom/v1/","https://example.test/custom/v1/chat/completions"] {
            assert_eq!(api_endpoint(base).unwrap().as_str(),"https://example.test/custom/v1/chat/completions");
        }
    }

    #[test]
    fn a_local_http_round_trip_sends_only_the_selected_scene() {
        let listener = TcpListener::bind(("127.0.0.1",0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let mock = thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(4))).unwrap();
            let mut reader = BufReader::new(&mut socket);
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            assert!(line.starts_with("POST /v1/chat/completions "));
            let mut length = 0;
            let mut authenticated = false;
            loop {
                line.clear();
                assert_ne!(reader.read_line(&mut line).unwrap(),0);
                if line == "\r\n" { break; }
                authenticated |= line.trim_end().eq_ignore_ascii_case("authorization: Bearer mock-test-key");
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
            }
            assert!(authenticated);
            let mut request = vec![0;length];
            reader.read_exact(&mut request).unwrap();
            let payload: Value = serde_json::from_slice(&request).unwrap();
            let input = payload.pointer("/messages/1/content").unwrap().as_str().unwrap();
            assert!(input.contains("只有选中内容"));
            assert!(!input.contains("另一幕的资料"));
            let response = json!({"choices":[{"message":{"content":"{\"panels\":[{\"note\":\"镜头拉近\"}]}"}}]}).to_string();
            write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",response.len(),response).unwrap();
        });
        let mut board = Storyboard::default();
        board.add_scene().unwrap();
        board.add_scene().unwrap();
        board.set_note(0,0,"只有选中内容".into()).unwrap();
        board.set_note(1,0,"另一幕的资料".into()).unwrap();
        let url = zed_reqwest::Url::parse(&format!("http://127.0.0.1:{port}/v1/chat/completions")).unwrap();
        let plan = request_at(board.scene_snapshot(0).unwrap(),url,Some("mock-test-key"),"mock-model","加一个近景").unwrap();
        mock.join().unwrap();
        assert_eq!(plan.additions(), ["镜头拉近"]);
        assert_eq!(board.scenes()[0].panels.len(),1);
    }
}
