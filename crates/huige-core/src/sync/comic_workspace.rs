//! Version-fenced comic commands over the same board, selection, events and
//! undo stack as the CLI and Agent. No separate GUI project or sample panels.
use super::{Change, Command, Origin, Selection, Snapshot, Store};
use crate::panel_canvas::TextBox;
use rusqlite::TransactionBehavior;
use std::io::{Error, ErrorKind, Result};

pub enum ComicEdit {
    AddPanel,
    Select {
        scene: usize,
        panel: usize,
        id: String,
    },
    SaveNote {
        id: String,
        text: String,
    },
    AddBubble {
        id: String,
        text: String,
    },
    MoveBubble {
        id: String,
        index: usize,
        up: bool,
    },
    Undo {
        target: i64,
    },
}

fn invalid(msg: &'static str) -> Error {
    Error::new(ErrorKind::InvalidInput, msg)
}

fn active(state: &Snapshot, id: &str) -> Result<(usize, usize)> {
    let (s, p, _) = state
        .selected_story_note()
        .ok_or_else(|| invalid("请先选择分镜"))?;
    if state.board.panel_id(s - 1, p - 1).as_deref() != Some(id) {
        return Err(invalid("目标不是当前选中的分镜"));
    }
    Ok((s - 1, p - 1))
}

impl Store {
    /// Read the global stack and the selected panel in the same SQLite snapshot.
    pub fn comic_head(&mut self) -> Result<(Snapshot, Option<i64>)> {
        let tx = self.0.transaction().map_err(Error::other)?;
        let state = Self::read(&tx)?;
        let undo = Self::undo_entry(&tx, &state.text)?.and_then(|(v, inverse)| {
            matches!(inverse, Change::Board(_) | Change::Edit(Command::Note { .. })).then_some(v)
        });
        tx.commit().map_err(Error::other)?;
        Ok((state, undo))
    }

    /// Returns the snapshot and an exact undo token for this edit, if any.
    pub fn comic_edit(
        &mut self,
        expected: i64,
        edit: ComicEdit,
        origin: Origin,
    ) -> Result<(Snapshot, Option<i64>)> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(Error::other)?;
        let state = Self::read(&tx)?;
        if state.version != expected {
            return Err(Error::new(
                ErrorKind::WouldBlock,
                "分镜或工作室已更新，未修改",
            ));
        }
        let commit = |v, change| Self::commit_inside(&tx, Some(v), None, change, origin);
        let (state, undo) = match edit {
            ComicEdit::AddPanel => {
                let s = state
                    .selected_story_note()
                    .map(|(s, _, _)| s - 1)
                    .unwrap_or(0);
                let (command, p) = match state.board.scenes().get(s) {
                    Some(scene) => (Command::AddPanel { scene: s + 1 }, scene.panels.len()),
                    None => (Command::AddScene, 0),
                };
                let added = commit(expected, Change::Edit(command))?;
                let final_state = commit(
                    added.version,
                    Change::Edit(Command::Select {
                        selected: Some(Selection {
                            scene: Some(s + 1),
                            panel: p + 1,
                        }),
                    }),
                )?;
                (final_state, Some(added.version))
            }
            ComicEdit::Select { scene, panel, id } => {
                let (s, p) = (scene.checked_sub(1), panel.checked_sub(1));
                if s.zip(p)
                    .and_then(|(s, p)| state.board.panel_id(s, p))
                    .as_deref()
                    != Some(id.as_str())
                {
                    return Err(invalid("分镜不存在或身份已改变"));
                }
                (
                    commit(
                        expected,
                        Change::Edit(Command::Select {
                            selected: Some(Selection {
                                scene: Some(scene),
                                panel,
                            }),
                        }),
                    )?,
                    None,
                )
            }
            ComicEdit::SaveNote { id, text } => {
                let (s, p) = active(&state, &id)?;
                if state.board.scenes()[s].panels[p] == text {
                    (state, None)
                } else {
                    let next = commit(
                        expected,
                        Change::Edit(Command::Note {
                            scene: s + 1,
                            panel: p + 1,
                            text,
                        }),
                    )?;
                    let v = next.version;
                    (next, Some(v))
                }
            }
            ComicEdit::AddBubble { ref id, .. } | ComicEdit::MoveBubble { ref id, .. } => {
                let (s, p) = active(&state, id)?;
                let mut board = state.board;
                let mut canvas = board.panel_canvas(s, p)?;
                match edit {
                    ComicEdit::AddBubble { text, .. } => {
                        if text.trim().is_empty()
                            || text.chars().count() > 120
                            || canvas.boxes.len() >= 8
                        {
                            return Err(invalid("对白不能为空、最多 120 字；每格最多 8 个气泡"));
                        }
                        canvas.boxes.push(TextBox {
                            text,
                            x: 100,
                            y: 180,
                            w: 520,
                        });
                    }
                    ComicEdit::MoveBubble { index, up, .. } => {
                        let b = canvas
                            .boxes
                            .get_mut(index)
                            .ok_or_else(|| invalid("没有这个气泡"))?;
                        let next = if up {
                            b.y.saturating_sub(25)
                        } else {
                            (b.y + 25).min(850)
                        };
                        if next == b.y {
                            return Err(invalid("气泡已在边界，未移动"));
                        }
                        b.y = next;
                    }
                    _ => unreachable!(),
                }
                board.set_panel_canvas(s, p, canvas)?;
                let next = commit(expected, Change::Board(board))?;
                let v = next.version;
                (next, Some(v))
            }
            ComicEdit::Undo { target } => {
                let Some((top, inverse)) = Self::undo_entry(&tx, &state.text)? else {
                    return Err(invalid("没有可撤销的漫画修改"));
                };
                if top != target
                    || !matches!(
                        inverse,
                        Change::Board(_) | Change::Edit(Command::Note { .. })
                    )
                {
                    return Err(invalid("最近一项并非这次漫画修改，未撤销"));
                }
                (
                    commit(
                        expected,
                        Change::Edit(Command::UndoRevision { version: target }),
                    )?,
                    None,
                )
            }
        };
        tx.commit().map_err(Error::other)?;
        Ok((state, undo))
    }
}
