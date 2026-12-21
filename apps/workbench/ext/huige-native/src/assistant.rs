//! Illustration tools produce proposals only. The editor owns the versioned commit.
use super::*;
use huige_agent::creation_task::{self, Conversation, ConversationScope, IllustrationSnapshot, TaskDraft, TaskTarget};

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
}

impl Session {
    pub(super) fn reset(&mut self) {
        *self = Self { epoch: self.epoch + 1, ..Self::default() };
    }

    pub(super) fn progress(&self) -> Vec<String> {
        self.progress.clone()
    }

    pub(super) fn outcome(&mut self, applied: bool) {
        self.history.record_outcome(if applied { "用户已采用" } else { "用户未采用" });
    }
}

pub(super) async fn ask(this: Instance<Studio>, task: AgentTask) -> Result<AgentReply, String> {
    let session = this.with(|s| s.agent.clone());
    let (epoch, history) = {
        let mut state = session.lock().map_err(|_| "会话不可用")?;
        state.epoch += 1;
        state.progress.clear();
        let scope = ConversationScope::new(&task.endpoint, &task.chat_model, 0, &TaskTarget::Chat(task.model.clone()));
        let Session { scope: active, history, .. } = &mut *state;
        scope.bind(active, history);
        (state.epoch, state.history.clone())
    };
    let key = run(this, {
        let endpoint = task.endpoint.clone();
        let model = task.chat_model.clone();
        move |ws| {
            if ws.scratch.is_some() { return Err(Error::new(ErrorKind::InvalidInput, "测试工作区不联网")); }
            api_config::chat_key(&ws.data_root()?, &ws.session_secrets, &endpoint, &model)
        }
    }).await?;
    blocking(move || {
        let target = TaskTarget::Illustration(IllustrationSnapshot {
            model: if task.novelai { "NovelAI" } else { "Natural" }.into(),
            positive: task.positive,
            negative: task.negative,
        });
        let result = creation_task::chat(target, &task.endpoint, &key, &task.chat_model,
            &task.instruction, &history,
            || session.lock().map_or(true, |s| s.epoch != epoch),
            |step| {
                if let Ok(mut s) = session.lock() && s.epoch == epoch { s.progress.push(step); }
            }).map_err(|_| String::from("任务未完成，请检查对话接口、模型和工具调用支持"))?;
        let mut state = session.lock().map_err(|_| "会话不可用")?;
        if state.epoch != epoch { return Err("任务已停止".to_owned()); }
        let (text, positive, negative) = match result.draft {
            TaskDraft::Reply(text) => (text, None, None),
            TaskDraft::Illustration { positive, negative, .. } => {
                ("提示词提案".into(), Some(positive), negative.filter(|_| task.novelai))
            }
            _ => return Err("提案超出当前插画范围".to_owned()),
        };
        let answer = match &positive {
            Some(p) => format!("待确认提案：{p}\n负向：{}", negative.as_deref().unwrap_or("保持原样")),
            None => text.clone(),
        };
        state.history.push(task.instruction, answer);
        Ok(AgentReply { text, positive, negative, steps: state.progress.clone() })
    }).await.map_err(|_| "会话中断".to_owned())?
}
