use crate::{Studio, theme, workspace::Workspace};
use gpui::{App, Context, Div, Entity, SharedString, Subscription, WeakEntity, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};
use huige_agent::request_api_plan;
use huige_core::scene_plan::{ScenePlan, ScenePlanReceipt};

pub(crate) struct SceneAgent {
    pub(crate) visible: bool,
    endpoint: Entity<InputState>,
    key: Entity<InputState>,
    _endpoint_change: Subscription,
    model: Entity<InputState>,
    task: Entity<InputState>,
    working: bool,
    pending: Option<ScenePlan>,
    receipt: Option<ScenePlanReceipt>,
    notice: Option<SharedString>,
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
        Self {
            visible: false,
            endpoint, key, _endpoint_change: endpoint_change,
            model: cx.new(|cx| InputState::new(window,cx).placeholder("API 的对话模型 ID")),
            task: cx.new(|cx| InputState::new(window,cx).auto_grow(2,4)
                .placeholder("例如：补三个分镜，保留角色服装和对白")),
            working: false, pending: None, receipt: None, notice: None,
        }
    }
}

impl Studio {
    fn ask_scene_agent(&mut self, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        if state.read(cx).working { return; }
        let input = (|| -> std::io::Result<_> {
            if self.workspace != Workspace::Comic || !self.can_leave_story_panel(cx) {
                return Err(std::io::Error::other("请选中自建分镜，并先保存或还原未保存的备注"));
            }
            let snapshot = self.active_story_scene()?;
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
        state.update(cx, |view,cx| {
            view.working = true;
            view.pending = None;
            view.notice = Some("正在读取这一幕并拟定分镜…".into());
            cx.notify();
        });
        let sent_endpoint = endpoint.clone();
        let sent_model = model.clone();
        let job = cx.background_spawn(async move { request_api_plan(snapshot, &endpoint, &key, &model, &task) });
        cx.spawn(async move |studio, cx| {
            let result = job.await;
            let _ = studio.update(cx, |_,cx| state.update(cx, |view,cx| {
                view.working = false;
                if view.endpoint.read(cx).value().as_ref() != sent_endpoint.as_str() ||
                    view.model.read(cx).value().as_ref() != sent_model.as_str() {
                    view.notice = Some("API 地址或模型已更改，未保留旧回复".into());
                    cx.notify();
                    return;
                }
                match result {
                    Ok(plan) => { view.pending = Some(plan); view.notice = None; },
                    Err(error) => { view.notice = Some(error.to_string().into()); },
                }
                cx.notify();
            }));
        }).detach();
    }

    fn apply_pending_scene_plan(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.scene_agent.clone();
        let Some(plan) = state.read(cx).pending.clone() else { return; };
        let result = self.commit_story_scene_plan(&plan, window, cx);
        state.update(cx, |view,cx| {
            match result {
                Ok(receipt) => {
                    view.pending = None;
                    view.receipt = Some(receipt);
                    view.notice = Some(format!("已保存第 {} 幕的 {} 个新分镜",plan.source().scene_number(),plan.additions().len()).into());
                },
                Err(error) => { view.notice = Some(error.to_string().into()); },
            }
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

pub(crate) fn panel(state: &Entity<SceneAgent>, studio: &WeakEntity<Studio>, scene: Option<usize>, cx: &App) -> Div {
    let view = state.read(cx);
    let back = state.clone();
    let ask = studio.clone();
    let apply = studio.clone();
    let undo = studio.clone();
    let discard = state.clone();
    let settings = div().flex().flex_col().gap_2()
        .child(Input::new(&view.endpoint).w_full())
        .child(div().flex().gap_2()
            .child(div().flex_1().min_w_0().child(Input::new(&view.key).w_full()))
            .child(div().flex_1().min_w_0().child(Input::new(&view.model).w_full())));
    div().flex().flex_col().gap_3()
        .child(div().flex().items_center().justify_between().gap_1()
            .child(scene.map_or_else(|| "未选中自建分镜".to_owned(),|s| format!("第 {:02} 幕",s+1)))
            .child(Button::new("scene-agent-back").ghost().small().label("内置工具")
                .on_click(move |_,_,cx| back.update(cx,|view,cx| { view.visible = false; cx.notify(); }))))
        .child(settings)
        .child(div().text_xs().text_color(rgb(theme::MUTED)).child("仅点击发送时，向上面填写的 API 发送当前幕已保存的文字和任务；不传图片或其他幕，可能消耗 API 额度。"))
        .child(Input::new(&view.task).w_full())
        .when(!view.working && scene.is_some(), |box_| box_.child(
            Button::new("scene-agent-ask").small().primary().label("发送给 API 拟分镜")
                .on_click(move |_,_,cx| { let _ = ask.update(cx, |this,cx| this.ask_scene_agent(cx)); })))
        .children(view.notice.iter().map(|notice| div().text_sm().text_color(rgb(theme::MUTED)).child(notice.clone())))
        .when_some(view.pending.as_ref(), |box_,plan| {
            let from = plan.source().existing_count();
            let cards = plan.additions().iter().enumerate().map(|(i,note)| {
                div().p_2().rounded_md().bg(rgb(theme::TOOLBAR)).flex().flex_col().gap_1()
                   .child(div().text_xs().text_color(rgb(theme::ACCENT)).child(format!("＋ 分镜 {:02}",from+i+1)))
                   .child(div().text_sm().child(note.clone()))
            }).collect::<Vec<_>>();
            box_.child(div().flex().flex_col().gap_2()
                .child(div().text_sm().child(format!("第 {:02} 幕 · 保留原有 {} 格，新增 {} 格",plan.source().scene_number(),from,cards.len())))
                .child(div().id("scene-agent-preview").max_h(px(180.)).overflow_y_scroll()
                    .child(div().flex().flex_col().gap_1().children(cards)))
                .child(div().flex().gap_2()
                    .child(Button::new("scene-agent-apply").small().primary().label("确认写回本幕")
                        .on_click(move |_,window,cx| { let _ = apply.update(cx, |this,cx| this.apply_pending_scene_plan(window,cx)); }))
                    .child(Button::new("scene-agent-discard").small().ghost().label("丢弃提案")
                        .on_click(move |_,_,cx| discard.update(cx,|view,cx| { view.pending = None; cx.notify(); })))))
        })
        .when(view.receipt.is_some(), |box_| box_.child(
            Button::new("scene-agent-undo").small().outline().label("撤销最近一次 Agent 新增")
                .on_click(move |_,window,cx| { let _ = undo.update(cx,|this,cx| this.undo_applied_scene_plan(window,cx)); })))
}
