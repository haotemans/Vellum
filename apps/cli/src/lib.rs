//! Thin host for the shared Core. No desktop framework or model transport.
mod agent_cli;
mod mcp;
mod gallery_cli;
mod tag_cli;

use anyhow::{Context, Result, bail, ensure};
use huige_core::storage::LocalStore;
use std::ffi::{OsStr, OsString};

pub type ImageHost = fn(&std::path::Path, i64, &huige_core::agent_tools::direct::Grant)
    -> std::io::Result<serde_json::Value>;

/// Dispatch a command from the standalone `huige-cli` executable.
pub fn run(flag: &OsStr, args: impl Iterator<Item = OsString>) -> Result<()> {
    run_with_images(flag, args, None)
}

pub fn run_with_images(flag: &OsStr, mut args: impl Iterator<Item = OsString>, images: Option<ImageHost>) -> Result<()> {
    match flag.to_str() {
        Some("layers") => {
            use huige_core::{gallery::Gallery,sync::{Store,Origin,layers::Edit}};
            let mut store=Store::local()?;
            let gallery=Gallery::local().map_err(std::io::Error::other)?;
            let values:Vec<_>=args.map(|v|v.to_string_lossy().into_owned()).collect();
            let result=match values.as_slice() {
                []=>serde_json::to_value(store.layer_head()?)?,
                [op,v] if op=="events"=>serde_json::to_value(store.layer_events(v.parse()?)?)?,
                [op,v,i,edit] if op=="apply"=>serde_json::to_value(store.layer_edit(&gallery,v.parse()?,i.parse()?,serde_json::from_str::<Edit>(edit)?,Origin::Cli)?)?,
                [op,v] if op=="export"=>{let d=store.layer_head()?;ensure!(d.version==v.parse::<i64>()?,"版本过期");serde_json::json!({"assetId":huige_core::sync::layers::save_png(&gallery,&d.render(&gallery,None,8192)?)?})},
                _=>bail!("layers [events AFTER | apply VERSION INDEX JSON | export VERSION]"),
            };
            println!("{result}");
            Ok(())
        }
        Some("--data-dir") => {
            ensure!(args.next().is_none(), "--data-dir 不接受参数");
            let dir = LocalStore::default_root().context("找不到本地数据目录")?;
            println!("{}", dir.display());
            Ok(())
        }
        Some("activity") => {
            use huige_core::sync::{activity::Activity,Store};
            let root=LocalStore::default_root().context("找不到本地数据目录")?;
            let store=Store::local()?;
            let mut db=Activity::open(&root)?;
            match args.next().and_then(|s|s.into_string().ok()).as_deref() {
                None=>println!("{}",db.snapshot(&store)?),
                Some("mark")=>{
                    let values:Vec<_>=args.map(|v|v.to_string_lossy().into_owned()).collect();
                    ensure!(values.len()==4,"activity mark <asset> <true|false> <0-5> <version>");
                    println!("{}",db.mark(&store,&values[0],values[1].parse()?,values[2].parse()?,values[3].parse()?,"cli")?);
                }
                _=>bail!("activity [mark <asset> <true|false> <0-5> <version>]"),
            }
            Ok(())
        }
        Some("mcp") => {
            use huige_core::agent_tools::runtime::Access;
            let mut saved = Access::Public;
            let mut studio_read = false;
            let mut comic_write = false;
            let mut image_review = false;
            let mut asset_mark = false;
            let mut direct = None;
            for flag in args {
                match flag.to_str() {
                    Some("--allow-prompt-read") if saved == Access::Public => saved = Access::Saved,
                    Some("--allow-prompt-write") if saved == Access::Public => saved = Access::Collaboration,
                    Some("--allow-studio-read") if !studio_read => studio_read = true,
                    Some("--allow-comic-write") if !comic_write => comic_write = true,
                    Some("--allow-image-review") if !image_review => image_review = true,
                    Some(s) if s.starts_with("--allow-image-once=") && direct.is_none() => {
                        let grant = huige_core::agent_tools::direct::Grant::parse(&s["--allow-image-once=".len()..])?;
                        direct = Some((images.context("请使用 Windows 单文件程序")?, grant));
                    }
                    Some("--allow-asset-mark") if !asset_mark => asset_mark = true,
                    _ => bail!("mcp [--allow-prompt-read | --allow-prompt-write] [--allow-studio-read [--allow-comic-write] [--allow-image-review] [--allow-asset-mark]]"),
                }
            }
            ensure!(!comic_write || studio_read, "--allow-comic-write requires --allow-studio-read");
            ensure!(!image_review || (studio_read && saved != Access::Public),
                "--allow-image-review requires --allow-studio-read and a saved-prompt read grant");
            ensure!(!asset_mark || studio_read, "--allow-asset-mark requires --allow-studio-read");
            ensure!(direct.is_none() || (studio_read && saved != Access::Public),
                "直出需要 --allow-studio-read 和提示词读取授权");
            mcp::serve_with_images(direct, std::io::stdin().lock(), std::io::stdout().lock(), saved, studio_read, comic_write, image_review, asset_mark)?;
            Ok(())
        }
        Some("tag") => tag_cli::run(args),
        Some("gallery") => gallery_cli::run(args),
        Some("agent") => agent_cli::run(args),
        Some("--help" | "-h") => {
            ensure!(args.next().is_none(), "帮助参数后不接受外部参数");
            println!("{}", usage());
            Ok(())
        }
        _ => bail!("{}", usage()),
    }
}

pub const fn usage() -> &'static str {
    "用法: huige-cli [--data-dir | mcp [--allow-prompt-read | --allow-prompt-write] [--allow-studio-read [--allow-comic-write] [--allow-image-review] [--allow-asset-mark]] | activity [mark ...] | tag <command> | gallery <command> | agent <command>]"
}
