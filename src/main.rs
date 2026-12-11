mod page;
mod workspace;
mod theme;

use anyhow::{Context as _, Result, bail};
use gpui::{App, Application, Bounds, Context, Entity, MouseButton, Point, Pixels, RenderImage, SharedString, Subscription, Window, WindowBounds, WindowOptions, div, img, point, prelude::*, px, rgb, size};
use gpui_component::{Root, button::{Button, ButtonVariants}, input::{Input, InputEvent, InputState}};
use image::{Frame, RgbaImage};
use std::{path::PathBuf, sync::Arc, time::{Instant, SystemTime, UNIX_EPOCH}};


fn as_gpui_image(pixmap: resvg::tiny_skia::Pixmap) -> Result<Arc<RenderImage>> {
    let width = pixmap.width();
    let height = pixmap.height();
    let mut bytes = pixmap.take();
    for pixel in bytes.chunks_exact_mut(4) { pixel.swap(0, 2); }
    let image = RgbaImage::from_raw(width, height, bytes).context("图像内存大小异常")?;
    Ok(Arc::new(RenderImage::new(smallvec::smallvec![Frame::new(image)])))
}

struct Studio {
    workspace: workspace::Workspace,
    inspector: usize,
    model: usize,
    prompt: Entity<InputState>,
    negative: Entity<InputState>,
    agent_input: Entity<InputState>,
    art: Arc<RenderImage>,
    logo: Arc<RenderImage>,
    renderer: Arc<page::Renderer>,
    inputs: [Entity<InputState>;4],
    _subs: Vec<Subscription>,
    selected: usize,
    zoom: f32,
    offset: Point<Pixels>,
    drag: Option<Point<Pixels>>,
    exporting: bool,
    queue_open: bool,
    status: SharedString,
}

impl Studio {
    fn new(window: &mut Window, cx: &mut Context<Self>, renderer: Arc<page::Renderer>, art: Arc<RenderImage>, logo: Arc<RenderImage>) -> Self {
        let inputs = page::SAMPLE.map(|sample| cx.new(|cx| InputState::new(window, cx).default_value(sample)));
        let subs = inputs.iter().map(|input| cx.subscribe_in(input, window, |_, _, event, _, cx| {
            if matches!(event, InputEvent::Change) { cx.notify(); }
        })).collect();
        let prompt = cx.new(|cx| InputState::new(window, cx).default_value("1girl, masterpiece, best quality"));
        let negative = cx.new(|cx| InputState::new(window, cx));
        let agent_input = cx.new(|cx| InputState::new(window, cx));
        Self { inspector: 0, model: 0, prompt, negative, agent_input, workspace: workspace::Workspace::Comic, art, logo, renderer, inputs, _subs: subs, selected: 0, zoom: 1., offset: point(px(0.), px(0.)), drag: None,
            exporting: false, queue_open: false, status: "测试素材 · 不调用任何云端 API".into() }
    }

    fn export(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.exporting { return; }
        let texts = self.inputs.each_ref().map(|i| i.read(cx).value().to_string());
        let renderer = self.renderer.clone();
        self.exporting = true;
        self.status = "正在导出 4K PNG…".into();
        cx.notify();
        let job = cx.background_spawn(async move {
            let start = Instant::now();
            let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
            let output = std::env::current_dir()?.join(format!("huige-demo-{timestamp}.png"));
            renderer.export(texts.each_ref().map(String::as_str), &output)?;
            Ok::<_, anyhow::Error>((output, start.elapsed().as_millis()))
        });
        cx.spawn(async move |this, cx| {
            let outcome = job.await;
            let _ = this.update(cx, |this, cx| {
                this.exporting = false;
                this.status = match outcome {
                    Ok((path, ms)) => format!("已导出 {} · {ms} ms", path.display()).into(),
                    Err(error) => format!("导出失败：{error}").into(),
                };
                cx.notify();
            });
        }).detach();
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let vw: f32 = viewport.width.into();
        let vh: f32 = viewport.height.into();
        let left_width = (vw * 0.17).clamp(120., 210.);
        let right_width = (vw * 0.26).clamp(210., 320.);
        let available_w = (vw - left_width - right_width - 48.).max(80.);
        let available_h = (vh - if self.queue_open { 300. } else { 220. }).max(80.);
        let fit = (available_w / 768.).min(available_h / 1024.);
        let scale = self.zoom * fit;
        let mut sheet = div().relative().flex_shrink_0().w(px(768. * scale)).h(px(1024. * scale))
            .child(img(self.art.clone()).size_full());
        for ((x,y), input) in page::BUBBLES.into_iter().zip(&self.inputs) {
            let lines = page::lines(input.read(cx).value().as_ref());
            if lines.is_empty() { continue; }
            sheet = sheet.child(div().absolute()
                .left(px(x * scale)).top(px(y * scale)).w(px(270. * scale)).h(px(80. * scale))
                .rounded(px(20. * scale)).border(px(2. * scale)).border_color(rgb(0x283940))
                .bg(rgb(0xfffaf0)).text_color(rgb(0x17272e)).font_family(self.renderer.font().to_owned())
                .text_size(px(21. * scale)).line_height(px(25. * scale))
                .flex().flex_col().items_center().justify_center()
                .children(lines.into_iter().map(|line| div().child(line))));
        }
        let canvas = div().id("canvas").relative().flex_1().h_full().overflow_hidden().bg(rgb(theme::CANVAS))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, e: &gpui::MouseDownEvent, _, _| { this.drag = Some(e.position); }))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _: &gpui::MouseUpEvent, _, _| { this.drag = None; }))
            .on_mouse_move(cx.listener(|this, e: &gpui::MouseMoveEvent, _, cx| {
                if !e.dragging() { this.drag = None; return; }
                if let Some(prev) = this.drag.replace(e.position) {
                    this.offset = this.offset + e.position - prev;
                    cx.notify();
                }
            }))
            .on_scroll_wheel(cx.listener(|this, e: &gpui::ScrollWheelEvent, _, cx| {
                let delta: f32 = e.delta.pixel_delta(px(20.)).y.into();
                this.zoom = (this.zoom * (delta * 0.008).exp()).clamp(0.42, 2.8);
                cx.notify();
            }))
            .child(div().absolute().left(px((available_w + 48. - 768. * scale) / 2.) + self.offset.x).top(px(16.) + self.offset.y).child(sheet));
        let panels = (0usize..4).map(|index| {
            Button::new(("panel", index)).label(format!("{:02}", index+1))
                .on_click(cx.listener(move |this, _, _, cx| { this.selected = index; cx.notify(); }))
        });
        let tabs = workspace::Workspace::ALL.into_iter().enumerate().map(|(index, mode)| {
            let active = self.workspace == mode;
            div().id(("workspace", index)).px_3().py_2().rounded(px(8.))
                .bg(rgb(if active { theme::SELECTED } else { theme::SURFACE }))
                .text_color(rgb(if active { theme::ACCENT } else { theme::TEXT }))
                .child(mode.label())
                .on_click(cx.listener(move |this, _, _, cx| { this.workspace = mode; cx.notify(); }))
        }).collect::<Vec<_>>();
        let comic = self.workspace == workspace::Workspace::Comic;
        let center = if comic { canvas.into_any_element() } else {
            div().flex_1().h_full().bg(rgb(theme::CANVAS)).flex().flex_col().items_center().justify_center().gap_3()
                .child(div().text_size(px(22.)).child(self.workspace.label()))
                .child(div().text_sm().text_color(rgb(theme::MUTED)).child("工作空间功能待接入")).into_any_element()
        };
        let inspector_tabs = ["生成", "属性", "Agent"].into_iter().enumerate().map(|(i, label)| {
            div().id(("inspector", i)).px_3().py_2().rounded(px(4.))
                .bg(rgb(if self.inspector == i { theme::SELECTED } else { theme::SURFACE }))
                .child(label).on_click(cx.listener(move |this, _, _, cx| { this.inspector = i; cx.notify(); }))
        }).collect::<Vec<_>>();
        let models = ["NovelAI", "GPT Image", "Nano Banana", "Seedream", "Anima", "NoobAI", "Krea 2", "MOSS", "ComfyUI"];
        let model_buttons = models.into_iter().enumerate().map(|(i, label)| {
            div().id(("model", i)).px_2().py_1().rounded(px(4.))
                .bg(rgb(if self.model == i { theme::SELECTED } else { theme::TOOLBAR }))
                .child(label).on_click(cx.listener(move |this, _, _, cx| { this.model = i; cx.notify(); }))
        }).collect::<Vec<_>>();
        let generation = div().flex().flex_col().gap_2()
            .child(div().text_size(px(16.)).child("创作设置"))
            .child("生成模型").child(div().flex().flex_wrap().gap_1().children(model_buttons))
            .child("正向提示词").child(Input::new(&self.prompt))
            .child("负向提示词").child(Input::new(&self.negative))
            .child(div().text_sm().text_color(rgb(theme::MUTED)).child("模型参数与参考图接口待接入"))
            .child(div().px_3().py_2().rounded(px(4.)).bg(rgb(theme::TOOLBAR)).text_color(rgb(theme::MUTED)).child("生成图像 · 后端未连接"));
        let agent = div().flex().flex_col().gap_3().child("创作 Agent")
            .child(div().text_sm().text_color(rgb(theme::MUTED)).child("Agent Runtime 尚未连接"))
            .child(Input::new(&self.agent_input));
        div().size_full().flex().flex_col().bg(rgb(theme::SURFACE)).text_color(rgb(theme::TEXT))
            .child(div().min_h(px(48.)).flex_shrink_0().px_2().flex_wrap().flex().items_center().justify_between().border_b_1().border_color(rgb(theme::BORDER))
                .child(div().flex().items_center().gap_4().child(img(self.logo.clone()).w(px(32.)).h(px(32.))).child(div().text_size(px(20.)).child("绘格"))
                    .child(div().flex().flex_wrap().gap_1().children(tabs)))
                .child(div().flex().items_center().gap_2().when(comic, |bar| bar
                    .child(Button::new("zoom-out").label("−").on_click(cx.listener(|this,_,_,cx| { this.zoom=(this.zoom/1.15).max(0.42); cx.notify(); })))
                    .child(format!("{}%", (self.zoom*100.).round() as i32))
                    .child(Button::new("zoom-in").label("+").on_click(cx.listener(|this,_,_,cx| { this.zoom=(this.zoom*1.15).min(2.8); cx.notify(); })))
                    .child(Button::new("reset").label("复位").on_click(cx.listener(|this,_,_,cx| {
                        this.zoom=1.; this.offset=point(px(0.),px(0.)); cx.notify();
                    })))
                    .child(Button::new("export").primary().label("导出 4K PNG").on_click(cx.listener(|this, _, window, cx| this.export(window,cx)))))))
            
            .child(div().flex().flex_1().min_h(px(0.)).overflow_hidden().w_full()
                .child(div().id("project-scroll").w(px(left_width)).flex_shrink_0().h_full().overflow_y_scroll().p_3().flex().flex_col().gap_3()
                    .border_r_1().border_color(rgb(theme::BORDER))
                    .child(div().rounded(px(10.)).bg(rgb(theme::SELECTED)).text_color(rgb(theme::ACCENT)).px_3().py_2().child("创作工作台"))
                    .child(div().text_sm().text_color(rgb(theme::MUTED)).child("工作空间"))
                    .children(workspace::Workspace::ALL.into_iter().enumerate().map(|(i, mode)| div().id(("side-workspace",i)).rounded(px(8.)).px_3().py_2().bg(rgb(if self.workspace == mode { theme::SELECTED } else { theme::SURFACE })).child(mode.label()).on_click(cx.listener(move |this,_,_,cx| { this.workspace=mode; cx.notify(); }))))
                    .child(div().border_t_1().border_color(rgb(theme::BORDER)).pt_3().text_sm().text_color(rgb(theme::MUTED)).child("当前项目"))
                    .child(div().text_sm().text_color(rgb(theme::MUTED)).child(if comic { "末班车 · 四格示例" } else { "尚未创建项目" })))
                .child(div().flex_1().min_w(px(0.)).h_full().flex().flex_col().overflow_hidden()
                    .child(div().flex_shrink_0().px_4().py_2().bg(rgb(theme::TOOLBAR)).border_b_1().border_color(rgb(theme::BORDER)).text_size(px(16.)).child(if comic { "漫画分镜 · 末班车" } else { self.workspace.label() }))
                    .child(div().flex_1().min_h(px(0.)).overflow_hidden().child(center))
                    .when(comic, |body| body.child(div().id("storyboard-strip").flex_shrink_0().overflow_x_scroll().flex().gap_2().p_2().bg(rgb(theme::TOOLBAR)).children((0usize..4).map(|i| div().id(("storyboard-card",i)).flex_shrink_0().w(px(66.)).h(px(56.)).rounded(px(8.)).border_1().border_color(rgb(if self.selected==i {theme::ACCENT} else {theme::BORDER})).bg(rgb(theme::SURFACE)).flex().items_center().justify_center().child(format!("分镜 {:02}",i+1)).on_click(cx.listener(move |this,_,_,cx| {this.selected=i;this.inspector=1;cx.notify();}))))))
                    .child(div().flex_shrink_0().border_t_1().border_color(rgb(theme::BORDER)).p_2()
                        .child(Button::new("queue-toggle").label(if self.queue_open { "收起任务队列" } else { "展开任务队列" }).on_click(cx.listener(|this, _, _, cx| { this.queue_open = !this.queue_open; cx.notify(); })))
                        .when(self.queue_open, |panel| panel.child(div().id("queue-scroll").h(px(80.)).overflow_y_scroll().text_sm().text_color(rgb(theme::MUTED)).child("暂无生成任务")))))
                .child(div().id("inspector-scroll").flex_shrink_0().w(px(right_width)).h_full().overflow_y_scroll().p_3().flex().flex_col().gap_4().bg(rgb(theme::SURFACE))
                    .border_l_1().border_color(rgb(theme::BORDER))
                    .child(div().flex().gap_1().children(inspector_tabs))
                    .when(self.inspector == 0, |panel| panel.child(generation))
                    .when(self.inspector == 2, |panel| panel.child(agent))
                    .when(self.inspector == 1 && comic, |panel| panel.child("分镜")
                    .child(div().flex().flex_wrap().gap_2().children(panels))
                    .child(div().pt_3().child(format!("第 {} 格 · 对白",self.selected+1)))
                    .child(Input::new(&self.inputs[self.selected]))
                    .child(div().text_sm().text_color(rgb(theme::MUTED)).child("滚轮缩放 · 按住左键拖动画布"))
                    .child(div().text_sm().text_color(rgb(theme::MUTED)).child("对白预览与导出最多 20 字"))).when(self.inspector == 1 && !comic, |panel| panel.child("属性").child(div().text_sm().text_color(rgb(theme::MUTED)).child("暂无可编辑对象")))))
            .child(div().flex_shrink_0().min_h(px(32.)).px_4().py_1().text_sm().border_t_1()
                .border_color(rgb(theme::BORDER)).text_color(rgb(theme::MUTED)).child(self.status.clone()))
    }
}

fn main() -> Result<()> {
    let renderer = Arc::new(page::Renderer::new());
    let mut args = std::env::args_os().skip(1);
    if let Some(flag) = args.next() {
        if flag != "--export-demo" { bail!("用法: huige-gpui-poc [--export-demo <path.png>]"); }
        let path = PathBuf::from(args.next().context("请指定输出文件")?);
        let start = Instant::now();
        renderer.export(page::SAMPLE, &path)?;
        println!("{}x{} PNG: {} ({} ms)", page::WIDTH, page::HEIGHT, path.display(), start.elapsed().as_millis());
        return Ok(());
    }
    let art = as_gpui_image(renderer.render(page::RAW_PAGE)?)?;
    let logo = as_gpui_image(renderer.render(include_str!("../assets/huige.svg"))?)?;
    Application::new().run(move |cx: &mut App| {
        gpui_component::init(cx);
        let bounds = Bounds::centered(None, size(px(1100.), px(700.)), cx);
        cx.open_window(WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..WindowOptions::default()
        }, |window, cx| {
            let view = cx.new(|cx| Studio::new(window, cx, renderer, art, logo));
            cx.new(|cx| Root::new(view, window, cx))
        }).expect("无法打开绘格窗口");
        cx.activate(true);
    });
    Ok(())
}
