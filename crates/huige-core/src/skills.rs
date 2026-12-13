//! Built-in, local skills. Commands are typed and cannot execute shell or network calls.
use crate::novelai_prompt::normalize_novelai_prompt;

pub const MAX_RENDERED_DIALOGUE: usize = 20;

pub fn validate_dialogue(text:&str) -> Result<(), &'static str> {
    if text.trim().is_empty() || text.chars().count()>MAX_RENDERED_DIALOGUE || text.chars().any(char::is_control) {
        Err("只接受 1 到 20 字的单行对白。")
    } else { Ok(()) }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Dialogue {
    pub text: String,
    pub revision: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DialogueBook {
    panels: [Dialogue; 4],
}

impl DialogueBook {
    pub fn new(texts: [&str; 4]) -> Self {
        Self { panels: texts.map(|text| Dialogue { text: text.into(), revision: 0 }) }
    }

    pub fn inspect(&self, panel: usize) -> Result<&Dialogue, &'static str> {
        self.panels.get(panel).ok_or("分镜不存在。")
    }

    // The GUI invokes the same state store for direct edits. An echoed value is a no-op.
    pub fn edit_from_gui(&mut self, panel: usize, text: String) -> Result<Dialogue, &'static str> {
        let slot = self.panels.get_mut(panel).ok_or("分镜不存在。")?;
        if slot.text != text {
            slot.text = text;
            slot.revision += 1;
        }
        Ok(slot.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueEdit {
    pub panel: usize,
    revision: u64,
    previous: String,
}

pub enum Skill<'a> {
    ReadDialogue { panel: usize },
    SetDialogue { panel: usize, expected_revision: u64, text: &'a str },
    UndoDialogue(&'a DialogueEdit),
    NormalizeNovelAi(&'a str),
}

#[derive(Debug, PartialEq, Eq)]
pub enum SkillResult {
    Dialogue { panel: usize, snapshot: Dialogue, edit: Option<DialogueEdit> },
    Prompt(String),
}

impl DialogueBook {
    pub fn run(&mut self, skill: Skill<'_>) -> Result<SkillResult, String> {
        match skill {
            Skill::ReadDialogue { panel } => Ok(SkillResult::Dialogue {
                panel, snapshot: self.inspect(panel)?.clone(), edit: None,
            }),
            Skill::SetDialogue { panel, expected_revision, text } => {
                let previous = self.inspect(panel)?.clone();
                if previous.revision != expected_revision {
                    return Err("对白有新修改，请重新读取后再应用。".into());
                }
                let text = text.trim();
                validate_dialogue(text)?;
                if previous.text == text {
                    return Err("对白没有变化。".into());
                }
                let snapshot = self.edit_from_gui(panel, text.into())?;
                let edit = DialogueEdit { panel, revision: snapshot.revision, previous: previous.text };
                Ok(SkillResult::Dialogue { panel, snapshot, edit: Some(edit) })
            }
            Skill::UndoDialogue(edit) => {
                let current = self.inspect(edit.panel)?;
                if current.revision != edit.revision {
                    return Err("这格对白后来改过了，已保留现在的内容。".into());
                }
                let snapshot = self.edit_from_gui(edit.panel, edit.previous.clone())?;
                Ok(SkillResult::Dialogue { panel: edit.panel, snapshot, edit: None })
            }
            Skill::NormalizeNovelAi(text) => {
                if text.trim().is_empty() || text.len() > 16_384 {
                    return Err("请输入非空提示词（最多 16 KiB）。".into());
                }
                normalize_novelai_prompt(text).map(SkillResult::Prompt).map_err(|e| e.to_string())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gui_edit_visible_to_skill_and_agent_result_can_be_mirrored_and_undone() {
        let mut book = DialogueBook::new(["原句", "分镜二", "", ""]);
        book.edit_from_gui(0, "我在 GUI 修改".into()).unwrap();
        let SkillResult::Dialogue { snapshot, .. } = book.run(Skill::ReadDialogue { panel: 0 }).unwrap()
            else { panic!("expected dialogue") };
        assert_eq!(snapshot.text, "我在 GUI 修改");
        let SkillResult::Dialogue { snapshot, edit: Some(edit), .. } = book.run(Skill::SetDialogue {
            panel: 0, expected_revision: snapshot.revision, text: "Agent 改的对白",
        }).unwrap() else { panic!("expected edit") };
        assert_eq!(book.edit_from_gui(0, snapshot.text).unwrap().revision, 2);
        book.edit_from_gui(1, "只编辑另一格".into()).unwrap();
        assert!(book.run(Skill::UndoDialogue(&edit)).is_ok());
        assert_eq!(book.inspect(0).unwrap().text, "我在 GUI 修改");
        assert_eq!(book.inspect(0).unwrap().revision, 3);
        assert_eq!(book.inspect(1).unwrap().text, "只编辑另一格");
    }

    #[test]
    fn rejects_stale_write_and_undo_does_not_overwrite_a_newer_gui_edit() {
        let mut book = DialogueBook::new(["原句", "", "", ""]);
        book.edit_from_gui(0, "新版".into()).unwrap();
        assert!(book.run(Skill::SetDialogue { panel: 0, expected_revision: 0, text: "旧请求" }).is_err());
        let SkillResult::Dialogue { edit: Some(edit), .. } = book.run(Skill::SetDialogue {
            panel: 0, expected_revision: 1, text: "助手版本",
        }).unwrap() else { panic!() };
        book.edit_from_gui(0, "用户又改了".into()).unwrap();
        assert!(book.run(Skill::UndoDialogue(&edit)).is_err());
        assert_eq!(book.inspect(0).unwrap().text, "用户又改了");
    }

    #[test]
    fn rejects_truncated_dialogue_and_formats_a_local_prompt() {
        let mut book = DialogueBook::new(["保留", "", "", ""]);
        let long = "字".repeat(MAX_RENDERED_DIALOGUE + 1);
        assert!(book.run(Skill::SetDialogue { panel: 0, expected_revision: 0, text: &long }).is_err());
        assert_eq!(book.inspect(0).unwrap().text, "保留");
        assert_eq!(book.run(Skill::NormalizeNovelAi("a，b")).unwrap(), SkillResult::Prompt("a, b".into()));
    }
}
