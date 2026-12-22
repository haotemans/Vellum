//! A narrow typed projection. Only the selected panel's note and dialogue
//! travel to JS; no sample artwork, paths, credentials or unrestricted JSON.
use super::*;
use huige_core::sync::{Snapshot, comic_workspace::ComicEdit as CoreEdit};

#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ComicShot {
    pub id: String,
    pub scene: u32,
    pub panel: u32,
}
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ComicBubble {
    pub text: String,
    pub x: u32,
    pub y: u32,
    pub w: u32,
}
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ComicState {
    pub version: String,
    pub scenes: Vec<ComicShot>, // The first panel of each scene, for navigation.
    pub shots: Vec<ComicShot>,  // Only the active scene.
    pub active_id: Option<String>,
    pub note: String,
    pub bubbles: Vec<ComicBubble>,
    pub undo_version: Option<String>,
}
#[derive(Debug, Clone, PartialEq, JsObject)]
pub struct ComicMutation {
    pub expected: String,
    pub action: String,
    pub shot: Option<ComicShot>,
    pub text: Option<String>,
    pub bubble: Option<u32>,
    pub target: Option<String>,
}

fn project(state: Snapshot, undo: Option<i64>) -> io::Result<ComicState> {
    let shot = |s: usize, p: usize| -> io::Result<ComicShot> {
        Ok(ComicShot {
            id: state
                .board
                .panel_id(s, p)
                .ok_or_else(|| Error::new(ErrorKind::InvalidData, "找不到分镜身份"))?,
            scene: s as u32 + 1,
            panel: p as u32 + 1,
        })
    };
    let selected = state.selected_story_note();
    let current = selected.map(|(s, _, _)| s - 1).unwrap_or(0);
    let active = selected.map(|(s, p, _)| shot(s - 1, p - 1)).transpose()?;
    let count = state
        .board
        .scenes()
        .get(current)
        .map(|s| s.panels.len())
        .unwrap_or(0);
    let bubbles = match selected {
        Some((s, p, _)) => state
            .board
            .panel_canvas(s - 1, p - 1)?
            .boxes
            .into_iter()
            .map(|b| ComicBubble {
                text: b.text,
                x: b.x.into(),
                y: b.y.into(),
                w: b.w.into(),
            })
            .collect(),
        None => vec![],
    };
    Ok(ComicState {
        version: state.version.to_string(),
        undo_version: undo.map(|n| n.to_string()),
        scenes: (0..state.board.scenes().len())
            .map(|s| shot(s, 0))
            .collect::<io::Result<_>>()?,
        shots: (0..count)
            .map(|p| shot(current, p))
            .collect::<io::Result<_>>()?,
        active_id: active.map(|p| p.id),
        note: selected.map(|(_, _, s)| s).unwrap_or("").into(),
        bubbles,
    })
}
impl Workspace {
    pub(super) fn comic_snapshot(&mut self) -> io::Result<ComicState> {
        let (state, undo) = self.store()?.comic_head()?;
        project(state, undo)
    }
    pub(super) fn comic_changes(&mut self, after: &str) -> io::Result<Option<ComicState>> {
        if !self.store()?.changed(revision(after)?)? {
            return Ok(None);
        }
        self.comic_snapshot().map(Some)
    }
    pub(super) fn comic_edit(&mut self, m: ComicMutation) -> io::Result<ComicState> {
        let invalid = || Error::new(ErrorKind::InvalidInput, "无效的分镜操作或参数");
        let v = revision(&m.expected)?;
        let edit = match m.action.as_str() {
            "add_panel" => CoreEdit::AddPanel,
            "select" => {
                let s = m.shot.ok_or_else(invalid)?;
                CoreEdit::Select {
                    scene: s.scene as usize,
                    panel: s.panel as usize,
                    id: s.id,
                }
            }
            "save_note" => CoreEdit::SaveNote {
                id: m.shot.ok_or_else(invalid)?.id,
                text: m.text.ok_or_else(invalid)?,
            },
            "add_bubble" => CoreEdit::AddBubble {
                id: m.shot.ok_or_else(invalid)?.id,
                text: m.text.ok_or_else(invalid)?,
            },
            "bubble_up" | "bubble_down" => CoreEdit::MoveBubble {
                id: m.shot.ok_or_else(invalid)?.id,
                index: m.bubble.ok_or_else(invalid)? as usize,
                up: m.action == "bubble_up",
            },
            "undo" => CoreEdit::Undo {
                target: revision(&m.target.ok_or_else(invalid)?)?,
            },
            _ => return Err(invalid()),
        };
        let (snap, undo) = self.store()?.comic_edit(v, edit, Origin::Gui)?;
        project(snap, undo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_mutations_share_one_core_and_report_revisions_after_restart() -> io::Result<()> {
        let scratch = tempfile::tempdir()?;
        let db = scratch.path().join("projects/storyboard.sqlite");
        let mut ws = Workspace {
            scratch: Some(scratch),
            ..Default::default()
        };
        let empty = ws.comic_snapshot()?;
        assert!(empty.shots.is_empty());
        let m = |v: &str, kind: &str, shot: Option<ComicShot>, text: Option<&str>| ComicMutation {
            expected: v.into(),
            action: kind.into(),
            shot,
            text: text.map(String::from),
            bubble: None,
            target: None,
        };
        let added = ws.comic_edit(m(&empty.version, "add_panel", None, None))?;
        let shot = added.shots[0].clone();
        assert_eq!(Some(&shot.id), added.active_id.as_ref());
        let mut agent = Store::open(&db)?;
        let v = revision(&added.version)?;
        let changed = agent.apply(
            v,
            huige_core::sync::Command::Note {
                scene: 1,
                panel: 1,
                text: "外部编辑".into(),
            },
            Origin::Agent,
        )?;
        let denied = ws
            .comic_edit(m(
                &added.version,
                "save_note",
                Some(shot.clone()),
                Some("过期稿"),
            ))
            .unwrap_err();
        assert_eq!(denied.kind(), ErrorKind::WouldBlock);
        let remote = ws.comic_changes(&added.version)?.unwrap();
        assert_eq!(remote.note, "外部编辑");
        assert_eq!(remote.undo_version, Some(changed.version.to_string()));
        let mut bubble = ws.comic_edit(m(
            &changed.version.to_string(),
            "add_bubble",
            Some(shot.clone()),
            Some("こんにちは"),
        ))?;
        let mut movement = m(&bubble.version, "bubble_up", Some(shot.clone()), None);
        movement.bubble = Some(0);
        bubble = ws.comic_edit(movement)?;
        assert_eq!(bubble.bubbles[0].y, 155);
        assert!(ws.comic_changes(&bubble.version)?.is_none());
        let mut undo = m(&bubble.version, "undo", None, None);
        undo.target = bubble.undo_version;
        ws.comic_edit(undo)?;
        ws.db = None;
        let saved = ws.comic_snapshot()?;
        assert_eq!(saved.bubbles[0].y, 180);
        assert_eq!(saved.bubbles[0].text, "こんにちは");
        assert_eq!(saved.active_id, Some(shot.id));
        assert_eq!(saved.note, "外部编辑");
        Ok(())
    }
}
