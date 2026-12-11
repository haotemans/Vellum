# 绘格本地图库

「资产中心」包含「素材」和「出图」。两边都可以导入 PNG、JPEG 或 WebP，并点击缩略图预览。绘格保存独立的原图副本，关闭再打开会读取存档。预览中的「打开原图」会打开存档副本，也可以选择「在插画中打开」。

漫画工作台通过「导出 4K PNG」生成的文件也归档到「出图」。归档失败时，任务队列按钮旁显示原因，导出的原文件仍可使用。外部生成的图片可通过「导入出图」收进图库。模型自动出图的归档入口待推理后端接线。

图库根目录在绘格本地数据目录的 `assets/gallery` 下。Windows 默认是 `%LOCALAPPDATA%\Huige\assets\gallery`。按素材和出图分目录，每个条目包含原件、缩略图和名称、尺寸、时间元数据。同名文件各自保存。导入完成后才发布整个条目。

```powershell
.\huige.exe gallery import .\reference.png
.\huige.exe gallery save-output .\output.png
.\huige.exe gallery list materials
.\huige.exe gallery list outputs
.\huige.exe gallery settings .\novelai-original.png
```

命令输出 JSON。Windows 实机文件选择器、预览和外部原图打开待验收。

插画页的「最近图片」来自本地图库里的最近出图与打开记录。素材通过插画页导入，或在图库选择「在插画中打开」后进入最近列表。浏览缩略条不会打乱当前左右顺序。

选择带有可读取生成参数的 NovelAI PNG 时，缩略条右侧会出现「套用参数」。它读取存档原图的 PNG 文本元数据，已有图库条目可以直接使用。CLI 的 `gallery settings` 读取同一份数据，返回 JSON，参数缺失或超出面板支持范围时返回 `null`。当前范围为 PNG 文本中可映射到生成面板的参数。
