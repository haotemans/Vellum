use crate::{NOVELAI_MODEL, Studio, theme, workspace::Workspace};
use anyhow::{Context as _, Result};
use gpui::{
    Context, Div, FocusHandle, KeyDownEvent, MouseButton, ObjectFit, PathPromptOptions, Pixels,
    Point, SharedString, Task, Window, div, img, point, prelude::*, px, relative, rgb,
};
use gpui_component::{
    Disableable, IconName, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
};
use huige_core::gallery::{Gallery, GalleryItem, GalleryKind};
use huige_core::image_parameters::NovelAiImageParameters;

const RECENT_LIMIT: usize = 24;
const VISIBLE_RECENT: usize = 5;

struct RecentImages {
    entries: Vec<GalleryItem>,
    expanded: bool,
    pending_opened: Vec<GalleryItem>,
    refresh_pending: bool,
    loading: Option<Task<()>>,
    error: Option<SharedString>,
}

impl Default for RecentImages {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            expanded: true,
            pending_opened: Vec::new(),
            refresh_pending: false,
            loading: None,
            error: None,
        }
    }
}

pub struct Illustration {
    pub item: Option<GalleryItem>,
    canvas_focus: FocusHandle,
    recent: RecentImages,
    zoom: f32,
    offset: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    notice: Option<SharedString>,
    pending: Option<Task<()>>,
    parameters: Option<NovelAiImageParameters>,
    reading_parameters: Option<Task<()>>,
}

impl Illustration {
    pub fn new(canvas_focus: FocusHandle) -> Self {
        Self {
            item: None,
            canvas_focus,
            recent: RecentImages::default(),
            zoom: 1.0,
            offset: point(px(0.), px(0.)),
            drag: None,
            notice: None,
            pending: None,
            parameters: None,
            reading_parameters: None,
        }
    }
    fn set_item(&mut self, item: GalleryItem) {
        self.item = Some(item);
        self.reset_view();
        self.notice = None;
    }

    fn selected_recent(&self) -> Option<usize> {
        let item = self.item.as_ref()?;
        self.recent
            .entries
            .iter()
            .position(|entry| entry.original == item.original)
    }

    fn recent_neighbor(&self, direction: isize) -> Option<usize> {
        let next = self.selected_recent()?.checked_add_signed(direction)?;
        (next < self.recent.entries.len()).then_some(next)
    }

    fn reset_view(&mut self) {
        self.zoom = 1.0;
        self.offset = point(px(0.), px(0.));
        self.drag = None;
    }

    fn zoom_by(&mut self, scale: f32) {
        self.zoom = (self.zoom * scale).clamp(0.42, 2.8);
    }
}

impl Studio {
    fn preview_illustration(&mut self, item: GalleryItem, cx: &mut Context<Self>) {
        let path = item.original.clone();
        self.illustration.set_item(item);
        self.illustration.parameters = None;
        self.illustration.reading_parameters = None;
        if !path.extension().is_some_and(|extension| extension == "png") {
            return;
        }
        let read = cx.background_spawn(async move { NovelAiImageParameters::read_png(&path) });
        self.illustration.reading_parameters = Some(cx.spawn(async move |this, cx| {
            let parameters = read.await;
            let _ = this.update(cx, |this, cx| {
                this.illustration.reading_parameters = None;
                this.illustration.parameters = parameters;
                cx.notify();
            });
        }));
    }

    fn apply_illustration_parameters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(parameters) = &self.illustration.parameters else {
            return;
        };
        self.model.update(cx, |model, cx| {
            model.set_selected_value(&NOVELAI_MODEL, window, cx)
        });
        self.generation_settings
            .apply_image_parameters(parameters, window, cx);
        self.prompt.update(cx, |input, cx| {
            input.set_value(parameters.prompt.clone(), window, cx)
        });
        self.negative.update(cx, |input, cx| {
            input.set_value(parameters.negative_prompt.clone(), window, cx)
        });
        self.artist_weights.close();
        self.prompt_paste_message = None;
        self.inspector = 0;
        self.illustration.notice = Some("已套用参数".into());
        cx.notify();
    }

    pub fn open_gallery_illustration(&mut self, item: GalleryItem, cx: &mut Context<Self>) {
        self.illustration.pending = None;
        self.preview_illustration(item.clone(), cx);
        self.illustration.recent.pending_opened.push(item);
        self.refresh_illustration_recent(cx);
        self.workspace = Workspace::Illustration;
        self.inspector = 0;
        cx.notify();
    }

    fn import_illustration(&mut self, cx: &mut Context<Self>) {
        if self.illustration.pending.is_some() {
            return;
        }
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("选择插画".into()),
        });
        let executor = cx.background_executor().clone();
        self.illustration.notice = Some("正在导入…".into());
        self.illustration.pending = Some(cx.spawn(async move |this, cx| {
            let outcome: Result<Option<GalleryItem>> = async {
                let Some(path) = selection
                    .await
                    .context("文件选择器关闭")??
                    .and_then(|paths| paths.into_iter().next())
                else {
                    return Ok(None);
                };
                executor
                    .spawn(async move {
                        Ok(Some(
                            Gallery::local()?.import(GalleryKind::Material, &path)?,
                        ))
                    })
                    .await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                this.illustration.pending = None;
                match outcome {
                    Ok(Some(item)) => {
                        this.preview_illustration(item.clone(), cx);
                        this.illustration.recent.pending_opened.push(item);
                        this.refresh_illustration_recent(cx);
                    }
                    Ok(None) => this.illustration.notice = None,
                    Err(error) => {
                        this.illustration.notice = Some(format!("导入失败：{error}").into())
                    }
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub fn refresh_illustration_recent(&mut self, cx: &mut Context<Self>) {
        let recent = &mut self.illustration.recent;
        if recent.loading.is_some() {
            recent.refresh_pending = true;
            return;
        }
        let opened = std::mem::take(&mut recent.pending_opened);
        let load = cx.background_spawn(async move {
            let gallery = Gallery::local()?;
            let mut error = None;
            for item in opened {
                if let Err(problem) = gallery.record_opened(&item) {
                    error = Some(format!("无法记录最近图片：{problem}"));
                }
            }
            Ok::<_, huige_core::gallery::GalleryError>((gallery.recent(RECENT_LIMIT)?, error))
        });
        recent.loading = Some(cx.spawn(async move |this, cx| {
            let outcome = load.await;
            let _ = this.update(cx, |this, cx| {
                let recent = &mut this.illustration.recent;
                recent.loading = None;
                match outcome {
                    Ok((entries, error)) => {
                        recent.entries = entries;
                        recent.error = error.map(Into::into);
                    }
                    Err(error) => recent.error = Some(format!("读取最近图片失败：{error}").into()),
                }
                if std::mem::take(&mut recent.refresh_pending) {
                    this.refresh_illustration_recent(cx);
                }
                cx.notify();
            });
        }));
    }

    fn select_recent_illustration(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(item) = self.illustration.recent.entries.get(index).cloned() {
            self.illustration.pending = None;
            self.preview_illustration(item, cx);
            cx.notify();
        }
    }

    fn illustration_history(&self, width: f32, cx: &mut Context<Self>) -> Option<Div> {
        let view = &self.illustration;
        let recent = &view.recent;
        if recent.entries.is_empty() && recent.error.is_none() {
            return None;
        }
        let toggle = Button::new("illustration-history-toggle")
            .ghost()
            .small()
            .label("最近图片")
            .tooltip(if recent.expanded {
                "收起最近图片"
            } else {
                "展开最近图片"
            })
            .icon(IconName::ChevronDown)
            .on_click(cx.listener(|this, _, _, cx| {
                this.illustration.recent.expanded = !this.illustration.recent.expanded;
                cx.notify();
            }));
        let panel = div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .gap_1()
            .px_3()
            .py_1()
            .border_t_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::SURFACE))
            .children(recent.error.iter().map(|error| {
                div()
                    .text_xs()
                    .text_color(rgb(theme::MUTED))
                    .child(error.clone())
            }));
        if !recent.expanded || recent.entries.is_empty() {
            return Some(panel.child(div().child(toggle)));
        }

        let selected = view.selected_recent();
        let apply = view.parameters.as_ref().map(|_| {
            Button::new("illustration-apply-parameters")
                .small()
                .flex_shrink_0()
                .label("套用参数")
                .tooltip("用这张图的设置替换生成面板的当前参数")
                .on_click(cx.listener(|this, _, window, cx| {
                    this.apply_illustration_parameters(window, cx);
                }))
        });
        let reserved = if apply.is_some() { 248.0 } else { 160.0 };
        let visible = (((width - reserved) / 72.0).floor() as usize).clamp(1, VISIBLE_RECENT);
        let last_start = recent.entries.len().saturating_sub(visible);
        let start = selected.map_or(last_start, |index| {
            index.saturating_sub(visible / 2).min(last_start)
        });
        let normal = ButtonCustomVariant::new(cx)
            .color(rgb(theme::TOOLBAR).into())
            .border(rgb(theme::BORDER).into())
            .hover(rgb(theme::SELECTED).into());
        let active = normal
            .color(rgb(theme::SELECTED).into())
            .border(rgb(theme::ACCENT).into());
        let thumbnails = recent
            .entries
            .iter()
            .enumerate()
            .skip(start)
            .take(visible)
            .map(|(index, item)| {
                Button::new(("recent-illustration", index))
                    .custom(if selected == Some(index) {
                        active
                    } else {
                        normal
                    })
                    .flex_shrink_0()
                    .w(px(66.))
                    .h(px(46.))
                    .tooltip(item.name.clone())
                    .child(
                        img(item.thumbnail.clone())
                            .w(px(56.))
                            .h(px(38.))
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.select_recent_illustration(index, cx);
                        this.illustration.canvas_focus.focus(window);
                    }))
            });
        let arrows = [
            (-1, IconName::ChevronLeft, "上一张"),
            (1, IconName::ChevronRight, "下一张"),
        ]
        .map(|(direction, icon, label)| {
            let next = view.recent_neighbor(direction);
            Button::new(("illustration-history-arrow", usize::from(direction > 0)))
                .ghost()
                .small()
                .icon(icon)
                .tooltip(label)
                .disabled(next.is_none())
                .on_click(cx.listener(move |this, _, window, cx| {
                    if let Some(index) = next {
                        this.select_recent_illustration(index, cx);
                        this.illustration.canvas_focus.focus(window);
                    }
                }))
        });
        let [previous, next] = arrows;
        Some(
            panel.child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .child(toggle)
                    .child(previous)
                    .child(
                        div()
                            .id("illustration-history-scroll")
                            .min_w_0()
                            .flex()
                            .gap_1()
                            .overflow_x_scroll()
                            .children(thumbnails),
                    )
                    .child(next)
                    .children(apply),
            ),
        )
    }

    pub fn illustration_toolbar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .child(
                Button::new("illustration-zoom-out")
                    .label("−")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.illustration.zoom_by(1.0 / 1.15);
                        cx.notify();
                    })),
            )
            .child(format!(
                "{}%",
                (self.illustration.zoom * 100.0).round() as u32
            ))
            .child(
                Button::new("illustration-zoom-in")
                    .label("+")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.illustration.zoom_by(1.15);
                        cx.notify();
                    })),
            )
            .child(
                Button::new("illustration-fit")
                    .label("适应窗口")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.illustration.reset_view();
                        cx.notify();
                    })),
            )
            .child(
                Button::new("illustration-replace")
                    .label("更换图片")
                    .on_click(cx.listener(|this, _, _, cx| this.import_illustration(cx))),
            )
    }

    pub fn illustration_canvas(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let view = &self.illustration;
        let surface = div()
            .id("illustration-canvas")
            .track_focus(&view.canvas_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if !this.illustration.canvas_focus.is_focused(window) {
                    return;
                }
                let direction = match event.keystroke.key.as_str() {
                    "left" => -1,
                    "right" => 1,
                    _ => return,
                };
                if let Some(index) = this.illustration.recent_neighbor(direction) {
                    this.select_recent_illustration(index, cx);
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme::CANVAS));
        let body = if let Some(item) = &view.item {
            div()
                .id("illustration-pan")
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &gpui::MouseDownEvent, window, _| {
                        this.illustration.canvas_focus.focus(window);
                        this.illustration.drag = Some(event.position);
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| {
                        this.illustration.drag = None;
                    }),
                )
                .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                    let view = &mut this.illustration;
                    if !event.dragging() {
                        view.drag = None;
                    } else if let Some(previous) = view.drag.replace(event.position) {
                        view.offset = view.offset + event.position - previous;
                        cx.notify();
                    }
                }))
                .on_scroll_wheel(cx.listener(|this, event: &gpui::ScrollWheelEvent, _, cx| {
                    let delta: f32 = event.delta.pixel_delta(px(20.)).y.into();
                    this.illustration.zoom_by((delta * 0.008).exp());
                    cx.notify();
                }))
                .child(
                    div()
                        .relative()
                        .left(view.offset.x)
                        .top(view.offset.y)
                        .flex_shrink_0()
                        .w(relative(view.zoom))
                        .h(relative(view.zoom))
                        .child(
                            img(item.original.clone())
                                .size_full()
                                .object_fit(ObjectFit::Contain),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Button::new("illustration-import")
                        .primary()
                        .label("导入图片")
                        .on_click(cx.listener(|this, _, _, cx| this.import_illustration(cx))),
                )
                .child(
                    Button::new("illustration-gallery")
                        .label("从图库选择")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.switch_workspace(Workspace::Assets, cx)
                        })),
                )
                .into_any_element()
        };
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                surface
                    .flex_1()
                    .min_h_0()
                    .child(body)
                    .children(view.notice.iter().map(|notice| {
                        div()
                            .absolute()
                            .left_3()
                            .bottom_3()
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(theme::SURFACE))
                            .text_sm()
                            .text_color(rgb(theme::MUTED))
                            .child(notice.clone())
                    })),
            )
            .children(self.illustration_history(width, cx))
    }

    pub fn illustration_properties(&self) -> Div {
        let Some(item) = &self.illustration.item else {
            return div()
                .text_sm()
                .text_color(rgb(theme::MUTED))
                .child("尚未打开图片");
        };
        let original = item.original.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_ellipsis().child(item.name.clone()))
            .child(
                div()
                    .text_sm()
                    .child(format!("{} × {} 像素", item.width, item.height)),
            )
            .child(
                Button::new("illustration-open-original")
                    .ghost()
                    .label("打开原图")
                    .on_click(move |_, _, cx| cx.open_with_system(&original)),
            )
    }
}
