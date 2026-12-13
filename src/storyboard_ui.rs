use crate::{Studio, theme};
use gpui::{AnyElement, Context, Div, Entity, ObjectFit, SharedString, Window, div, img, prelude::*, px, rgb};
use gpui_component::{
    Sizable,
    button::{Button, ButtonCustomVariant, ButtonVariants},
    input::{Input, InputState},
};
use huige_core::{panel_canvas::{ColorLayer,PanelCanvas,TextBox},sync::{Snapshot,Store,Origin,Command,TextState}, storyboard::Storyboard};
use std::collections::BTreeSet;

pub(crate) struct StoryboardUi {
    board: Storyboard,
    pub(crate) store: Store,
    pub(crate) version: i64,
    pub(crate) text: TextState,
    pub(crate) current: Option<(usize, usize)>,
    expanded: BTreeSet<usize>,
    sample_open: bool,
    input: Entity<InputState>,
    box_input: Entity<InputState>,
    box_selected: Option<usize>,
    notice: Option<SharedString>,
}

impl StoryboardUi {
    pub(crate) fn new(store: Store, state: Snapshot, window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let Snapshot {board, version, text} = state;
        let mut ui = Self {
            store, version, text, board, notice: None, current: None,
            expanded: BTreeSet::new(),
            sample_open: true,
            input: cx.new(|cx| InputState::new(window, cx).auto_grow(3, 6).placeholder("画面、镜头或对白草稿")),
            box_input:cx.new(|cx| InputState::new(window,cx).auto_grow(2,4).placeholder("文字框内容")),
            box_selected:None,
        };
        ui.restore_selection(window,cx);
        ui
    }

    fn canvas(&self) -> PanelCanvas {
        self.current.and_then(|(s,p)|self.board.panel_canvas(s,p).ok()).unwrap_or_default()
    }

    pub(crate) fn reload_note(&self,window:&mut Window,cx:&mut Context<Studio>) {
        let note=self.note().to_owned();
        self.input.update(cx,|input,cx|input.set_value(note,window,cx));
    }

    fn note(&self) -> &str {
        self.current.map_or("", |(s,p)| self.board.scenes()[s].panels[p].as_str())
    }

    fn restore_selection(&mut self, window: &mut Window, cx: &mut Context<Studio>) {
        self.current = self.text.selected.and_then(|s| Some((s.scene?.checked_sub(1)?,s.panel.checked_sub(1)?)))
            .filter(|&(s,p)|self.board.scenes().get(s).is_some_and(|scene| p<scene.panels.len()));
        if let Some((s,_)) = self.current { self.expanded.insert(s); }
        self.box_selected = None;
        let note = self.note().to_owned();
        self.input.update(cx, |input,cx| input.set_value(note,window,cx));
    }

    pub(crate) fn needs_reload(&self, state: &Snapshot) -> bool {
        self.board != state.board || self.text.selected != state.text.selected
    }

    pub(crate) fn refresh(&mut self, state: Snapshot, window: &mut Window, cx: &mut Context<Studio>) {
        let reload = self.needs_reload(&state);
        self.version = state.version;
        self.text = state.text;
        self.board = state.board;
        if reload { self.restore_selection(window,cx); }
    }

    pub(crate) fn apply(&mut self, command: Command, origin: Origin) -> std::io::Result<()> {
        let state = self.store.apply(self.version, command, origin)?;
        self.version = state.version;
        self.text = state.text;
        self.board = state.board;
        Ok(())
    }

    fn save(&mut self, next: Storyboard, origin: Origin) -> std::io::Result<()> {
        let state = self.store.replace_board(self.version, next, origin)?;
        self.version = state.version;
        self.board = state.board;
        self.text = state.text;
        Ok(())
    }
}

impl Studio {
    pub(crate) fn active_story_scene(&self) -> std::io::Result<huige_core::scene_plan::SceneSnapshot> {
        let (scene,_) = self.storyboard.current.ok_or_else(|| std::io::Error::other("请先选择自建分镜"))?;
        self.storyboard.board.scene_snapshot(scene)
    }

    pub(crate) fn commit_story_scene_plan(&mut self, plan: &huige_core::scene_plan::ScenePlan,
        window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<huige_core::scene_plan::ScenePlanReceipt>
    {
        if self.workspace != crate::workspace::Workspace::Comic || !self.can_leave_story_panel(cx) {
            return Err(std::io::Error::other("请回到目标幕并保存或还原备注"));
        }
        let current = self.active_story_scene()?;
        if current.scene_number() != plan.source().scene_number() {
            return Err(std::io::Error::other(format!("请返回第 {:02} 幕继续确认，无需重新请求", plan.source().scene_number())));
        }
        if current != *plan.source() {
            return Err(std::io::Error::other("目标幕内容已改，请重新生成提案"));
        }
        let mut next = self.storyboard.board.clone();
        let receipt = next.apply_scene_plan(plan)?;
        self.storyboard.save(next, Origin::Agent)?;
        self.open_story_panel(plan.source().scene_number()-1,plan.source().existing_count(),window,cx);
        Ok(receipt)
    }

    pub(crate) fn revert_story_scene_plan(&mut self, receipt: &huige_core::scene_plan::ScenePlanReceipt,
        window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<()>
    {
        if self.workspace != crate::workspace::Workspace::Comic || !self.can_leave_story_panel(cx) {
            return Err(std::io::Error::other("请回到目标幕并保存或还原备注"));
        }
        let snapshot = receipt.plan().source();
        let scene = self.active_story_scene()?;
        if scene.scene_number() != snapshot.scene_number() {
            return Err(std::io::Error::other("请切回刚才写入的那一幕再撤销"));
        }
        let mut next = self.storyboard.board.clone();
        next.undo_scene_plan(receipt)?;
        self.storyboard.save(next, Origin::Agent)?;
        if self.storyboard.current.is_some_and(|(_,p)| p >= snapshot.existing_count()) {
            self.storyboard.current = None;
            self.open_story_panel(snapshot.scene_number()-1,snapshot.existing_count()-1,window,cx);
        } else {
            cx.notify();
        }
        Ok(())
    }

    fn can_leave_canvas_box(&mut self,cx:&mut Context<Self>)->bool {
        if self.storyboard.current.is_some() {
            if let Some(i)=self.storyboard.box_selected {
                if let Some(saved)=self.storyboard.canvas().boxes.get(i) {
                    if self.storyboard.box_input.read(cx).value().as_ref()!=saved.text.as_str() {
                        self.storyboard.notice=Some("先保存或还原当前文字框".into());
                        cx.notify();
                        return false;
                    }
                }
            }
        }
        true
    }

    pub(crate) fn can_leave_story_panel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.storyboard.current.is_some() && self.storyboard.input.read(cx).value().as_ref() != self.storyboard.note() {
            self.storyboard.notice = Some("先保存或还原当前分镜备注".into());
            cx.notify();
            return false;
        }
        self.can_leave_canvas_box(cx)
    }

    fn open_story_panel(&mut self, sid: usize, pid: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.storyboard.current == Some((sid,pid)) || !self.can_leave_story_panel(cx) { return; }
        self.storyboard.current = Some((sid,pid));
        self.storyboard.box_selected = None;
        self.storyboard.expanded.insert(sid);
        self.storyboard.notice = None;
        let note = self.storyboard.note().to_owned();
        self.storyboard.input.update(cx, |input,cx| input.set_value(note,window,cx));
        self.inspector = 1;
        cx.notify();
    }

    fn add_story_item(&mut self, scene: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_leave_story_panel(cx) { return; }
        let command = match scene {
            Some(s) => Command::AddPanel { scene: s+1 },
            None => Command::AddScene,
        };
        match self.storyboard.apply(command, Origin::Gui) {
            Ok(()) => {
                let scenes = self.storyboard.board.scenes();
                let s = scene.unwrap_or(scenes.len()-1);
                self.open_story_panel(s,scenes[s].panels.len()-1,window,cx);
            }
            Err(error) => { self.storyboard.notice = Some(error.to_string().into()); cx.notify(); }
        }
    }

    fn save_story_note(&mut self, cx: &mut Context<Self>) {
        let Some((s,p)) = self.storyboard.current else { return; };
        let note = self.storyboard.input.read(cx).value().to_string();
        let command = Command::Note { scene:s+1, panel:p+1, text:note };
        self.storyboard.notice = Some(match self.storyboard.apply(command, Origin::Gui) {
            Ok(()) => "已保存".into(),
            Err(error) => error.to_string().into(),
        });
        cx.notify();
    }

    pub(crate) fn storyboard_rail(&self, cx: &mut Context<Self>) -> Div {
        let current = self.storyboard.current;
        let frame_row = |id, index: usize, selected: bool, preview: AnyElement| {
            let style = ButtonCustomVariant::new(cx)
                .color(rgb(if selected { theme::SELECTED } else { theme::SURFACE }).into())
                .foreground(rgb(if selected { theme::ACCENT } else { theme::MUTED }).into())
                .border(rgb(if selected { theme::ACCENT } else { theme::BORDER }).into())
                .hover(rgb(theme::TOOLBAR).into());
            Button::new(id)
                .small()
                .w_full()
                .h(px(58.))
                .custom(style)
                .tooltip(format!("分镜 {:02}", index + 1))
                .child(
                    div().flex().items_center().min_w_0().gap_2()
                        .child(preview)
                        .child(div().flex_shrink_0().text_xs().child(format!("{:02}", index + 1))),
                )
        };
        let scenes = self.storyboard.board.scenes().iter().enumerate().map(|(s,scene)| {
            let opened = self.storyboard.expanded.contains(&s);
            let panels = (0..if opened { scene.panels.len() } else { 0 }).map(|p| {
                let canvas = self.storyboard.board.panel_canvas(s, p).unwrap_or_default();
                frame_row(
                    ("draft-panel", s * 100 + p),
                    p,
                    current == Some((s, p)),
                    panel_thumbnail(&canvas).into_any_element(),
                )
                .on_click(cx.listener(move |this,_,window,cx| this.open_story_panel(s,p,window,cx)))
            }).collect::<Vec<_>>();
            div().flex().flex_col().gap_1()
                .child(Button::new(("story-scene",s)).ghost().small().w_full()
                    .label(format!("{} 第 {:02} 幕 · {} 格", if opened { "▾" } else { "▸" },s+1,scene.panels.len()))
                    .on_click(cx.listener(move |this,_,_,cx| {
                        if !this.storyboard.expanded.remove(&s) { this.storyboard.expanded.insert(s); }
                        cx.notify();
                    })))
                .when(opened, |group| group.child(div().flex().flex_col().gap_1().children(panels)
                    .child(Button::new(("new-story-panel",s)).ghost().small()
                        .label("＋ 分镜").on_click(cx.listener(move |this,_,window,cx| this.add_story_item(Some(s),window,cx))))))
        }).collect::<Vec<_>>();
        let sample = (0usize..if self.storyboard.sample_open { 4 } else { 0 }).map(|p| {
            let art = img(self.sample_thumbnails[p].clone())
                .w(px(38.))
                .h(px(47.))
                .object_fit(ObjectFit::Cover)
                .rounded(px(3.));
            frame_row(
                ("sample-panel", p),
                p,
                current.is_none() && self.selected == p,
                art.into_any_element(),
            )
                .on_click(cx.listener(move |this,_,_,cx| {
                    if !this.can_leave_story_panel(cx) { return; }
                    this.storyboard.current = None;
                    this.storyboard.notice = None;
                    this.selected = p;
                    this.inspector = 1;
                    cx.notify();
                }))
        }).collect::<Vec<_>>();
        div().flex().flex_col().gap_2()
            .child(div().flex().items_center().justify_between().gap_1()
                .child(div().text_sm().child("创作过程"))
                .child(Button::new("new-story-scene").small().outline().label("＋ 幕")
                    .on_click(cx.listener(|this,_,window,cx| this.add_story_item(None,window,cx)))))
            .children(scenes)
            .child(div().border_t_1().border_color(rgb(theme::BORDER)).pt_1()
                .child(Button::new("toggle-sample-scene").small().ghost().w_full()
                    .label(if self.storyboard.sample_open { "▾ 示例 · 末班车" } else { "▸ 示例 · 末班车" })
                    .on_click(cx.listener(|this,_,_,cx| { this.storyboard.sample_open = !this.storyboard.sample_open; cx.notify(); })))
                .when(self.storyboard.sample_open, |group| group.child(div().flex().flex_col().gap_1().children(sample))))
            .children(self.storyboard.notice.iter().map(|msg| div().text_xs().text_color(rgb(theme::MUTED)).child(msg.clone())))
    }

    pub(crate) fn storyboard_preview(&self, available_w:f32, available_h:f32) -> Div {
        let w=(available_w-36.).min((available_h-20.)*1.30).clamp(96.,600.);
        div().flex_1().h_full().bg(rgb(theme::CANVAS)).flex().items_center().justify_center().p_3()
            .child(render_panel_canvas(&self.storyboard.canvas(),w,w/1.30,self.storyboard.box_selected))
    }

    fn edit_panel_canvas(&mut self, f:impl FnOnce(&mut PanelCanvas), cx:&mut Context<Self>) -> bool {
        let Some((s,p))=self.storyboard.current else {return false};
        let mut canvas=self.storyboard.canvas();
        f(&mut canvas);
        let mut next=self.storyboard.board.clone();
        let result=next.set_panel_canvas(s,p,canvas).and_then(|()|self.storyboard.save(next, Origin::Gui));
        let ok=result.is_ok();
        self.storyboard.notice=result.err().map(|e|e.to_string().into());
        cx.notify();
        ok
    }

    fn select_panel_box(&mut self,index:usize,window:&mut Window,cx:&mut Context<Self>) {
        if !self.can_leave_canvas_box(cx) {return;}
        let canvas=self.storyboard.canvas();
        let Some(item)=canvas.boxes.get(index) else {return};
        self.storyboard.box_selected=Some(index);
        self.storyboard.box_input.update(cx,|input,cx|input.set_value(item.text.clone(),window,cx));
        cx.notify();
    }

    fn canvas_inspector(&self,cx:&mut Context<Self>) -> Div {
        let canvas=self.storyboard.canvas();
        let layer_count=canvas.layers.len();
        let layers=canvas.layers.iter().enumerate().map(|(i,l)| Button::new(("canvas-layer",i)).small().ghost()
            .label(format!("{} {}",if l.hidden {"○"} else {"●"},l.name))
            .tooltip("显示 / 隐藏图层")
            .on_click(cx.listener(move |this,_,_,cx| {this.edit_panel_canvas(|c| {
                if let Some(l)=c.layers.get_mut(i){ l.hidden=!l.hidden; }
            },cx); }))).collect::<Vec<_>>();
        let selected=self.storyboard.box_selected;
        let boxes=canvas.boxes.iter().enumerate().map(|(i,_)|{
            let b=Button::new(("select-box",i)).small().label(format!("{}",i+1));
            (if selected==Some(i){b.primary()}else{b.ghost()})
                .on_click(cx.listener(move |this,_,window,cx|this.select_panel_box(i,window,cx)))
        }).collect::<Vec<_>>();
        let arrows=[("left","←",-40,0),("right","→",40,0),("up","↑",0,-40),("down","↓",0,40)].into_iter()
            .map(|(id,label,dx,dy)|Button::new(id).ghost().small().label(label)
                .on_click(cx.listener(move |this,_,_,cx|{
                    let Some(i)=this.storyboard.box_selected else{return};
                    this.edit_panel_canvas(|c| if let Some(b)=c.boxes.get_mut(i){
                        b.x=(i32::from(b.x)+dx).clamp(0,1000-i32::from(b.w)) as u16;
                        b.y=(i32::from(b.y)+dy).clamp(0,850) as u16;
                    },cx);
                }))).collect::<Vec<_>>();
        div().flex().flex_col().gap_2()
            .child(div().flex().items_center().justify_between().child("图层")
                .when(layer_count<8,|row|row.child(Button::new("add-color-layer").small().ghost().label("＋ 色块")
                    .on_click(cx.listener(move |this,_,_,cx|{
                        this.edit_panel_canvas(|c|c.layers.push(ColorLayer{name:format!("色块 {}",layer_count+1),
                            color:if layer_count%2==0{0xdad4ed}else{0xebded0},x:100,y:100,w:800,h:800,hidden:false}),cx);
                    })))))
            .child(div().flex().flex_wrap().gap_1().children(layers))
            .child(div().flex().items_center().justify_between().child("文字框")
                .when(boxes.len()<8,|row|row.child(Button::new("add-canvas-box").small().ghost().label("＋ 文字框")
                    .on_click(cx.listener(|this,_,window,cx|{
                        if !this.can_leave_canvas_box(cx) {return;}
                        let i=this.storyboard.canvas().boxes.len();
                        if this.edit_panel_canvas(|c|c.boxes.push(TextBox{text:"新文字".into(),x:140,
                            y:(100+i*95).min(850) as u16,w:460}),cx){
                            this.select_panel_box(i,window,cx);
                        }
                    })))))
            .child(div().flex().flex_wrap().gap_1().children(boxes))
            .when_some(selected,|body,i|body
                .child(Input::new(&self.storyboard.box_input).w_full())
                .child(div().flex().flex_wrap().gap_1().children(arrows)
                    .child(Button::new("save-canvas-box").small().outline().label("保存文字")
                        .on_click(cx.listener(move |this,_,_,cx|{
                            let text=this.storyboard.box_input.read(cx).value().to_string();
                            this.edit_panel_canvas(|c|if let Some(b)=c.boxes.get_mut(i){b.text=text;},cx);
                        })))
                    .child(Button::new("revert-canvas-box").small().ghost().label("还原文字")
                        .on_click(cx.listener(move |this,_,window,cx|{
                            if let Some(saved)=this.storyboard.canvas().boxes.get(i) {
                                this.storyboard.box_input.update(cx,|input,cx|input.set_value(saved.text.clone(),window,cx));
                                this.storyboard.notice=None;cx.notify();
                            }
                        })))))
    }

    pub(crate) fn storyboard_properties(&self, cx: &mut Context<Self>) -> Div {
        div().flex().flex_col().gap_2()
            .child(self.canvas_inspector(cx))
            .child("分镜备注").child(Input::new(&self.storyboard.input).w_full())
            .child(div().flex().flex_wrap().gap_1()
                .child(Button::new("save-story-note").small().primary().label("保存")
                    .on_click(cx.listener(|this,_,_,cx| this.save_story_note(cx))))
                .child(Button::new("revert-story-note").small().ghost().label("还原")
                    .on_click(cx.listener(|this,_,window,cx| {
                        let note = this.storyboard.note().to_owned();
                        this.storyboard.input.update(cx, |input,cx| input.set_value(note,window,cx));
                        this.storyboard.notice = None;
                        cx.notify();
                    }))))
            .children(self.storyboard.notice.iter().map(|msg| div().text_xs().text_color(rgb(theme::MUTED)).child(msg.clone())))
    }
}


fn panel_thumbnail(canvas: &PanelCanvas) -> Div {
    let x = |v: u16| px(38. * f32::from(v) / 1000.);
    let y = |v: u16| px(29. * f32::from(v) / 1000.);
    div().relative().flex_shrink_0().w(px(38.)).h(px(29.))
        .overflow_hidden().rounded(px(3.)).bg(rgb(theme::CANVAS))
        .border_1().border_color(rgb(theme::BORDER))
        .children(canvas.layers.iter().filter(|layer| !layer.hidden).map(|layer|
            div().absolute().left(x(layer.x)).top(y(layer.y))
                .w(x(layer.w)).h(y(layer.h)).bg(rgb(layer.color))))
        .children(canvas.boxes.iter().filter(|text| !text.text.trim().is_empty()).map(|text|
            div().absolute().left(x(text.x)).top(y(text.y))
                .w(x(text.w)).h(px(4.)).rounded(px(1.)).bg(rgb(0xfffaf0))
                .border_1().border_color(rgb(theme::MUTED))))
}

pub(crate) fn render_panel_canvas(canvas:&PanelCanvas,w:f32,h:f32,selected:Option<usize>) -> Div {
    let x=|v:u16|px(w*f32::from(v)/1000.);
    let y=|v:u16|px(h*f32::from(v)/1000.);
    div().relative().flex_shrink_0().w(px(w)).h(px(h)).overflow_hidden().bg(rgb(0xffffff))
        .border_1().border_color(rgb(theme::BORDER))
        .children(canvas.layers.iter().filter(|l|!l.hidden).map(|l|
            div().absolute().left(x(l.x)).top(y(l.y)).w(x(l.w)).h(y(l.h)).bg(rgb(l.color))))
        .children(canvas.boxes.iter().enumerate().map(|(i,b)|
            div().absolute().left(x(b.x)).top(y(b.y)).w(x(b.w)).max_h(px(h*0.14))
                .overflow_hidden().rounded_md().p_1().bg(rgb(0xfffaf0))
                .border_1().border_color(rgb(if selected==Some(i){theme::ACCENT}else{0x555060}))
                .text_color(rgb(0x25203a)).text_size(px((w*0.035).clamp(8.,19.)))
                .child(b.text.clone())))
}
