# 绘格 · GPUI 技术原型

独立的小样，不是 RouteDeck 插件，也不是绘格成品。没有 API 密钥、联网模型调用、ComfyUI 集成、自动安装或账户操作。

- 四格《末班车》原型，内置原创纯矢量测试素材。预览用一张实际 3072 × 4096 位图；对白独立于底图。
- 滚轮缩放，按住左键拖动，点击「复位」恢复。右侧选分镜并编辑对白，每格最多渲染 20 字。
- 「导出 4K PNG」在后台写到当前工作目录，不覆盖已有文件。导出不受预览缩放和拖动位置影响。
- 使用 GPUI 0.2.2、GPUI Component 0.5.1、resvg 0.45。手写字标为绘格本项目素材。

## Windows 本地试跑

需要 Rust stable（本原型用 1.100.1 构建）、Visual Studio Build Tools 的 C++ 桌面开发组件、Windows SDK（含 **fxc.exe**）、可用显卡驱动与简体中文字体，例如 Microsoft YaHei。建议解压到短目录，例如 `C:\src\huige-poc`，在该目录打开 VS Developer PowerShell：

```powershell
cargo run --locked
```

如只想在命令行验证导出：

```powershell
cargo run --locked -- --export-demo sample-4k.png
```

如果 GPUI 找不到 fxc，请指定 SDK 已安装的 fxc.exe 完整路径到环境变量 `GPUI_FXC_PATH`；不要从非官方来源单独下载。可参考 [Zed 官方 Windows 构建说明](https://zed.dev/docs/development/windows)。没有 Windows 可执行文件随包提供。

## 离线标签词库

下载 [Tag library 工作流](https://github.com/haotemans/huige/actions/workflows/tag-library.yml) 产物里的 `tags.sqlite`，执行 `.\huige.exe tag install .\tags.sqlite`。打开右侧「生成」，可搜索画师、角色或通用标签，点选后追加到提示词。命令和本地更新见 [离线标签词库](docs/tag-engine.md)。

## 已核验与待核验

已核验：Linux 编译、中文分行和 XML 转义、固定 3072 × 4096 尺寸、命令行 PNG 实际输出、拒绝覆盖已有文件。附带样张是原型导出的 PNG，不是应用窗口截图，也不是生成模型的输出。

待核验：Windows 编译及 GPU 窗口；微软拼音 IME 候选与提交；连续缩放和拖动；渲染帧率、峰值内存；与 ComfyUI 并行的表现。预览与导出的中文排版也需要用 Windows 实机核对。现在没有性能结论，不能据此决定采用 GPUI。原型预览是单张 4K 底图，不代表大量独立图层的性能。

Linux 构建需有 X11/Wayland、fontconfig 和 xkbcommon 等开发依赖。此包中 vendored xattr 只修复 Linux 旧版传递依赖引用已移除的 ENOATTR 别名，保留原许可。
