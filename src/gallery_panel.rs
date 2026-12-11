use crate::{Studio, theme, workspace::Workspace};
use anyhow::{Context as _, Result};
use gpui::{
    Context, Div, ObjectFit, PathPromptOptions, SharedString, div, img, prelude::*, px, rgb,
    uniform_list,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
};
use huige_core::gallery::{Gallery, GalleryItem, GalleryKind, GalleryListing};
use std::{path::PathBuf, sync::Arc};

#[derive(Default)]
pub struct GalleryPanel {
    kind: GalleryKind,
    items: Arc<Vec<GalleryItem>>,
    preview: Option<GalleryItem>,
    busy: bool,
    refresh_outputs: bool,
    notice: Option<SharedString>,
}

impl Studio {
    pub fn switch_workspace(&mut self, workspace: Workspace, cx: &mut Context<Self>) {
        let changed = self.workspace != workspace;
        self.workspace = workspace;
        if changed {
            match workspace {
                Workspace::Assets => self.load_gallery(self.gallery.kind, cx),
                Workspace::Illustration => self.refresh_illustration_recent(cx),
                _ => {}
            }
        }
        cx.notify();
    }

    pub fn refresh_output_gallery(&mut self, cx: &mut Context<Self>) {
        if self.workspace != Workspace::Assets || self.gallery.kind != GalleryKind::Output {
            return;
        }
        if self.gallery.busy {
            self.gallery.refresh_outputs = true;
        } else {
            self.load_gallery(GalleryKind::Output, cx);
        }
    }

    fn finish_gallery_job(&mut self, cx: &mut Context<Self>) {
        self.gallery.busy = false;
        if std::mem::take(&mut self.gallery.refresh_outputs) {
            self.refresh_output_gallery(cx);
        }
        cx.notify();
    }

    fn load_gallery(&mut self, kind: GalleryKind, cx: &mut Context<Self>) {
        if self.gallery.busy {
            return;
        }
        if self.gallery.kind != kind {
            self.gallery.items = Arc::default();
        }
        self.gallery.kind = kind;
        self.gallery.preview = None;
        self.gallery.busy = true;
        self.gallery.notice = Some("正在读取图库…".into());
        cx.notify();
        let job = cx.background_spawn(async move { Gallery::local()?.list(kind) });
        cx.spawn(async move |this, cx| {
            let result = job.await;
            let _ = this.update(cx, |this, cx| {
                match result {
                    Ok(listing) => this.finish_gallery(listing, None),
                    Err(error) => {
                        this.gallery.items = Arc::default();
                        this.gallery.notice = Some(format!("读取失败：{error}").into());
                    }
                }
                this.finish_gallery_job(cx);
            });
        })
        .detach();
    }

    fn import_gallery(&mut self, cx: &mut Context<Self>) {
        if self.gallery.busy {
            return;
        }
        let kind = self.gallery.kind;
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("选择图片".into()),
        });
        let executor = cx.background_executor().clone();
        self.gallery.busy = true;
        self.gallery.notice = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let outcome = async {
                let Some(paths) = paths.await.context("文件选择已取消")?? else {
                    return Ok(None);
                };
                executor
                    .spawn(async move { import_paths(kind, paths).map(Some) })
                    .await
            }
            .await;
            let _ = this.update(cx, |this, cx| {
                match outcome {
                    Ok(Some((listing, notice))) => this.finish_gallery(listing, Some(notice)),
                    Ok(None) => {}
                    Err(error) => this.gallery.notice = Some(format!("导入失败：{error}").into()),
                }
                this.finish_gallery_job(cx);
            });
        })
        .detach();
    }

    fn finish_gallery(&mut self, listing: GalleryListing, notice: Option<String>) {
        self.gallery.items = Arc::new(listing.items);
        self.gallery.notice = match (notice, listing.skipped) {
            (Some(notice), 0) => Some(notice.into()),
            (Some(notice), skipped) => Some(format!("{notice} · {skipped} 条记录无法读取").into()),
            (None, 0) => None,
            (None, skipped) => Some(format!("{skipped} 条记录无法读取").into()),
        };
    }

    pub fn gallery_panel(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let gallery = &self.gallery;
        let kind = gallery.kind;
        let route = [
            (GalleryKind::Material, "素材"),
            (GalleryKind::Output, "出图"),
        ];
        let tabs = route
            .into_iter()
            .enumerate()
            .map(|(index, (target, label))| {
                let button = Button::new(("gallery-tab", index))
                    .label(label)
                    .disabled(gallery.busy && kind != target);
                (if target == kind {
                    button.primary()
                } else {
                    button.ghost()
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.gallery.kind != target {
                        this.load_gallery(target, cx);
                    } else if this.gallery.preview.is_some() {
                        this.gallery.preview = None;
                        cx.notify();
                    }
                }))
            });
        let import_label = match kind {
            GalleryKind::Material => "导入素材",
            GalleryKind::Output => "导入出图",
        };
        let panel = div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(theme::SURFACE))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(div().flex().items_center().gap_1().children(tabs))
                    .child(
                        Button::new("import-gallery")
                            .label(import_label)
                            .disabled(gallery.busy)
                            .on_click(cx.listener(|this, _, _, cx| this.import_gallery(cx))),
                    ),
            )
            .children(gallery.notice.iter().map(|notice| {
                div()
                    .text_sm()
                    .text_color(rgb(theme::MUTED))
                    .child(notice.clone())
            }));

        if let Some(item) = &gallery.preview {
            let original = item.original.clone();
            let illustration = item.clone();
            return panel.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap_2()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Button::new("back-to-gallery")
                                    .ghost()
                                    .label("返回图库")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.gallery.preview = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                div()
                                    .min_w_0()
                                    .flex_1()
                                    .text_ellipsis()
                                    .child(item.name.clone()),
                            )
                            .child(
                                Button::new("open-as-illustration")
                                    .label("在插画中打开")
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.open_gallery_illustration(illustration.clone(), cx);
                                    })),
                            )
                            .child(
                                Button::new("show-original")
                                    .ghost()
                                    .label("打开原图")
                                    .on_click(move |_, _, cx| cx.open_with_system(&original)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .rounded_md()
                            .bg(rgb(theme::CANVAS))
                            .child(
                                img(item.original.clone())
                                    .size_full()
                                    .object_fit(ObjectFit::Contain),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(theme::MUTED))
                            .child(format!("{} × {}", item.width, item.height)),
                    ),
            );
        }

        if gallery.items.is_empty() {
            if gallery.busy {
                return panel;
            }
            let empty = if kind == GalleryKind::Material {
                "暂无素材"
            } else {
                "暂无出图"
            };
            return panel.child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(rgb(theme::MUTED))
                    .child(empty),
            );
        }

        let columns = ((width - 32.0) / 168.0).floor().max(1.0) as usize;
        let items = gallery.items.clone();
        let view = cx.entity().downgrade();
        let list_id = if kind == GalleryKind::Material {
            "material-grid"
        } else {
            "output-grid"
        };
        let grid = uniform_list(
            list_id,
            items.len().div_ceil(columns),
            move |range, _, _| {
                range
                    .map(|row| {
                        let cards = items
                            .iter()
                            .skip(row * columns)
                            .take(columns)
                            .enumerate()
                            .map(|(col, item)| {
                                let item = item.clone();
                                let view = view.clone();
                                div()
                                    .id(("gallery-card", row * columns + col))
                                    .min_w_0()
                                    .flex_1()
                                    .cursor_pointer()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(theme::BORDER))
                                    .overflow_hidden()
                                    .hover(|card| card.bg(rgb(theme::TOOLBAR)))
                                    .child(
                                        div().h(px(115.)).bg(rgb(theme::CANVAS)).child(
                                            img(item.thumbnail.clone())
                                                .size_full()
                                                .object_fit(ObjectFit::Contain),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .px_2()
                                            .py_1()
                                            .text_sm()
                                            .text_ellipsis()
                                            .child(item.name.clone()),
                                    )
                                    .on_click(move |_, _, cx| {
                                        let _ = view.update(cx, |studio, cx| {
                                            studio.gallery.preview = Some(item.clone());
                                            cx.notify();
                                        });
                                    })
                            });
                        let blanks = (items.len().saturating_sub(row * columns).min(columns)
                            ..columns)
                            .map(|_| div().flex_1());
                        div()
                            .flex()
                            .gap_3()
                            .pb_3()
                            .w_full()
                            .children(cards)
                            .children(blanks)
                    })
                    .collect()
            },
        )
        .flex_1()
        .min_h_0()
        .w_full();
        panel.child(grid)
    }
}

fn import_paths(kind: GalleryKind, paths: Vec<PathBuf>) -> Result<(GalleryListing, String)> {
    let gallery = Gallery::local()?;
    let mut saved = 0;
    let mut errors = Vec::new();
    for path in paths {
        match gallery.import(kind, &path) {
            Ok(_) => saved += 1,
            Err(error) => errors.push(format!("{}：{error}", path.display())),
        }
    }
    let notice = if let Some(error) = errors.first() {
        format!("已导入 {saved} 张，{} 张失败 · {error}", errors.len())
    } else {
        format!("已导入 {saved} 张")
    };
    Ok((gallery.list(kind)?, notice))
}
