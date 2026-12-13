use crate::Studio;
use gpui::{Context, Div, Entity, EntityInputHandler as _, Window, div, prelude::*};
use gpui_component::input::{Input, InputState, Paste, RopeExt as _};
use huige_core::{
    novelai_prompt::{is_artist_chain, normalize_novelai_prompt},
    tags::{PromptFormat, TagCatalog, TagCategory, TagOperation, TagQuery, TagResponse},
};
use std::cell::OnceCell;

impl Studio {
    pub fn prompt_input(&self, input: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let state = input.clone();
        div()
            .capture_action(cx.listener(move |this, _: &Paste, window, cx| {
                this.paste_novelai_prompt(&state, window, cx);
            }))
            .child(Input::new(input))
    }

    fn paste_novelai_prompt(
        &mut self,
        input: &Entity<InputState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.tag_prompt_format(cx) != PromptFormat::NovelAi {
            return;
        }
        let Some(raw) = cx.read_from_clipboard().and_then(|item| item.text()) else {
            return;
        };
        cx.stop_propagation();

        let normalized = normalize_novelai_prompt(&raw);
        let valid = normalized.is_ok();
        let (text, mut message) = match normalized {
            Ok(text) if text != raw && !text.is_empty() => {
                (text, Some("已整理粘贴的提示词格式".into()))
            }
            Ok(_) => (raw, None),
            Err(error) => (raw, Some(format!("粘贴格式提示：{error}").into())),
        };
        let positive = input == &self.prompt;
        input.update(cx, |state, cx| {
            let existing = state.value();
            let selection = state.selected_text_range(false, window, cx);
            let at_end = state.marked_text_range(window, cx).is_none()
                && selection.is_some_and(|selection| {
                    selection.range.is_empty()
                        && selection.range.end == existing.encode_utf16().count()
                });
            if positive && valid && at_end && !existing.trim().is_empty() && artist_paste(&text) {
                state.replace_text_in_range(Some(0..0), &format!("{text}, "), window, cx);
                let end = state.text().offset_to_position(state.text().len());
                state.set_cursor_position(end, window, cx);
                message = Some("画师串已放在正向提示词开头".into());
                return;
            }
            let trimmed = existing.trim_end();
            let text = if at_end && !trimmed.is_empty() && !text.trim().is_empty() {
                if trimmed.ends_with([',', '，']) {
                    if existing.ends_with(char::is_whitespace) {
                        text
                    } else {
                        format!(" {text}")
                    }
                } else if !text.starts_with([',', '，', '\r', '\n']) {
                    format!(", {text}")
                } else {
                    text
                }
            } else {
                text
            };
            state.replace(text, window, cx);
        });
        self.prompt_paste_message = message;
        cx.notify();
    }
}

fn artist_paste(text: &str) -> bool {
    is_artist_chain(text, artist_catalog_matcher())
}

pub(crate) fn artist_catalog_matcher() -> impl FnMut(&str) -> bool {
    let catalog = OnceCell::new();
    move |name| {
        let db = catalog.get_or_init(|| TagCatalog::with_bundled(&TagCatalog::default_path().ok()?).ok());
        db.as_ref().is_some_and(|db| {
            matches!(
                db.query(TagQuery {
                    operation: TagOperation::Validate,
                    text: name,
                    category: Some(TagCategory::Artist),
                    limit: 1,
                }),
                Ok(TagResponse::Exists(true))
            )
        })
    }
}
