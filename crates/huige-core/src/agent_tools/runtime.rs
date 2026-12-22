//! Agent tools share one prompt document and one versioned undo stack.
//! Hosts grant authority. Tool arguments can never select permissions or origin.
use crate::{
    artist_presets::{Version, matching},
    prompt_tokens::tokens,
    sync::{Origin, PromptPatch, PromptSnapshot, Store},
};
use serde_json::{Value, json};
use std::io::{self, Error, ErrorKind};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Public,
    Saved,
    Collaboration,
    ApprovedAssistant,
    Editor,
}

pub enum Mutation {
    Patch(PromptPatch),
    Undo { expected: i64, target: i64 },
}
pub fn validate(positive: Option<&str>, negative: Option<&str>) -> io::Result<()> {
    if positive.is_none() && negative.is_none()
        || positive
            .into_iter()
            .chain(negative)
            .any(|s| s.chars().count() > 6000 || s.len() > 16384 || s.contains('\0'))
    {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "未指定字段或提示词超出限制",
        ));
    }
    Ok(())
}
impl Access {
    pub fn commit(self, store: &mut Store, action: Mutation) -> io::Result<PromptSnapshot> {
        let origin = match self {
            Self::Collaboration => Origin::Mcp,
            Self::ApprovedAssistant => Origin::Agent,
            Self::Editor => Origin::Gui,
            _ => return Err(Error::new(ErrorKind::PermissionDenied, "未授权项目修改")),
        };
        match action {
            Mutation::Patch(patch) => {
                if self != Self::Editor {
                    validate(patch.positive.as_deref(), patch.negative.as_deref())?;
                }
                store.patch_prompt(patch, origin)
            }
            Mutation::Undo { expected, target } => store.undo_prompt(expected, target, origin),
        }
    }
}

pub fn public_tools() -> Vec<Value> {
    let mut tools = vec![
        json!({"name":"huige_search_styles","description":"搜索绘格内置 NovelAI 画师串，每页最多 12 条。","inputSchema":{"type":"object","properties":{"version":{"enum":["5","4.5"],"type":"string"},"query":{"type":"string","maxLength":256},"offset":{"type":"integer","minimum":0,"maximum":10000}},"required":["version"],"additionalProperties":false}}),
        json!({"name":"huige_parse_prompt","description":"解析传入的提示词片段及权重，偏移量为 UTF-16 单元。","inputSchema":{"type":"object","properties":{"text":{"type":"string","maxLength":4096}},"required":["text"],"additionalProperties":false}}),
    ];
    for t in &mut tools {
        t["annotations"] = json!({"readOnlyHint":true,"openWorldHint":false});
    }
    tools
}
pub fn public_call(name: &str, args: &Value) -> Result<Value, &'static str> {
    let invalid = "工具名称或参数无效";
    let obj = args.as_object().ok_or(invalid)?;
    match name {
        "huige_parse_prompt" if obj.len() == 1 => {
            let text = args["text"]
                .as_str()
                .filter(|s| s.chars().count() <= 4096)
                .ok_or(invalid)?;
            Ok(json!(tokens(text)))
        }
        "huige_search_styles"
            if obj
                .keys()
                .all(|k| matches!(k.as_str(), "version" | "query" | "offset")) =>
        {
            let version = match args["version"].as_str() {
                Some("5") => Version::V5,
                Some("4.5") => Version::V45,
                _ => return Err(invalid),
            };
            let query = match obj.get("query") {
                None => "",
                Some(q) => q
                    .as_str()
                    .filter(|s| s.chars().count() <= 256)
                    .ok_or(invalid)?,
            };
            let offset = match obj.get("offset") {
                None => 0,
                Some(i) => i.as_u64().filter(|&i| i <= 10000).ok_or(invalid)?,
            };
            let mut rows = matching(version, query).skip(offset as usize);
            let styles: Vec<_> = rows.by_ref().take(12).map(|p| &p.prompt).collect();
            Ok(json!({"styles":styles,"more":rows.next().is_some()}))
        }
        _ => Err(invalid),
    }
}

#[test]
fn shared_revisions_permissions_and_recovery() -> io::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("project.sqlite");
    let mut ui = Store::open(&path)?;
    let mut ext = Store::open(&path)?;
    let patch = |v, s: &str| {
        Mutation::Patch(PromptPatch {
            expected_version: v,
            positive: Some(s.into()),
            negative: None,
        })
    };
    for access in [Access::Public, Access::Saved] {
        assert_eq!(
            access
                .commit(&mut ext, patch(0, "blocked"))
                .unwrap_err()
                .kind(),
            ErrorKind::PermissionDenied
        );
    }
    let before = Access::Editor.commit(&mut ui, patch(0, "gui"))?;
    let applied = Access::Collaboration.commit(&mut ext, patch(before.version, "external"))?;
    assert_eq!(
        Access::ApprovedAssistant
            .commit(&mut ui, patch(before.version, "stale"))
            .unwrap_err()
            .kind(),
        ErrorKind::WouldBlock
    );
    let stale = Mutation::Undo {
        expected: applied.version,
        target: before.version,
    };
    assert!(Access::Collaboration.commit(&mut ext, stale).is_err());
    let page = ui.prompt_changes(before.version)?;
    assert_eq!(page.events.len(), 1);
    assert!(matches!(page.events[0].origin, Origin::Mcp));
    assert_eq!(page.snapshot, applied);
    let restored = Access::ApprovedAssistant.commit(
        &mut ui,
        Mutation::Undo {
            expected: applied.version,
            target: applied.version,
        },
    )?;
    assert_eq!(restored.positive, "gui");
    let resumed = Store::open(&path)?.prompt_changes(page.next_version)?;
    assert_eq!(resumed.events[0].undo_of, Some(applied.version));
    assert!(matches!(resumed.events[0].origin, Origin::Agent));
    assert!(ext.prompt_changes(restored.version + 1)?.reset);
    assert!(ext.prompt_changes(restored.version)?.events.is_empty());
    Ok(())
}
