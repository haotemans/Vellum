use crate::{Studio, theme};
use gpui::{Context, Div, Entity, SharedString, Window, div, prelude::*, px, rgb};
use gpui_component::{
    Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputState},
};
use huige_core::{storage::LocalStore, storyboard::Storyboard};
use std::{collections::BTreeSet, path::PathBuf};

pub(crate) struct StoryboardUi {
    board: Storyboard,
    path: Option<PathBuf>,
    pub(crate) current: Option<(usize, usize)>,
    expanded: BTreeSet<usize>,
    sample_open: bool,
    input: Entity<InputState>,
    notice: Option<SharedString>,
}

impl StoryboardUi {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Studio>) -> Self {
        let path = LocalStore::default_root().map(|root| root.join("projects/storyboard.sqlite"));
        let (board, path, notice) = match path {
            Some(path) => match Storyboard::load(&path) {
                Ok(board) => (board, Some(path), None),
                Err(err) => (Storyboard::default(), None, Some(format!("分镜草稿无法打开：{err}").into())),
            },
            None => (Storyboard::default(), None, Some("未找到本地保存目录".into())),
        };
        Self {
            board, path, notice,
            current: None,
            expanded: BTreeSet::new(),
            sample_open: true,
            input: cx.new(|cx| InputState::new(window, cx).auto_grow(3, 6).placeholder("画面、镜头或对白草稿")),
        }
    }

    fn note(&self) -> &str {
        self.current.map_or("", |(s,p)| self.board.scenes()[s].panels[p].as_str())
    }

    fn save(&mut self, next: Storyboard) -> std::io::Result<()> {
        let path = self.path.as_deref().ok_or_else(|| std::io::Error::other("本地草稿不可写"))?;
        next.save(path, &self.board)?;
        self.board = next;
        Ok(())
    }
}

impl Studio {
    pub(crate) fn active_story_scene(&self) -> std::io::Result<huige_core::scene_agent::SceneSnapshot> {
        let (scene,_) = self.storyboard.current.ok_or_else(|| std::io::Error::other("请先选择自建分镜"))?;
        self.storyboard.board.scene_snapshot(scene)
    }

    pub(crate) fn commit_story_scene_plan(&mut self, plan: &huige_core::scene_agent::ScenePlan,
        window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<huige_core::scene_agent::ScenePlanReceipt>
    {
        if self.workspace != crate::workspace::Workspace::Comic || !self.can_leave_story_panel(cx) {
            return Err(std::io::Error::other("请回到目标幕并保存或还原备注"));
        }
        if self.active_story_scene()? != *plan.source() {
            return Err(std::io::Error::other("选中的幕已切换或内容已改，请重新生成提案"));
        }
        let mut next = self.storyboard.board.clone();
        let receipt = next.apply_scene_plan(plan)?;
        self.storyboard.save(next)?;
        self.open_story_panel(plan.source().scene_number()-1,plan.source().existing_count(),window,cx);
        Ok(receipt)
    }

    pub(crate) fn revert_story_scene_plan(&mut self, receipt: &huige_core::scene_agent::ScenePlanReceipt,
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
        self.storyboard.save(next)?;
        if self.storyboard.current.is_some_and(|(_,p)| p >= snapshot.existing_count()) {
            self.storyboard.current = None;
            self.open_story_panel(snapshot.scene_number()-1,snapshot.existing_count()-1,window,cx);
        } else {
            cx.notify();
        }
        Ok(())
    }

    pub(crate) fn can_leave_story_panel(&mut self, cx: &mut Context<Self>) -> bool {
        if self.storyboard.current.is_some() && self.storyboard.input.read(cx).value().as_ref() != self.storyboard.note() {
            self.storyboard.notice = Some("先保存或还原当前分镜备注".into());
            cx.notify();
            return false;
        }
        true
    }

    fn open_story_panel(&mut self, sid: usize, pid: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.storyboard.current == Some((sid,pid)) || !self.can_leave_story_panel(cx) { return; }
        self.storyboard.current = Some((sid,pid));
        self.storyboard.expanded.insert(sid);
        self.storyboard.notice = None;
        let note = self.storyboard.note().to_owned();
        self.storyboard.input.update(cx, |input,cx| input.set_value(note,window,cx));
        self.inspector = 1;
        cx.notify();
    }

    fn add_story_item(&mut self, scene: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_leave_story_panel(cx) { return; }
        let mut next = self.storyboard.board.clone();
        let added = match scene { Some(sid) => next.add_panel(sid), None => next.add_scene() };
        match added.and_then(|(s,p)| self.storyboard.save(next).map(|()| (s,p))) {
            Ok((s,p)) => self.open_story_panel(s,p,window,cx),
            Err(error) => { self.storyboard.notice = Some(error.to_string().into()); cx.notify(); }
        }
    }

    fn save_story_note(&mut self, cx: &mut Context<Self>) {
        let Some((s,p)) = self.storyboard.current else { return; };
        let note = self.storyboard.input.read(cx).value().to_string();
        let mut next = self.storyboard.board.clone();
        self.storyboard.notice = Some(match next.set_note(s,p,note).and_then(|()| self.storyboard.save(next)) {
            Ok(()) => "已保存".into(),
            Err(error) => error.to_string().into(),
        });
        cx.notify();
    }

    pub(crate) fn storyboard_rail(&self, cx: &mut Context<Self>) -> Div {
        let current = self.storyboard.current;
        let writable = self.storyboard.path.is_some();
        let scenes = self.storyboard.board.scenes().iter().enumerate().map(|(s,scene)| {
            let opened = self.storyboard.expanded.contains(&s);
            let panels = (0..scene.panels.len()).map(|p| {
                let button = Button::new(("draft-panel",s * 100 + p)).small().w_full().label(format!("分镜 {:02}",p+1));
                (if current == Some((s,p)) { button.primary() } else { button.ghost() })
                    .on_click(cx.listener(move |this,_,window,cx| this.open_story_panel(s,p,window,cx)))
            }).collect::<Vec<_>>();
            div().flex().flex_col().gap_1()
                .child(Button::new(("story-scene",s)).ghost().small().w_full()
                    .label(format!("{} 第 {:02} 幕 · {} 格", if opened { "▾" } else { "▸" },s+1,scene.panels.len()))
                    .on_click(cx.listener(move |this,_,_,cx| {
                        if !this.storyboard.expanded.remove(&s) { this.storyboard.expanded.insert(s); }
                        cx.notify();
                    })))
                .when(opened, |group| group.child(div().pl_3().flex().flex_col().gap_1().children(panels)
                    .when(writable, |group| group.child(Button::new(("new-story-panel",s)).ghost().small()
                        .label("＋ 分镜").on_click(cx.listener(move |this,_,window,cx| this.add_story_item(Some(s),window,cx)))))))
        }).collect::<Vec<_>>();
        let sample = (0usize..4).map(|p| {
            let button = Button::new(("sample-panel",p)).small().w_full().label(format!("分镜 {:02}",p+1));
            (if current.is_none() && self.selected == p { button.primary() } else { button.ghost() })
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
                .when(writable, |header| header.child(Button::new("new-story-scene").small().outline().label("＋ 幕")
                    .on_click(cx.listener(|this,_,window,cx| this.add_story_item(None,window,cx))))))
            .children(scenes)
            .child(div().border_t_1().border_color(rgb(theme::BORDER)).pt_1()
                .child(Button::new("toggle-sample-scene").small().ghost().w_full()
                    .label(if self.storyboard.sample_open { "▾ 示例 · 末班车" } else { "▸ 示例 · 末班车" })
                    .on_click(cx.listener(|this,_,_,cx| { this.storyboard.sample_open = !this.storyboard.sample_open; cx.notify(); })))
                .when(self.storyboard.sample_open, |group| group.child(div().pl_3().flex().flex_col().gap_1().children(sample))))
            .children(self.storyboard.notice.iter().map(|msg| div().text_xs().text_color(rgb(theme::MUTED)).child(msg.clone())))
    }

    pub(crate) fn storyboard_preview(&self) -> Div {
        let note = self.storyboard.note();
        div().flex_1().h_full().bg(rgb(theme::CANVAS)).flex().items_center().justify_center().p_4()
            .child(div().w_full().max_w(px(520.)).max_h(px(320.)).min_h(px(176.)).rounded(px(8.))
                .border_1().border_color(rgb(theme::BORDER)).bg(rgb(theme::SURFACE)).p_4()
                .child(if note.is_empty() { "空白分镜".to_owned() } else { note.chars().take(400).collect() }))
    }

    pub(crate) fn storyboard_properties(&self, cx: &mut Context<Self>) -> Div {
        div().flex().flex_col().gap_2()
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
