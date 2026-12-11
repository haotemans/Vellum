# Windows EXE
Push main or manually dispatch Windows EXE. After successful build, from project root run `powershell -ExecutionPolicy Bypass -File scripts/download-dist.ps1` (GitHub CLI installed and authenticated). Downloads latest successful main build into dist/huige.exe; may be older than current main if current build fails. No scheduled trigger. Compilation is not visual QA.

## APP 图标

Windows CI 使用 Pillow 生成 16/24/32/48/64/128/256px ICO，再通过 Windows SDK rc.exe 与 cargo rustc 嵌入 EXE。普通 cargo build 不嵌入此资源。SVG 为品牌源文件，几何变更须同步生成脚本。尚未完成 Windows 实机验证。
