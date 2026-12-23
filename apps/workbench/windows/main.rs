#![windows_subsystem = "windows"]

use nsh_platform_windows::{
    self as nsh, AppOptions, AppSource, Appearance, AssetBase, Bundle, Limits,
};
use std::{fs, io, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    if args.next().as_deref() == Some("--cli".as_ref()) {
        let command = args.next().unwrap_or_else(|| "--help".into());
        if command == "layers-generate" {
            use std::io::Read;
            let mut input=String::new();
            if args.next().as_deref()!=Some("--approve".as_ref()) || args.next().is_some()
                || io::stdin().take(16385).read_to_string(&mut input).is_err(){
                eprintln!("layers-generate --approve 需要标准输入中的版本化请求");
                return ExitCode::FAILURE;
            }
            return match huige_native::approved_layer_request(&input){
                Ok(doc)=>{println!("{doc}");ExitCode::SUCCESS}
                Err(error)=>{eprintln!("{error}");ExitCode::FAILURE}
            }
        }
        return match huige_cli::run_with_images(&command, args, Some(huige_native::mcp_image)) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error:#}");
                ExitCode::FAILURE
            }
        };
    }
    desktop().unwrap_or_else(|error| {
        nsh::fatal_error(&format!("无法启动素笺：{error}"));
        ExitCode::FAILURE
    })
}

fn desktop() -> io::Result<ExitCode> {
    let info: serde_json::Value = serde_json::from_str(include_str!("../.nsh/out/app.json"))?;
    let id = info["id"].as_str().ok_or(io::ErrorKind::InvalidData)?;
    // SAFETY: the matching pinned NSH compiler produced these bytes from our
    // own TSX at build time. No bytecode is read from writable directories.
    let bundle = unsafe { Bundle::bytecode(include_bytes!("../.nsh/out/bundle.nshc").to_vec()) }
        .with_app_id(Some(id))
        .with_main_window(Some(&info["window"].to_string()));

    // NSH resolves asset:/ URLs against a directory. Only static assets
    // need files, scoped to this process and removed when the window closes.
    let assets = tempfile::Builder::new().prefix("Huige-assets-").tempdir()?;
    write_assets(assets.path())?;
    nsh::set_ui_sets(vec![
        nsh_base::registry(),
        huige_native::__nsh_native_module(),
    ]);
    let options = AppOptions {
        app_id: id.into(),
        title: "素笺 · Vellum".into(),
        appearance: Appearance::Light,
        asset_base: Some(AssetBase::Directory(assets.path().to_owned())),
        limits: Limits::standalone(),
        ..AppOptions::default()
    };
    Ok(nsh::run_app(AppSource::Bundle(bundle), options))
}

fn write_assets(root: &Path) -> io::Result<()> {
    let assets: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/assets.rs"));
    for (name, data) in assets {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap())?;
        fs::write(path, data)?;
    }
    Ok(())
}
