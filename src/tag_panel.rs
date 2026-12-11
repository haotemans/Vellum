use crate::{Studio, theme};
use gpui::{Context, Div, Entity, SharedString, Task, Window, div, prelude::*, rgb};
use gpui_component::input::{Input, InputState};
use huige_core::tags::{
    PromptFormat, Tag, TagCatalog, TagCategory, TagError, TagOperation, TagQuery, TagResponse,
    append_to_prompt,
};
use std::time::Duration;

pub struct TagPicker {
    pub input: Entity<InputState>,
    weight: Entity<InputState>,
    category: Option<TagCategory>,
    negative: bool,
    results: Vec<Tag>,
    message: Option<SharedString>,
    search: Option<Task<()>>,
}

impl TagPicker {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        Self {
            input: cx.new(|cx| InputState::new(window, cx).placeholder("搜索标签或别名")),
            weight: cx.new(|cx| InputState::new(window, cx).placeholder("权重（可选）")),
            category: None,
            negative: false,
            results: Vec::new(),
            message: None,
            search: None,
        }
    }
}

impl Studio {
    pub fn search_tags(&mut self, cx: &mut Context<Self>) {
        let text = self.tags.input.read(cx).value().to_string();
        let category = self.tags.category;
        self.tags.search = None;
        self.tags.results.clear();
        self.tags.message = None;
        cx.notify();
        if text.trim().is_empty() {
            return;
        }

        let executor = cx.background_executor().clone();
        self.tags.search = Some(cx.spawn(async move |this, cx| {
            executor.timer(Duration::from_millis(150)).await;
            let result = executor
                .spawn(async move {
                    let catalog = TagCatalog::open(&TagCatalog::default_path()?)?;
                    catalog.query(TagQuery {
                        operation: TagOperation::Search,
                        text: &text,
                        category,
                        limit: 8,
                    })
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(TagResponse::Tags(tags)) if tags.is_empty() => {
                        this.tags.message = Some("没有匹配标签".into());
                    }
                    Ok(TagResponse::Tags(tags)) => this.tags.results = tags,
                    Ok(_) => unreachable!("search returns tags"),
                    Err(TagError::Missing(_)) => {
                        this.tags.message = Some("未安装词库。用 huige tag install 导入。".into());
                    }
                    Err(error) => this.tags.message = Some(format!("标签搜索失败：{error}").into()),
                }
                cx.notify();
            });
        }));
    }

    fn insert_tag(&mut self, tag: &Tag, window: &mut Window, cx: &mut Context<Self>) {
        let format = if self.model == 0 {
            PromptFormat::NovelAi
        } else {
            PromptFormat::Danbooru
        };
        let weight_input = self.tags.weight.read(cx).value();
        let value = weight_input.trim();
        let weight = if format == PromptFormat::NovelAi && !value.is_empty() {
            match value.parse() {
                Ok(weight) => Some(weight),
                Err(_) => {
                    self.tags.message = Some("请输入有效的数字权重".into());
                    cx.notify();
                    return;
                }
            }
        } else {
            None
        };
        match tag.prompt(format, weight) {
            Ok(tag) => {
                let target = if self.tags.negative {
                    &self.negative
                } else {
                    &self.prompt
                };
                let text = append_to_prompt(target.read(cx).value().as_ref(), &tag);
                target.update(cx, |input, cx| input.set_value(text, window, cx));
                self.tags.message = None;
            }
            Err(error) => self.tags.message = Some(error.to_string().into()),
        }
        cx.notify();
    }

    pub fn tag_picker(&self, cx: &mut Context<Self>) -> Div {
        let categories = [
            None,
            Some(TagCategory::Artist),
            Some(TagCategory::Character),
            Some(TagCategory::General),
        ];
        let filters = categories.into_iter().enumerate().map(|(index, category)| {
            div()
                .id(("tag-category", index))
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .bg(rgb(if self.tags.category == category {
                    theme::SELECTED
                } else {
                    theme::TOOLBAR
                }))
                .child(category.map_or("全部", TagCategory::label))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.tags.category != category {
                        this.tags.category = category;
                        this.search_tags(cx);
                    }
                }))
        });
        let results = self
            .tags
            .results
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, tag)| {
                let details = match tag.static_count {
                    Some(count) => format!("{} · 静态 {count}", tag.category.label()),
                    None => match tag.post_count {
                        Some(count) => format!("{} · {count} 条", tag.category.label()),
                        None => tag.category.label().to_owned(),
                    },
                };
                let label = tag.translation.as_ref().or_else(|| tag.aliases.first());
                div()
                    .id(("tag-result", index))
                    .cursor_pointer()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .px_2()
                    .py_1()
                    .hover(|el| el.bg(rgb(theme::SELECTED)))
                    .child(div().text_ellipsis().child(tag.name.clone()))
                    .child(
                        div()
                            .text_xs()
                            .text_ellipsis()
                            .text_color(rgb(theme::MUTED))
                            .child(
                                label.map_or(details.clone(), |name| format!("{details} · {name}")),
                            ),
                    )
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.insert_tag(&tag, window, cx)),
                    )
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .text_sm()
            .child(div().flex().gap_1().flex_wrap().children(filters))
            .child(Input::new(&self.tags.input))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id("tag-target")
                            .cursor_pointer()
                            .rounded_md()
                            .bg(rgb(theme::TOOLBAR))
                            .px_2()
                            .py_1()
                            .child(if self.tags.negative {
                                "插入负向"
                            } else {
                                "插入正向"
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.tags.negative = !this.tags.negative;
                                cx.notify();
                            })),
                    )
                    .when(self.model == 0, |row| {
                        row.child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.tags.weight)),
                        )
                    }),
            )
            .children(
                self.tags
                    .message
                    .iter()
                    .map(|message| div().text_color(rgb(theme::MUTED)).child(message.clone())),
            )
            .children(results)
    }
}
