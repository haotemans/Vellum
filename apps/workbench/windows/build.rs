use std::{env, fs, path::Path};

fn collect(root: &Path, dir: &Path, lines: &mut Vec<String>) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            collect(root, &path, lines);
        } else {
            assert!(kind.is_file(), "expected regular NSH asset: {path:?}");
            let name = path.strip_prefix(root).unwrap();
            lines.push(format!("({name:?}, include_bytes!({path:?})),"));
        }
    }
}

fn main() {
    let dir = Path::new("../.nsh/out");
    println!("cargo:rerun-if-changed={}", dir.display());
    assert!(
        !dir.join("capabilities.json").exists(),
        "review NSH policy before adding capabilities"
    );
    let assets = dir
        .join("assets")
        .canonicalize()
        .expect("run nsh build --release first");
    let mut lines = Vec::new();
    collect(&assets, &assets, &mut lines);
    lines.sort();
    let out = env::var_os("OUT_DIR").unwrap();
    fs::write(
        Path::new(&out).join("assets.rs"),
        format!("&[{}]", lines.join("\n")),
    )
    .unwrap();
}
