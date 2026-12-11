use crate::{NOVELAI_MODEL, Studio, theme};
use gpui::{
    App, Context, Div, Entity, EntityInputHandler as _, SharedString, Task, Window, div,
    prelude::*, px, rgb,
};
use gpui_component::{
    Sizable, StyledExt as _,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::{Input, InputState},
};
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
            input: cx.new(|cx| InputState::new(window, cx).placeholder("搜索标签原名或别名")),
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
        self.tags.message = (!text.trim().is_empty()).then(|| "正在搜索…".into());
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
                this.tags.message = None;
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

    pub fn insert_first_tag(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tag) = self.tags.results.first().cloned() {
            self.insert_tag(&tag, window, cx);
        }
    }

    fn insert_tag(&mut self, tag: &Tag, window: &mut Window, cx: &mut Context<Self>) {
        let format = self.tag_prompt_format(cx);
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
        let artist_first = tag.category == TagCategory::Artist
            && format == PromptFormat::NovelAi
            && !self.tags.negative;
        match tag.prompt(format, weight) {
            Ok(tag) => {
                let target = if self.tags.negative {
                    &self.negative
                } else {
                    &self.prompt
                };
                let existing = target.read(cx).value();
                if artist_first && !existing.trim().is_empty() {
                    let prefix = format!("{tag}, ");
                    target.update(cx, |input, cx| {
                        input.replace_text_in_range(Some(0..0), &prefix, window, cx)
                    });
                } else {
                    let text = append_to_prompt(existing.as_ref(), &tag);
                    target.update(cx, |input, cx| input.set_value(text, window, cx));
                }
                let target_label = if self.tags.negative {
                    "负向"
                } else {
                    "正向"
                };
                self.tags.message = Some(format!("已加入{target_label}提示词").into());
            }
            Err(error) => self.tags.message = Some(error.to_string().into()),
        }
        cx.notify();
    }

    pub(crate) fn tag_prompt_format(&self, cx: &App) -> PromptFormat {
        if self.model.read(cx).selected_value() == Some(&NOVELAI_MODEL) {
            PromptFormat::NovelAi
        } else {
            PromptFormat::Danbooru
        }
    }

    pub fn tag_picker(&self, cx: &mut Context<Self>) -> Div {
        let selected = ButtonCustomVariant::new(cx)
            .color(rgb(theme::SELECTED).into())
            .foreground(rgb(theme::ACCENT).into())
            .hover(rgb(theme::SELECTED).into())
            .active(rgb(theme::SELECTED).into());
        let categories = [
            None,
            Some(TagCategory::Artist),
            Some(TagCategory::Character),
            Some(TagCategory::General),
        ];
        let filters = categories.into_iter().enumerate().map(|(index, category)| {
            let active = self.tags.category == category;
            let button = Button::new(("tag-category", index))
                .small()
                .label(category.map_or("全部", TagCategory::label));
            (if active {
                button.custom(selected)
            } else {
                button.ghost()
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                if this.tags.category != category {
                    this.tags.category = category;
                    this.search_tags(cx);
                }
            }))
        });

        let targets = [(false, "正向"), (true, "负向")]
            .into_iter()
            .enumerate()
            .map(|(index, (negative, label))| {
                let button = Button::new(("tag-target", index)).small().label(label);
                let active = self.tags.negative == negative;
                (if active {
                    button.custom(selected)
                } else {
                    button.ghost()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.tags.negative = negative;
                    cx.notify();
                }))
            });

        let format = self.tag_prompt_format(cx);
        let chip_style = ButtonCustomVariant::new(cx)
            .color(rgb(theme::SURFACE).into())
            .foreground(rgb(theme::TEXT).into())
            .border(rgb(theme::BORDER).into())
            .hover(rgb(theme::SELECTED).into())
            .active(rgb(theme::SELECTED).into());
        let results = self
            .tags
            .results
            .iter()
            .cloned()
            .enumerate()
            .map(|(index, tag)| {
                let label = match format {
                    PromptFormat::NovelAi => &tag.novelai_candidate,
                    PromptFormat::Danbooru => &tag.name,
                };
                Button::new(("add-tag", index))
                    .custom(chip_style)
                    .small()
                    .rounded(px(12.))
                    .child(div().max_w(px(145.)).text_ellipsis().child(label.clone()))
                    .tooltip(format!("添加 {label}"))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.insert_tag(&tag, window, cx)),
                    )
            });

        div()
            .flex()
            .flex_col()
            .gap_2()
            .flex_shrink_0()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::TOOLBAR))
            .text_sm()
            .child(div().font_semibold().child("标签词库"))
            .child(Input::new(&self.tags.input).small())
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_1()
                    .children(filters),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::MUTED))
                            .child("添加到"),
                    )
                    .children(targets)
                    .when(format == PromptFormat::NovelAi, |row| {
                        row.child(
                            div()
                                .w(px(74.))
                                .flex_shrink_0()
                                .child(Input::new(&self.tags.weight).small()),
                        )
                    }),
            )
            .when(!self.tags.results.is_empty(), |panel| {
                panel.child(
                    div()
                        .id("tag-results-scroll")
                        .max_h(px(164.))
                        .overflow_y_scroll()
                        .child(div().flex().flex_wrap().gap_1().p_1().children(results)),
                )
            })
            .children(self.tags.message.iter().map(|message| {
                div()
                    .text_xs()
                    .text_color(rgb(theme::MUTED))
                    .child(message.clone())
            }))
    }
}
