use anyhow::{Context, Result, bail, ensure};
use huige_core::{agent_tools::{ToolCall, ToolContext, dispatch, tool_registry}, tags::TagCatalog};
use std::ffi::OsString;

pub fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    const USAGE: &str = "用法: huige agent tools | tool-call <JSON>";
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("tools") => {
            ensure!(args.next().is_none(), "{USAGE}");
            println!("{}", serde_json::to_string_pretty(&tool_registry())?);
        }
        Some("tool-call") => {
            let json = args.next().context(USAGE)?;
            let call: ToolCall = serde_json::from_str(json.to_str().context("工具调用必须为 UTF-8")?)?;
            ensure!(args.next().is_none(), "{USAGE}");
            let catalog = if matches!(&call, ToolCall::LookupTag(_)) {
                Some(TagCatalog::open(&TagCatalog::default_path()?)?)
            } else { None };
            // A separate process has no live Studio context, and therefore cannot read its selection.
            let result = dispatch(call, ToolContext { catalog: catalog.as_ref(), selected: None })
                .map_err(|error| anyhow::anyhow!("{error}"))?;
            println!("{}", serde_json::to_string(&result)?);
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
