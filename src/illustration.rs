use crate::{Studio, theme, workspace::Workspace};
use anyhow::{Context as _, Result};
use gpui::{
    Context, Div, MouseButton, ObjectFit, PathPromptOptions, Pixels, Point, SharedString, Task,
    div, img, point, prelude::*, px, relative, rgb,
};
use gpui_component::button::{Button, ButtonVariants};
use huige_core::gallery::{Gallery, GalleryItem, GalleryKind};

pub struct Illustration {
    pub item: Option<GalleryItem>,
    zoom: f32,
    offset: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    notice: Option<SharedString>,
    pending: Option<Task<()>>,
}

impl Default for Illustration {
    fn default() -> Self {
        Self {
            item: None,
            zoom: 1.0,
            offset: point(px(0.), px(0.)),
            drag: None,
            notice: None,
            pending: None,
        }
    }
}

impl Illustration {
    fn set_item(&mut self, item: GalleryItem) {
        *self = Self {
            item: Some(item),
            ..Self::default()
        };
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
    pub fn open_gallery_illustration(&mut self, item: GalleryItem, cx: &mut Context<Self>) {
        self.illustration.set_item(item);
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
                    Ok(Some(item)) => this.illustration.set_item(item),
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

    pub fn illustration_canvas(&self, cx: &mut Context<Self>) -> Div {
        let view = &self.illustration;
        let surface = div()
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
                    cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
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
        surface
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
            }))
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
