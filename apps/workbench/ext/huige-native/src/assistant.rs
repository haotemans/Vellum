//! Illustration tools produce proposals only. The editor owns the versioned commit.
use super::*;
use huige_core::sync::activity::{Activity, now_ms};
use serde_json::Value;
use std::cell::Cell;
struct Meter<'a> {
    chat: huige_provider::ChatCompletions<'a>,
    tokens: Cell<Option<u64>>,
    tools: Cell<u32>,
    turns: Cell<u32>,
}
impl huige_provider::ToolProvider for Meter<'_> {
    fn turn(&self, model: &str, messages: &[Value], tools: &[Value]) -> io::Result<Value> {
        self.turns.set(self.turns.get() + 1);
        let result = self.chat.measured_turn(model, messages, tools);
        let usage = result.as_ref().ok().and_then(|v| v.1);
        self.tokens.set(
            self.tokens
                .get()
                .zip(usage)
                .and_then(|(a, b)| a.checked_add(b)),
        );
        let (message, _) = result?;
        if let Some(calls) = message.get("tool_calls").and_then(Value::as_array) {
            self.tools.set(self.tools.get() + calls.len() as u32);
        }
        Ok(message)
    }
}
use huige_agent::creation_task::{
    self, Conversation, ConversationScope, IllustrationSnapshot, TaskDraft, TaskTarget,
};

#[derive(Default)]
pub(super) struct Session {
    epoch: u64,
    scope: Option<ConversationScope>,
    history: Conversation,
    progress: Vec<String>,
}

#[derive(JsObject)]
pub struct AgentTask {
    pub instruction: String,
    pub project_version: Option<String>,
    pub model: String,
    pub novelai: bool,
    pub positive: String,
    pub negative: String,
    pub endpoint: String,
    pub chat_model: String,
}

#[derive(JsObject)]
pub struct AgentReply {
    pub text: String,
    pub positive: Option<String>,
    pub negative: Option<String>,
    pub steps: Vec<String>,
    pub undo_target: Option<String>,
    pub generation_review_version: Option<String>,
    pub panel_note_draft: Option<String>,
    pub asset_mark_draft: Option<String>,
}

#[test]
fn progress_is_incremental_and_resettable() {
    let mut session = Session::default();
    session
        .progress
        .extend(["one".to_owned(), "two".to_owned()]);
    assert_eq!(session.progress(1), vec!["two"]);
    assert!(session.progress(2).is_empty());
    session.reset();
    assert!(session.progress(1).is_empty());
}

impl Session {
    pub(super) fn reset(&mut self) {
        *self = Self {
            epoch: self.epoch + 1,
            ..Self::default()
        };
    }

    pub(super) fn progress(&self, after: usize) -> Vec<String> {
        self.progress.get(after..).unwrap_or_default().to_vec()
    }

    pub(super) fn outcome(&mut self, applied: bool) {
        self.history.record_outcome(if applied {
            "用户已采用"
        } else {
            "用户未采用"
        });
    }
}

pub(super) async fn ask(this: Instance<Studio>, task: AgentTask) -> Result<AgentReply, String> {
    let session = this.with(|s| s.agent.clone());
    let (epoch, history) = {
        let mut state = session.lock().map_err(|_| "会话不可用")?;
        state.epoch += 1;
        state.progress.clear();
        let scope = ConversationScope::new(
            &task.endpoint,
            &task.chat_model,
            0,
            &TaskTarget::Chat(task.model.clone()),
        );
        let Session {
            scope: active,
            history,
            ..
        } = &mut *state;
        scope.bind(active, history);
        (state.epoch, state.history.clone())
    };
    let (key, head, previous, studio_root) = run(this, {
        let version = task.project_version.clone();
        let endpoint = task.endpoint.clone();
        let model = task.chat_model.clone();
        move |ws| {
            if ws.scratch.is_some() {
                return Err(Error::new(ErrorKind::InvalidInput, "测试工作区不联网"));
            }
            let key =
                api_config::chat_key(&ws.data_root()?, &ws.session_secrets, &endpoint, &model)?;
            let Some(version) = version else {
                return Ok((key, None, None, None));
            };
            let store = ws.store()?;
            let head = store.prompt_snapshot()?;
            if head.version != revision(&version)? {
                return Err(Error::new(ErrorKind::WouldBlock, "项目已更新"));
            }
            let previous = match head.undo_version {
                Some(id) => store.prompt_revision(id)?.map(|r| r.before),
                None => None,
            };
            Ok((key, Some(head), previous, Some(ws.data_root()?)))
        }
    })
    .await?;
    blocking(move || {
        let binding = head
            .as_ref()
            .map(|p| (p.version, p.undo_version.filter(|_| previous.is_some())));
        let (positive, negative) = match head {
            Some(p) => (
                p.positive,
                if task.novelai {
                    p.negative
                } else {
                    String::new()
                },
            ),
            None => (task.positive, task.negative),
        };
        let target = TaskTarget::Illustration(IllustrationSnapshot {
            model: if task.novelai { "NovelAI" } else { "Natural" }.into(),
            positive,
            negative,
        });
        let meter = Meter {
            chat: huige_provider::ChatCompletions::new(&task.endpoint, &key).map_err(message)?,
            tokens: Cell::new(Some(0)),
            tools: Cell::new(0),
            turns: Cell::new(0),
        };
        let start = std::time::Instant::now();
        let at = now_ms();
        let result = creation_task::run_studio_dialogue(
            target,
            binding,
            studio_root.as_deref(),
            &meter,
            &task.chat_model,
            &task.instruction,
            &history,
            || session.lock().map_or(true, |s| s.epoch != epoch),
            |step| {
                if let Ok(mut s) = session.lock()
                    && s.epoch == epoch
                {
                    s.progress.push(step);
                }
            },
        );
        if meter.turns.get() > 0
            && let Some(root) = LocalStore::default_root()
            && let Ok(db) = Activity::open(&root)
        {
            let status = match result.as_ref().map(|r| &r.draft) {
                Ok(TaskDraft::Reply(_)) => "回复",
                Ok(_) => "提案",
                Err(_) => "未完成",
            };
            let _ = db.record_agent(
                at,
                start.elapsed().as_millis() as u64,
                &task.chat_model,
                status,
                meter.tools.get(),
                meter.tokens.get(),
            );
        }
        let result =
            result.map_err(|_| String::from("任务未完成，请检查对话接口、模型和工具调用支持"))?;
        let mut state = session.lock().map_err(|_| "会话不可用")?;
        if state.epoch != epoch {
            return Err("任务已停止".to_owned());
        }
        let mut undo_target = None;
        let mut generation_review_version = None;
        let mut panel_note_draft = None;
        let mut asset_mark_draft = None;
        let (text, positive, negative) = match result.draft {
            TaskDraft::UndoPrompt(id) => {
                let before = previous.ok_or_else(|| String::from("撤销目标不可用"))?;
                undo_target = Some(id.to_string());
                (
                    format!("建议撤销第 {id} 版提示词修改"),
                    Some(before.positive),
                    Some(before.negative),
                )
            }
            TaskDraft::Reply(text) => (text, None, None),
            TaskDraft::ReviewPanelNote(draft) => {
                panel_note_draft = Some(draft.to_string());
                ("请核对分镜备注，确认后才会保存。".into(), None, None)
            }
            TaskDraft::ReviewAssetMark(draft) => {
                asset_mark_draft = Some(draft.to_string());
                ("请核对作品收藏和评分，确认后才会保存。".into(), None, None)
            }
            TaskDraft::ReviewImage(version) => {
                generation_review_version = Some(version.to_string());
                ("已申请生图，请查看工作台的处理结果。".into(), None, None)
            }
            TaskDraft::Illustration {
                positive, negative, ..
            } => (
                "提示词提案".into(),
                Some(positive),
                negative.filter(|_| task.novelai),
            ),
            _ => return Err("提案超出当前插画范围".to_owned()),
        };
        let answer = if undo_target.is_some() {
            text.clone()
        } else {
            match &positive {
                Some(p) => format!(
                    "待确认提案：{p}\n负向：{}",
                    negative.as_deref().unwrap_or("保持原样")
                ),
                None => text.clone(),
            }
        };
        state.history.push(task.instruction, answer);
        Ok(AgentReply {
            text,
            positive,
            negative,
            steps: state.progress.clone(),
            undo_target,
            generation_review_version,
            panel_note_draft,
            asset_mark_draft,
        })
    })
    .await
    .map_err(|_| "会话中断".to_owned())?
}
