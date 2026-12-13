use gpui::{App, ClipboardItem, Context, Div, Entity, SharedString, WeakEntity, Window, div, prelude::*, px, rgb};
use crate::Studio;
use huige_core::agent_tools::{PendingPrompt, PromptDraft, PromptTarget};
use gpui_component::{Sizable, button::Button, input::{Input, InputState}};
use huige_core::prompt_writer::{BRIEF_TEMPLATE, PromptModel, PromptPair, draft_prompt};

#[derive(Default)]
pub struct PromptWriter {
    pub visible: bool,
    pair: Option<PromptPair>,
    pending: Option<PendingPrompt>,
    preview_input: Option<SharedString>,
    error: Option<String>,
}

pub fn panel(input: &Entity<InputState>, state: &Entity<PromptWriter>, studio: &WeakEntity<Studio>, cx: &App) -> Div {
    let actions = [("draft-novelai", PromptModel::NovelAi), ("draft-anima", PromptModel::Anima)]
        .into_iter().map(|(id, model)| {
            let input = input.clone();
            let state = state.clone();
            let studio = studio.clone();
            Button::new(id).small().outline().label(model.label())
                .on_click(move |_, _, cx| {
                    let brief = input.read(cx).value();
                    let target = studio.update(cx, |studio, cx| studio.prompt_target(cx)).ok();
                    state.update(cx, |state, cx| {
                        state.pending = None;
                        state.preview_input = None;
                        match draft_prompt(model, brief.as_ref()) {
                            Ok(pair) => {
                                state.error = None;
                                if let Some(target) = target {
                                    let draft = PromptDraft { model, positive: pair.positive.clone(),
                                        negative: (!pair.negative.is_empty()).then(|| pair.negative.clone()) };
                                    match PendingPrompt::prepare(draft, target) {
                                        Ok(pending) => state.pending = Some(pending),
                                        Err(error) => state.error = Some(error),
                                    }
                                }
                                state.pair = Some(pair);
                                state.preview_input = Some(brief);
                            }
                            Err(error) => { state.pair = None; state.error = Some(error); }
                        }
                        cx.notify();
                    });
                })
        }).collect::<Vec<_>>();
    let template_input = input.clone();
    let back = state.clone();
    let template_state = state.clone();
    let detail = state.read(cx);
    let fresh = detail.preview_input.as_ref().is_some_and(|source| source == &input.read(cx).value());
    let apply_input = input.clone();
    let apply_state = state.clone();
    let apply_target = studio.clone();
    div().flex().flex_col().gap_3()
        .child(div().flex().items_center().justify_between()
            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child("写提示词"))
            .child(Button::new("back-agent-tools").small().outline().label("返回 Skills")
                .on_click(move |_, _, cx| back.update(cx, |state, cx| {
                    state.visible = false;
                    cx.notify();
                }))))
        .child(Input::new(input).w_full())
        .child(div().flex().flex_wrap().gap_2()
            .child(Button::new("prompt-brief-template").small().outline().label("插入模板")
                .on_click(move |_, window: &mut Window, cx| {
                    if template_input.read(cx).value().trim().is_empty() {
                        template_input.update(cx, |input, cx| input.set_value(BRIEF_TEMPLATE, window, cx));
                        template_state.update(cx, |state, cx| {
                            state.pair = None;
                            state.pending = None;
                            state.preview_input = None;
                            state.error = None;
                            cx.notify();
                        });
                    } else {
                        template_state.update(cx, |state, cx| {
                            state.error = Some("草稿已有内容，未覆盖。每行可填质量、主体、角色、画师、标签、描述或负面。".into());
                            cx.notify();
                        });
                    }
                }))
            .children(actions))
        .children(detail.error.iter().map(|e| div().text_sm().text_color(rgb(crate::theme::MUTED)).child(e.clone())))
        .when(detail.pair.is_some() && !fresh, |area| area.child(
            div().text_sm().text_color(rgb(crate::theme::MUTED)).child("草稿已修改，请重新预览后再应用。")))
        .when_some(detail.pair.as_ref(), |area, pair| {
            area.child(div().id("prompt-preview").max_h(px(200.)).overflow_y_scroll().flex().flex_col().gap_2()
                .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(format!("{} · 上次预览", pair.model.label())))
                .child(prompt_block("copy-prompt-positive", "正向", &pair.positive))
                .when(fresh && detail.pending.is_some(), |area| area.child(
                    Button::new("apply-agent-prompt")
                        .small().outline()
                        .label(if pair.negative.is_empty() { "应用正向（保留现有负面）" } else { "应用正向和负面" })
                        .on_click(move |_, window, cx| {
                            let current = apply_input.read(cx).value();
                            let snapshot = apply_state.read(cx);
                            if snapshot.preview_input.as_ref() != Some(&current) { return; }
                            let Some(pending) = snapshot.pending.clone() else { return };
                            let result = apply_target.update(cx, |studio, cx| studio.apply_pending_prompt(&pending, window, cx));
                            apply_state.update(cx, |state, cx| {
                                state.error = Some(match result {
                                    Ok(Ok(())) => { state.pending = None; "已应用到生成面板，未出图。".into() }
                                    Ok(Err(error)) => error.into(),
                                    Err(_) => "当前工作台已关闭。".into(),
                                });
                                cx.notify();
                            });
                        })))
                .when(!pair.negative.is_empty(), |area| area.child(prompt_block("copy-prompt-negative", "负面", &pair.negative)))
                .children(pair.note.map(|note| div().text_xs().text_color(rgb(crate::theme::MUTED)).child(note))))
        })
}

fn prompt_block(id: &'static str, label: &'static str, text: &str) -> Div {
    let copy = text.to_owned();
    div().p_2().rounded_md().bg(rgb(crate::theme::TOOLBAR))
        .child(div().flex().items_center().justify_between()
            .child(div().text_xs().child(label))
            .child(Button::new(id).small().outline().label("复制")
                .on_click(move |_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(copy.clone())))))
        .child(div().text_sm().child(text.to_owned()))
}

impl Studio {
    fn prompt_target(&self, cx: &Context<Self>) -> PromptTarget {
        let model = match self.model.read(cx).selected_value().copied() {
            Some("Anima") => Some(PromptModel::Anima),
            Some("NovelAI") => Some(PromptModel::NovelAi),
            _ => None,
        };
        PromptTarget {
            model,
            positive: self.prompt.read(cx).value().to_string(),
            negative: self.negative.read(cx).value().to_string(),
        }
    }

    fn apply_pending_prompt(&mut self, pending: &PendingPrompt, window: &mut Window, cx: &mut Context<Self>) -> Result<(), &'static str> {
        let draft = pending.approve(&self.prompt_target(cx))?;
        self.storyboard.apply(crate::Command::Prompt {
            positive:draft.positive.clone(),
            negative:draft.negative.clone().unwrap_or_else(||self.negative.read(cx).value().to_string()),
        },crate::Origin::Agent).map_err(|_|"提示词写入失败，请刷新后重试")?;
        self.prompt.update(cx, |input, cx| input.set_value(draft.positive.clone(), window, cx));
        if let Some(negative) = &draft.negative {
            self.negative.update(cx, |input, cx| input.set_value(negative.clone(), window, cx));
        }
        self.inspector = 0;
        self.prompt_paste_message = None;
        self.artist_weights.close();
        cx.notify();
        Ok(())
    }
}
