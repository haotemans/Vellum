use crate::theme;
use gpui::{Context, Div, Entity, SharedString, Subscription, Window, div, prelude::*, px, rgb};
use gpui_component::{
    IndexPath, Sizable,
    select::{Select, SelectItem, SelectState},
    slider::{Slider, SliderEvent, SliderState},
};
use huige_core::generation_settings::{
    NOVELAI_CFG_DEFAULT, NOVELAI_CFG_MAX, NOVELAI_CFG_MIN, NOVELAI_CFG_STEP, NovelAiResolution,
    NovelAiSampler,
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

#[derive(Clone, Copy)]
struct ResolutionItem(NovelAiResolution);

impl SelectItem for ResolutionItem {
    type Value = NovelAiResolution;

    fn title(&self) -> SharedString {
        let (width, height) = self.0.dimensions();
        format!("{width} × {height} · {}", self.0.label()).into()
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }
}

pub struct GenerationSettings {
    cfg: Entity<SliderState>,
    sampler: Entity<SelectState<Vec<SamplerItem>>>,
    resolution: Entity<SelectState<Vec<ResolutionItem>>>,
    _cfg_subscription: Subscription,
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
        let resolution = cx.new(|cx| {
            SelectState::new(
                NovelAiResolution::ALL
                    .into_iter()
                    .map(ResolutionItem)
                    .collect::<Vec<_>>(),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        let cfg_subscription = cx.subscribe(&cfg, |_, _, _: &SliderEvent, cx| cx.notify());
        Self {
            cfg,
            sampler,
            resolution,
            _cfg_subscription: cfg_subscription,
        }
    }

    pub fn panel(&self, cx: &mut Context<Studio>) -> Div {
        let label = |name| {
            div()
                .w(px(48.))
                .flex_shrink_0()
                .text_xs()
                .text_color(rgb(theme::MUTED))
                .child(name)
        };
        let value = self.cfg.read(cx).value().start();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::TOOLBAR))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(label("CFG"))
                    .child(
                        Slider::new(&self.cfg)
                            .bg(rgb(theme::ACCENT))
                            .text_color(rgb(theme::SURFACE)),
                    )
                    .child(
                        div()
                            .w(px(27.))
                            .flex_shrink_0()
                            .text_right()
                            .text_xs()
                            .text_color(rgb(theme::ACCENT))
                            .child(format!("{value:.1}")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(label("采样器"))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(Select::new(&self.sampler).small().w_full()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(label("分辨率"))
                    .child(
                        div()
                            .min_w_0()
                            .flex_1()
                            .child(Select::new(&self.resolution).small().w_full()),
                    ),
            )
    }
}
