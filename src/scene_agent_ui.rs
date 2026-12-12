use crate::{Studio, theme, workspace::Workspace};
use gpui::{App, Context, Div, Entity, SharedString, Subscription, WeakEntity, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use huige_agent::creation_task::{IllustrationSnapshot, TaskDraft, TaskResult, TaskTarget, run_with_progress};
use huige_core::{creation_journal,scene_plan::ScenePlanReceipt,storage::LocalStore};
use std::{sync::{Arc, atomic::{AtomicBool, Ordering},mpsc},time::Duration,path::PathBuf};

pub(crate) struct SceneAgent {
    endpoint: Entity<InputState>,
    key: Entity<InputState>,
    _endpoint_change: Subscription,
    model: Entity<InputState>,
    task: Entity<InputState>,
    working: bool,
    running_target: Option<String>,
    pending: Option<TaskResult>,
    cancel: Option<Arc<AtomicBool>>,
    prompt_receipt: Option<(IllustrationSnapshot, IllustrationSnapshot)>,
    receipt: Option<ScenePlanReceipt>,
    notice: Option<SharedString>,
    timeline: Vec<String>,
    journal_path:Option<PathBuf>,
    journal_error:bool,
}
impl SceneAgent {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let endpoint = cx.new(|cx| InputState::new(window,cx).placeholder("https://你的 API 地址/v1"));
        let key = cx.new(|cx| InputState::new(window,cx).masked(true).placeholder("API Key · 不保存到磁盘"));
        let clear_key = key.clone();
        let endpoint_change = cx.subscribe_in(&endpoint,window,move |state,_,event,window,cx| {
            if matches!(event,InputEvent::Change) {
                clear_key.update(cx,|input,cx| input.set_value("",window,cx));
                state.pending = None;
                cx.notify();
            }
        });
        let journal_path=LocalStore::default_root().map(|p|p.join("agent/creation-session.sqlite"));
        let history=journal_path.as_deref().map(creation_journal::load).transpose();
        let journal_error=history.is_err();
        Self {
            endpoint, key, _endpoint_change: endpoint_change,
            model: cx.new(|cx| InputState::new(window,cx).placeholder("API 的对话模型 ID")),
            task: cx.new(|cx| InputState::new(window,cx).auto_grow(2,4)
                .placeholder("例如：补三个分镜，保留角色服装和对白")),
            working: false, running_target: None, pending: None, cancel: None, prompt_receipt: None, receipt: None, notice: None, timeline:history.ok().flatten().unwrap_or_default(),journal_path,journal_error,
        }
    }

    pub(crate) fn has_activity(&self) -> bool { self.working || self.pending.is_some() }

    pub(crate) fn toolbar_hint(&self) -> &'static str {
        if self.working { "Agent · 任务运行中" }
        else if self.pending.is_some() { "Agent · 提案待确认" }
        else { "Agent" }
    }

    fn remember(&mut self,line:String) {
        if let Some(p)=self.journal_path.as_deref() {
            if creation_journal::append(p,&line).is_err() { self.journal_error=true; }
        }
        self.timeline.push(line);
        let excess=self.timeline.len().saturating_sub(32);
        if excess>0 { self.timeline.drain(..excess); }
    }
}

impl Studio {
    pub(crate) fn render_agent_dock(&self, scene: Option<usize>, illustration: bool, height: f32, cx: &mut Context<Self>) -> Div {
        div().flex().flex_col().flex_shrink_0().h(px(height)).w_full().overflow_hidden()
            .bg(rgb(theme::SURFACE)).border_t_1().border_color(rgb(theme::BORDER))
            .child(div().flex().flex_shrink_0().items_center().justify_between().px_3().py_1()
                .child(div().text_sm().child(self.scene_agent.read(cx).toolbar_hint()))
                .child(div().flex().gap_1()
                    .child(Button::new("agent-local-tools").ghost().small().label("内置工具")
                        .on_click(cx.listener(|this, _, window, cx| this.open_local_agent_tools(window, cx))))
                    .child(Button::new("agent-collapse").ghost().small().label("收起")
                        .on_click(cx.listener(|this, _, _, cx| { this.agent_dock_open = false; cx.notify(); })))))
            .child(div().id("agent-dock-scroll").flex_1().min_h_0().w_full().overflow_y_scroll().px_3().pb_2()
                .child(panel(&self.scene_agent, &cx.weak_entity(), scene, illustration, cx)))
    }

    fn illustration_prompt_snapshot(&self, cx: &App) -> std::io::Result<IllustrationSnapshot> {
        if self.workspace != Workspace::Illustration {
            return Err(std::io::Error::other("请回到插画工作区"));
        }
        let model = self.model.read(cx).selected_value().copied()
            .ok_or_else(|| std::io::Error::other("请选择生图模型"))?;
        Ok(IllustrationSnapshot {model:model.into(),
            positive:self.prompt.read(cx).value().to_string(),
            negative:self.negative.read(cx).value().to_string()})
    }

    fn put_illustration_prompt(&mut self, next: &IllustrationSnapshot, window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<()> {
        self.storyboard.apply(crate::Command::Prompt { positive: next.positive.clone(), negative: next.negative.clone() },crate::Origin::Agent)?;
        self.prompt.update(cx,|input,cx| input.set_value(next.positive.clone(),window,cx));
        self.negative.update(cx,|input,cx| input.set_value(next.negative.clone(),window,cx));
        self.inspector = 0;
        cx.notify();
        Ok(())
    }

    fn ask_scene_agent(&mut self, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        if state.read(cx).has_activity() { return; }
        let input = (|| -> std::io::Result<_> {
            let snapshot = if self.workspace == Workspace::Illustration {
                TaskTarget::Illustration(self.illustration_prompt_snapshot(cx)?)
            } else if self.workspace == Workspace::Comic && self.can_leave_story_panel(cx) {
                TaskTarget::Comic(self.active_story_scene()?)
            } else {
                return Err(std::io::Error::other("请选中自建分镜并先保存备注，或切到插画"));
            };
            let agent = state.read(cx);
            Ok((snapshot, agent.endpoint.read(cx).value().to_string(),
                agent.key.read(cx).value().to_string(),
                agent.model.read(cx).value().to_string(), agent.task.read(cx).value().to_string()))
        })();
        let (snapshot, endpoint, key, model, task) = match input {
            Ok(input) => input,
            Err(error) => {
                state.update(cx, |view,cx| { view.notice = Some(error.to_string().into()); cx.notify(); });
                return;
            },
        };
        let target_label = match &snapshot {
            TaskTarget::Comic(scene) => {
                if let Err(error) = huige_agent::creation_task::check_scene_target(&task, scene.scene_number()) {
                    state.update(cx, |view,cx| { view.notice = Some(error.to_string().into()); cx.notify(); });
                    return;
                }
                format!("第 {:02} 幕", scene.scene_number())
            }
            TaskTarget::Illustration(_) => "插画提示词".to_owned(),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = cancel.clone();
        let delivery_token = cancel.clone();
        let task_summary=task.chars().take(160).collect::<String>();
        state.update(cx, |view,cx| {
            view.remember(format!("你：{task_summary}"));
            view.cancel = Some(cancel);
            view.working = true;
            view.running_target = Some(target_label);
            view.pending = None;
            view.notice = Some("正在执行任务，等待模型调用工具…".into());
            cx.notify();
        });
        let sent_endpoint = endpoint.clone();
        let sent_model = model.clone();
        let (send_step,receive_step)=mpsc::channel();
        let executor=cx.background_executor().clone();
        let job = cx.background_spawn(async move {
            run_with_progress(snapshot,&endpoint,&key,&model,&task,
                || token.load(Ordering::Relaxed), move |step| {let _=send_step.send(step);})
        });
        cx.spawn(async move |studio, cx| {
            loop {
                match receive_step.try_recv() {
                    Ok(step) => {let _=studio.update(cx,|_,cx|state.update(cx,|view,cx|{
                        view.remember(step);
                        cx.notify();
                    }));}
                    Err(mpsc::TryRecvError::Empty) => executor.timer(Duration::from_millis(130)).await,
                    Err(mpsc::TryRecvError::Disconnected)=>break,
                }
            }
            let result = job.await;
            let _ = studio.update(cx, |_,cx| state.update(cx, |view,cx| {
                view.working = false;
                view.running_target = None;
                view.cancel = None;
                if delivery_token.load(Ordering::Relaxed) {
                    view.pending = None;
                    view.notice = Some("任务已停止，未应用改动".into());
                    cx.notify();
                    return;
                }
                if view.endpoint.read(cx).value().as_ref() != sent_endpoint.as_str() ||
                    view.model.read(cx).value().as_ref() != sent_model.as_str() {
                    view.notice = Some("API 地址或模型已更改，未保留旧回复".into());
                    cx.notify();
                    return;
                }
                match result {
                    Ok(plan) => { view.pending = Some(plan); view.notice = None; },
                    Err(error) => {
                        view.remember(error.to_string());
                        view.notice = Some(error.to_string().into());
                    },
                }
                cx.notify();
            }));
        }).detach();
    }

    fn apply_pending_scene_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        let Some(result) = state.read(cx).pending.clone() else { return; };
        match result.draft {
            TaskDraft::Comic(plan) => {
                let result = self.commit_story_scene_plan(&plan,window,cx);
                state.update(cx, |view,cx| {
                    match result {
                        Ok(receipt) => {
                            view.pending = None;
                            view.receipt = Some(receipt);
                            let status=format!("已写回 {} 个分镜画布",plan.additions().len());
                            view.remember(status.clone());
                            view.notice = Some(status.into());
                        },
                        Err(error) => { view.notice = Some(error.to_string().into()); },
                    }
                    cx.notify();
                });
            }
            TaskDraft::Illustration {before,positive,negative} => {
                let result = self.illustration_prompt_snapshot(cx).and_then(|current| {
                    if current != before { return Err(std::io::Error::other("生图模型或提示词已修改，请重新生成提案")); }
                    let next = IllustrationSnapshot {model:before.model.clone(),positive,
                        negative:negative.unwrap_or_else(|| before.negative.clone())};
                    self.put_illustration_prompt(&next,window,cx)?;
                    Ok(next)
                });
                state.update(cx, |view,cx| {
                    match result {
                        Ok(next) => {
                            view.pending = None;
                            view.prompt_receipt = Some((before,next));
                            view.remember("提示词已应用，未出图".into());
                            view.notice = Some("提示词已应用，未出图".into());
                        },
                        Err(error) => { view.notice = Some(error.to_string().into()); },
                    }
                    cx.notify();
                });
            }
        }
    }

    fn undo_prompt_agent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        let Some((before,after)) = state.read(cx).prompt_receipt.clone() else { return; };
        let ok = self.illustration_prompt_snapshot(cx).is_ok_and(|now| now == after);
        let ok = ok && self.put_illustration_prompt(&before,window,cx).is_ok();
        state.update(cx,|view,cx| {
            view.notice = Some(if ok {
                view.prompt_receipt = None;
                "已复原提示词"
            } else { "提示词或模型已改变，未覆盖新内容" }.into());
            cx.notify();
        });
    }

    fn undo_applied_scene_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        let Some(receipt) = state.read(cx).receipt.clone() else { return; };
        let result = self.revert_story_scene_plan(&receipt,window,cx);
        state.update(cx, |view,cx| {
            match result {
                Ok(()) => { view.receipt = None; view.notice = Some("已撤销最近一次 Agent 新增".into()); },
                Err(error) => { view.notice = Some(error.to_string().into()); },
            }
            cx.notify();
        });
    }
}

fn panel(state: &Entity<SceneAgent>, studio: &WeakEntity<Studio>, scene: Option<usize>, illustration: bool, cx: &App) -> Div {
    let view = state.read(cx);
    let ask = studio.clone();
    let apply = studio.clone();
    let undo = studio.clone();
    let discard = state.clone();
    let stop = state.clone();
    let undo_prompt = studio.clone();
    let settings = div().flex().flex_col().gap_2()
        .child(Input::new(&view.endpoint).w_full())
        .child(div().flex().gap_2()
            .child(div().flex_1().min_w_0().child(Input::new(&view.key).w_full()))
            .child(div().flex_1().min_w_0().child(Input::new(&view.model).w_full())));
    div().flex().flex_col().gap_3()
        .child(div().text_sm().child(view.running_target.clone().map(|target| format!("执行中 · {target}")).unwrap_or_else(|| {
            if illustration { "目标 · 插画提示词".into() }
            else { scene.map_or_else(|| "选择自建分镜或打开插画，即可发起任务".to_owned(),|s| format!("目标 · 第 {:02} 幕",s+1)) }
        })))
        .child(settings)
        .child(div().text_xs().text_color(rgb(theme::MUTED)).child("启动后最多四轮请求；只在工具读取时发送当前幕或当前插画提示词，不上传图片。可能消耗 API 额度。"))
        .when(view.journal_error,|body|body.child(div().text_xs().child("本地任务记录暂不可写；当前任务仍可继续。")))
        .when(!view.timeline.is_empty(),|body|body.child(div().id("creation-task-timeline").max_h(px(160.)).overflow_y_scroll()
            .child(div().flex().flex_col().gap_1().children(view.timeline.iter().rev().map(|line|
                div().p_1().text_sm().child(line.clone()))))))
        .child(Input::new(&view.task).w_full())
        .when(!view.has_activity() && (scene.is_some() || illustration), |box_| box_.child(
            Button::new("scene-agent-ask").small().primary().label("用 API 执行任务")
                .on_click(move |_,_,cx| { let _ = ask.update(cx, |this,cx| this.ask_scene_agent(cx)); })))
        .children(view.notice.iter().map(|notice| div().text_sm().text_color(rgb(theme::MUTED)).child(notice.clone())))
        .when(view.working, |box_| box_.child(Button::new("creation-agent-stop").small().outline().label("停止后续调用")
            .on_click(move |_,_,cx| stop.update(cx,|view,cx| {
                if let Some(c) = &view.cancel { c.store(true,Ordering::Relaxed); }
                view.notice = Some("已停止后续调用，等待正在发送的请求返回".into());
                cx.notify();
            }))))
        .when_some(view.pending.as_ref(), |box_,result| {
            let target_message = match &result.draft {
                TaskDraft::Comic(plan) if scene.map(|s| s + 1) != Some(plan.source().scene_number()) =>
                    Some(format!("返回第 {:02} 幕即可继续确认，无需重新请求", plan.source().scene_number())),
                TaskDraft::Illustration{..} if !illustration => Some("返回插画即可继续确认".into()),
                _ => None,
            };
            let can_apply = target_message.is_none();
            let preview = match &result.draft {
                TaskDraft::Comic(plan) => {
                    let from = plan.source().existing_count();
                    div().flex().flex_col().gap_2()
                        .child(format!("第 {:02} 幕 · 保留 {} 格，新增 {} 格",plan.source().scene_number(),from,plan.additions().len()))
                        .children(plan.additions().iter().enumerate().map(|(i,note)| div().p_2().rounded_md().bg(rgb(theme::TOOLBAR))
                            .child(format!("＋ 分镜 {:02} · {note}",from+i+1))
                            .when_some(plan.drawings().get(i),|card,canvas|
                                card.child(crate::storyboard_ui::render_panel_canvas(canvas,144.,111.,None)))))
                },
                TaskDraft::Illustration{before,positive,negative} => div().flex().flex_col().gap_2()
                    .child(format!("{} · 正向提示词",before.model)).child(positive.clone())
                    .child(format!("负向：{}",negative.as_deref().unwrap_or("保持原样"))),
            };
            box_.child(div().flex().flex_col().gap_2()
                .child(div().text_xs().text_color(rgb(theme::MUTED)).child(result.steps.join(" → ")))
                .child(div().id("scene-agent-preview").max_h(px(180.)).overflow_y_scroll().child(preview))
                .children(target_message.into_iter().map(|label| div().text_sm().child(label)))
                .child(div().flex().gap_2()
                    .when(can_apply, |row| row.child(Button::new("scene-agent-apply").small().primary().label("确认应用")
                        .on_click(move |_,window,cx| { let _ = apply.update(cx, |this,cx| this.apply_pending_scene_plan(window,cx)); })))
                    .child(Button::new("scene-agent-discard").small().ghost().label("丢弃提案")
                        .on_click(move |_,_,cx| discard.update(cx,|view,cx| { view.pending = None; cx.notify(); })))))
        })
        .when(illustration && view.prompt_receipt.is_some(), |box_| box_.child(
            Button::new("prompt-agent-undo").small().outline().label("撤销提示词应用")
                .on_click(move |_,window,cx| { let _ = undo_prompt.update(cx,|this,cx| this.undo_prompt_agent(window,cx)); })))
        .when(!illustration && view.receipt.is_some(), |box_| box_.child(
            Button::new("scene-agent-undo").small().outline().label("撤销最近一次 Agent 新增")
                .on_click(move |_,window,cx| { let _ = undo.update(cx,|this,cx| this.undo_applied_scene_plan(window,cx)); })))
}
