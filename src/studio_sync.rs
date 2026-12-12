use crate::{Studio, workspace::Workspace};
use gpui::{Context, Window};
use huige_core::sync::{Command, Origin, Selection};
use std::time::Duration;

impl Studio {
    pub(crate) fn subscribe_studio(window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |weak, cx| {
            loop {
                gpui::Timer::after(Duration::from_millis(250)).await;
                if weak
                    .update_in(cx, |studio, window, cx| {
                        studio.publish_context(cx);
                        if let Err(error) = studio.receive_changes(window, cx) {
                            studio.sync_notice = Some(error.to_string().into());
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn local_selection(&self) -> Option<Selection> {
        (self.workspace == Workspace::Comic).then(|| match self.storyboard.current {
            Some((s, p)) => Selection {
                scene: Some(s + 1),
                panel: p + 1,
            },
            None => Selection {
                scene: None,
                panel: self.selected + 1,
            },
        })
    }

    fn publish_context(&mut self, cx: &mut Context<Self>) {
        // Programmatic InputState::set_value is silent (imports, tag insertion).
        self.publish_prompt(cx);
        let selected = self.local_selection();
        if self.last_selection != Some(selected) {
            match self
                .storyboard
                .apply(Command::Select { selected }, Origin::Gui)
            {
                Ok(()) => self.last_selection = Some(selected),
                Err(e) => {
                    self.sync_notice = Some(e.to_string().into());
                    cx.notify();
                }
            }
        }
    }

    pub(crate) fn publish_prompt(&mut self, cx: &mut Context<Self>) {
        let positive = self.prompt.read(cx).value();
        let negative = self.negative.read(cx).value();
        if positive.as_ref() != self.storyboard.text.positive
            || negative.as_ref() != self.storyboard.text.negative
        {
            if let Err(e) = self.storyboard.apply(
                Command::Prompt {
                    positive: positive.to_string(),
                    negative: negative.to_string(),
                },
                Origin::Gui,
            ) {
                self.sync_notice = Some(e.to_string().into());
                cx.notify();
            }
        }
    }

    fn receive_changes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> std::io::Result<()> {
        if !self.storyboard.store.changed(self.storyboard.version)? {
            return Ok(());
        }
        let state = self.storyboard.store.snapshot()?;
        if self.storyboard.needs_reload(&state) && !self.can_leave_story_panel(cx) {
            return Err(std::io::Error::other(
                "分镜有外部更新，请复制草稿并还原后同步",
            ));
        }
        let old = &self.storyboard.text;
        if old.selected != state.text.selected
            && state.text.selected.is_some()
            && self.workspace == Workspace::Comic
        {
            self.inspector = 1;
        }
        let mut conflict = false;
        for (input, previous, next) in [
            (&self.prompt, &old.positive, &state.text.positive),
            (&self.negative, &old.negative, &state.text.negative),
        ] {
            let local = input.read(cx).value();
            if local.as_ref() != next {
                conflict |= local.as_ref() != previous;
                input.update(cx, |i, cx| i.set_value(next.clone(), window, cx));
            }
        }
        for (p, input) in self.inputs.iter().enumerate() {
            let next = state.text.dialogues.inspect(p).unwrap();
            let previous = old.dialogues.inspect(p).unwrap();
            if next.revision != previous.revision {
                self.last_agent_edit[p] = None;
            }
            let local = input.read(cx).value();
            if local.as_ref() != next.text {
                conflict |= local.as_ref() != previous.text;
                input.update(cx, |i, cx| i.set_value(next.text.clone(), window, cx));
            }
        }
        if let Some(s) = state
            .text
            .selected
            .filter(|s| s.scene.is_none() && (1..=4).contains(&s.panel))
        {
            self.selected = s.panel - 1;
        }
        self.storyboard.refresh(state, window, cx);
        self.last_selection = Some(self.local_selection());
        self.sync_notice = conflict.then(|| "版本冲突，已恢复共享版本，本次输入未保存".into());
        cx.notify();
        Ok(())
    }
}
