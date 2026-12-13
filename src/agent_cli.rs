use anyhow::{Context, Result, bail, ensure};
use huige_core::sync::{Origin, Store};
use huige_core::{
    agent_tools::{ToolCall, ToolContext, dispatch, tool_registry},
    tags::TagCatalog,
};
use std::ffi::OsString;

pub fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    const USAGE: &str = "用法: huige agent tools | tool-call <JSON> | snapshot | events <版本> | watch <版本> | apply <版本> <JSON> --approve";
    match args.next().as_deref().and_then(|arg| arg.to_str()) {
        Some("tools") => {
            ensure!(args.next().is_none(), "{USAGE}");
            println!("{}", serde_json::to_string_pretty(&tool_registry())?);
        }
        Some("tool-call") => {
            let json = args.next().context(USAGE)?;
            let call: ToolCall =
                serde_json::from_str(json.to_str().context("工具调用必须为 UTF-8")?)?;
            ensure!(args.next().is_none(), "{USAGE}");
            let catalog = if matches!(&call, ToolCall::LookupTag(_)) {
                Some(TagCatalog::with_bundled(&TagCatalog::default_path()?)?)
            } else {
                None
            };
            let current = if matches!(call, ToolCall::ReadSelectedPanel(_)) {
                Store::local()?.snapshot()?.selected()
            } else {
                None
            };
            let selected = current.as_ref().map(|(index, dialogue)| (*index, dialogue));
            let result = dispatch(
                call,
                ToolContext {
                    catalog: catalog.as_ref(),
                    selected,
                },
            )
            .map_err(|error| anyhow::anyhow!("{error}"))?;
            println!("{}", serde_json::to_string(&result)?);
        }
        Some("snapshot") => {
            ensure!(args.next().is_none(), "{USAGE}");
            println!("{}", serde_json::to_string(&Store::local()?.snapshot()?)?);
        }
        Some(mode @ ("events" | "watch" | "apply")) => {
            let mut version = args
                .next()
                .context(USAGE)?
                .to_str()
                .context(USAGE)?
                .parse::<i64>()?;
            ensure!(version >= 0, "{USAGE}");
            if mode == "apply" {
                let command =
                    serde_json::from_str(args.next().context(USAGE)?.to_str().context(USAGE)?)?;
                ensure!(
                    args.next().as_deref() == Some("--approve".as_ref()) && args.next().is_none(),
                    "{USAGE}"
                );
                let state = Store::local()?.apply(version, command, Origin::Cli)?;
                println!("{}", serde_json::to_string(&state)?);
            } else {
                ensure!(args.next().is_none(), "{USAGE}");
                let store = Store::local()?;
                loop {
                    let batch = store.events(version)?;
                    for event in &batch {
                        println!("{}", serde_json::to_string(event)?);
                        version = event.version;
                    }
                    if batch.is_empty() {
                        if mode == "events" {
                            break;
                        }
                        std::thread::sleep(std::time::Duration::from_millis(250));
                    }
                }
            }
        }
        _ => bail!("{USAGE}"),
    }
    Ok(())
}
