use gpui::{App, ClipboardItem, Div, Entity, Window, div, prelude::*, px, rgb};
use gpui_component::{Sizable, button::Button, input::{Input, InputState}};
use huige_core::prompt_writer::{BRIEF_TEMPLATE, PromptModel, PromptPair, draft_prompt};

#[derive(Default)]
pub struct PromptWriter {
    pub visible: bool,
    pair: Option<PromptPair>,
    error: Option<String>,
}

pub fn panel(input: &Entity<InputState>, state: &Entity<PromptWriter>, cx: &App) -> Div {
    let actions = [("draft-novelai", PromptModel::NovelAi), ("draft-anima", PromptModel::Anima)]
        .into_iter().map(|(id, model)| {
            let input = input.clone();
            let state = state.clone();
            Button::new(id).small().outline().label(model.label())
                .on_click(move |_, _, cx| {
                    let brief = input.read(cx).value();
                    state.update(cx, |state, cx| {
                        match draft_prompt(model, brief.as_ref()) {
                            Ok(pair) => { state.pair = Some(pair); state.error = None; }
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
        .when_some(detail.pair.as_ref(), |area, pair| {
            area.child(div().id("prompt-preview").max_h(px(200.)).overflow_y_scroll().flex().flex_col().gap_2()
                .child(div().text_sm().font_weight(gpui::FontWeight::SEMIBOLD).child(format!("{} · 上次预览", pair.model.label())))
                .child(prompt_block("copy-prompt-positive", "正向", &pair.positive))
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
