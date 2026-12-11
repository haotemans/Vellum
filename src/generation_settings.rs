use crate::theme;
use gpui::{
    Context, Div, Entity, SharedString, Subscription, Window, div, prelude::*, px, relative, rgb,
};
use gpui_component::{
    IndexPath, Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    select::{Select, SelectItem, SelectState},
    slider::{Slider, SliderEvent, SliderState},
};
use huige_core::generation_settings::{
    NOVELAI_CFG_DEFAULT, NOVELAI_CFG_MAX, NOVELAI_CFG_MIN, NOVELAI_CFG_STEP, NOVELAI_STEPS_DEFAULT,
    NOVELAI_STEPS_MAX, NOVELAI_STEPS_MIN, NovelAiResolution, NovelAiSampler,
};

use crate::Studio;

#[derive(Clone, Copy)]
struct SamplerItem(NovelAiSampler);

impl SelectItem for SamplerItem {
    type Value = NovelAiSampler;

    fn title(&self) -> SharedString {
        self.0.label().into()
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }
}

pub struct GenerationSettings {
    cfg: Entity<SliderState>,
    steps: Entity<SliderState>,
    sampler: Entity<SelectState<Vec<SamplerItem>>>,
    resolution: NovelAiResolution,
    _slider_subscriptions: [Subscription; 2],
}

impl GenerationSettings {
    pub fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let cfg = cx.new(|_| {
            SliderState::new()
                .min(NOVELAI_CFG_MIN)
                .max(NOVELAI_CFG_MAX)
                .step(NOVELAI_CFG_STEP)
                .default_value(NOVELAI_CFG_DEFAULT)
        });
        let steps = cx.new(|_| {
            SliderState::new()
                .min(NOVELAI_STEPS_MIN as f32)
                .max(NOVELAI_STEPS_MAX as f32)
                .step(1.0)
                .default_value(NOVELAI_STEPS_DEFAULT as f32)
        });
        let sampler = cx.new(|cx| {
            SelectState::new(
                NovelAiSampler::ALL
                    .into_iter()
                    .map(SamplerItem)
                    .collect::<Vec<_>>(),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let slider_subscriptions = [&cfg, &steps]
            .map(|slider| cx.subscribe(slider, |_, _, _: &SliderEvent, cx| cx.notify()));
        Self {
            cfg,
            steps,
            sampler,
            resolution: NovelAiResolution::Portrait,
            _slider_subscriptions: slider_subscriptions,
        }
    }

    pub fn panel(&self, cx: &mut Context<Studio>) -> Div {
        let value = self.cfg.read(cx).value().start();
        let preset_style = ButtonCustomVariant::new(cx)
            .color(rgb(theme::TOOLBAR).into())
            .foreground(rgb(theme::TEXT).into())
            .border(rgb(theme::BORDER).into())
            .hover(rgb(theme::SELECTED).into());
        let selected_style = preset_style
            .color(rgb(theme::SELECTED).into())
            .foreground(rgb(theme::ACCENT).into());
        let presets = NovelAiResolution::ALL
            .into_iter()
            .enumerate()
            .map(|(index, resolution)| {
                let (width, height) = resolution.dimensions();
                let (shape_width, shape_height, label) = match resolution {
                    NovelAiResolution::Portrait => (14., 21., "竖图"),
                    NovelAiResolution::Square => (18., 18., "方图"),
                    NovelAiResolution::Landscape => (21., 14., "横图"),
                };
                let (style, outline) = if self.resolution == resolution {
                    (selected_style, theme::ACCENT)
                } else {
                    (preset_style, theme::MUTED)
                };
                Button::new(("resolution-preset", index))
                    .small()
                    .custom(style)
                    .flex_1()
                    .min_w_0()
                    .h(px(38.))
                    .child(
                        div()
                            .w(px(shape_width))
                            .h(px(shape_height))
                            .rounded(px(2.))
                            .border_1()
                            .border_color(rgb(outline)),
                    )
                    .tooltip(format!("{label} · {width} × {height}"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.generation_settings.resolution = resolution;
                        cx.notify();
                    }))
            });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .my_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(rgb(theme::MUTED))
                            .child("CFG"),
                    )
                    .child(
                        Slider::new(&self.cfg)
                            .min_w(px(20.))
                            .bg(rgb(theme::ACCENT))
                            .text_color(rgb(theme::SURFACE)),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .w(px(23.))
                            .text_right()
                            .text_xs()
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("{value:.1}")),
                    )
                    .child(
                        div()
                            .w(relative(0.53))
                            .max_w(px(158.))
                            .min_w_0()
                            .flex_shrink_0()
                            .child(
                                Select::new(&self.sampler)
                                    .small()
                                    .w_full()
                                    .menu_width(px(180.)),
                            ),
                    ),
            )
            .child(div().flex().gap_2().children(presets))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().text_xs().text_color(rgb(theme::MUTED)).child("步数"))
                    .child(
                        Slider::new(&self.steps)
                            .bg(rgb(theme::ACCENT))
                            .text_color(rgb(theme::SURFACE)),
                    )
                    .child(
                        div()
                            .w(px(23.))
                            .flex_shrink_0()
                            .text_right()
                            .text_xs()
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("{:.0}", self.steps.read(cx).value().start())),
                    ),
            )
    }
}
