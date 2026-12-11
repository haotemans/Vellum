use crate::{Studio, prompt_input::artist_catalog_matcher, theme};
use gpui::{
    Context, Div, Entity, EntityInputHandler as _, MouseButton, SharedString, Subscription, Window,
    div, prelude::*, px, rgb,
};
use gpui_component::{
    Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    slider::{Slider, SliderEvent, SliderState},
};
use huige_core::{
    novelai_prompt::{WeightedArtist, editable_artists},
    tags::PromptFormat,
};

#[derive(Default)]
pub struct ArtistWeights {
    source: SharedString,
    artists: Vec<WeightedArtist>,
    active: Option<WeightEditor>,
}

struct WeightEditor {
    index: usize,
    slider: Entity<SliderState>,
    _subscription: Subscription,
}

impl ArtistWeights {
    pub fn close(&mut self) {
        self.active = None;
    }

    fn refresh(&mut self, source: SharedString) {
        if self.source == source {
            return;
        }
        self.artists = editable_artists(&source, artist_catalog_matcher());
        self.source = source;
        self.close();
    }
}

impl Studio {
    fn toggle_artist_weight(&mut self, index: usize, cx: &mut Context<Self>) {
        let panel = &mut self.artist_weights;
        if panel
            .active
            .as_ref()
            .is_some_and(|editor| editor.index == index)
        {
            panel.close();
        } else if let Some(artist) = panel.artists.get(index) {
            let weight = artist.weight;
            let slider = cx.new(|_| {
                SliderState::new()
                    .min(weight.floor().min(0.0))
                    .max(weight.ceil().max(2.0))
                    .step(0.05)
                    .default_value(weight)
            });
            let subscription = cx.subscribe(&slider, |_, _, _: &SliderEvent, cx| cx.notify());
            panel.active = Some(WeightEditor {
                index,
                slider,
                _subscription: subscription,
            });
        }
        cx.notify();
    }

    fn apply_artist_weight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let panel = &mut self.artist_weights;
        let current = self.prompt.read(cx).value();
        if panel.source != current {
            panel.refresh(current);
            cx.notify();
            return;
        }
        let Some(editor) = &panel.active else { return };
        let artist = &panel.artists[editor.index];
        let weight = editor.slider.read(cx).value().start();
        if weight == artist.weight {
            return;
        }
        let start = current[..artist.range.start].encode_utf16().count();
        let end = start + current[artist.range.clone()].encode_utf16().count();
        let replacement = artist.with_weight(weight);
        let mut expected = current.to_string();
        expected.replace_range(artist.range.clone(), &replacement);
        let updated = editable_artists(&expected, |tag| {
            panel.artists.iter().any(|artist| artist.tag == tag)
        });
        if updated.len() != panel.artists.len()
            || updated
                .get(editor.index)
                .is_none_or(|updated| updated.tag != artist.tag)
        {
            panel.close();
            cx.notify();
            return;
        }
        self.prompt.update(cx, |input, cx| {
            input.replace_text_in_range(Some(start..end), &replacement, window, cx);
        });
        panel.artists = updated;
        panel.source = self.prompt.read(cx).value();
        cx.notify();
    }

    pub fn artist_weight_panel(&mut self, cx: &mut Context<Self>) -> Option<Div> {
        if self.tag_prompt_format(cx) != PromptFormat::NovelAi {
            return None;
        }
        self.artist_weights.refresh(self.prompt.read(cx).value());
        let panel = &self.artist_weights;
        if panel.artists.is_empty() {
            return None;
        }

        let style = ButtonCustomVariant::new(cx)
            .color(rgb(theme::TOOLBAR).into())
            .foreground(rgb(theme::TEXT).into())
            .border(rgb(theme::BORDER).into())
            .hover(rgb(theme::SELECTED).into());
        let selected_style = style
            .color(rgb(theme::SELECTED).into())
            .foreground(rgb(theme::ACCENT).into());
        let chips = panel.artists.iter().enumerate().map(|(index, artist)| {
            let active = panel.active.as_ref().filter(|editor| editor.index == index);
            let weight = active.map_or(artist.weight, |editor| {
                editor.slider.read(cx).value().start()
            });
            Button::new(("artist-weight", index))
                .small()
                .rounded(px(12.))
                .custom(if active.is_some() {
                    selected_style
                } else {
                    style
                })
                .child(
                    div()
                        .max_w(px(120.))
                        .text_ellipsis()
                        .child(artist.tag.clone()),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(theme::ACCENT))
                        .child(format!("{weight:.2}")),
                )
                .tooltip(format!("调整 {} 的权重", artist.tag))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle_artist_weight(index, cx)))
        });
        let panel_body = div()
            .flex()
            .flex_col()
            .gap_1()
            .text_sm()
            .child(div().flex().flex_wrap().gap_1().children(chips));
        Some(panel_body.when_some(panel.active.as_ref(), |row, editor| {
            let slider = editor.slider.clone();
            let artist = &panel.artists[editor.index];
            row.child(
                div()
                    .id("artist-weight-editor")
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .bg(rgb(theme::TOOLBAR))
                    .child(div().text_xs().text_ellipsis().child(artist.tag.clone()))
                    .child(
                        div()
                            .id("artist-weight-slider")
                            .flex()
                            .w_full()
                            .items_center()
                            .gap_2()
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.apply_artist_weight(window, cx)
                                }),
                            )
                            .on_mouse_up_out(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| {
                                    this.apply_artist_weight(window, cx)
                                }),
                            )
                            .child(
                                Slider::new(&slider)
                                    .bg(rgb(theme::ACCENT))
                                    .text_color(rgb(theme::SURFACE)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(theme::ACCENT))
                                    .child(format!("{:.2}", slider.read(cx).value().start())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_1()
                            .child(
                                Button::new("reset-artist-weight")
                                    .ghost()
                                    .small()
                                    .label("重置")
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        slider.update(cx, |state, cx| {
                                            state.set_value(1.0, window, cx)
                                        });
                                        this.apply_artist_weight(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("finish-artist-weight")
                                    .ghost()
                                    .small()
                                    .label("完成")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.apply_artist_weight(window, cx);
                                        this.artist_weights.close();
                                        cx.notify();
                                    })),
                            ),
                    ),
            )
        }))
    }
}
