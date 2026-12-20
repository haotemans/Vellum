# ADR 0005 · 全面迁移至 Native Shell 工作台（移除独立 GPUI 原型）

状态：已切换为全线 Longbridge Native Shell（`apps/workbench`，底层使用 NSH 自带的 GPUI 渲染），独立 `huige-gpui-poc`（根 `src/*.rs`、`vendor/xattr` 及独立 `gpui` 依赖）已移除；Windows 打包、实机与输入法验收按 CI 与实机结果持续记录，不把未验证项当已完成。

## 决策

新工作台选择 [Longbridge Native Shell](https://github.com/longbridge/nsh) 的官方 [v0.10.1](https://github.com/longbridge/nsh/releases/tag/v0.10.1)。TypeScript/TSX 和 NSH Signals 负责视图，Rust [nshm](https://nsh.dev/zh-CN/docs/nshm/) 提供类型化的本机模块。使用 SQLite/rusqlite 的 `huige-core` 保持为业务唯一权威；不用 Flutter、Dart、Electron、Tauri、WebView、远程中继或鼠标模拟。Windows x64 为主要验收环境。

根目录 `Cargo.toml` 转为纯 virtual workspace，独立保留 `apps/cli` 与 `crates/*`，不再维护独立的 `huige-gpui-poc` 桌面入口；`Windows EXE` 工作流改为使用 `nsh package --target windows` 打包 `apps/workbench` 并与 `huige-cli.exe` 组成便携包。临时 UI 状态只在视图层：键盘焦点、滚动、正在组字或未保存输入不属于跨进程事实。

## 本机协议

第一段只冻结提示词快照、版本条件下的部分更新、在保护规则内撤销和分页事件游标。Core 决定成功、冲突、事件、记录顺序和撤销；在同一个 DB 中，失败/无变化不伪造写入事件。JS 使用十进制版本字符串。独立入口经实际验证可指向同一个本地数据根，并且来源由可信入口赋予。不同便携目录可能产生不同数据库，无任意路径/SQL 暴露给代理。

更新前只改用户明确选择的字段。并发收到外部变更时，保持正在输入的草稿与现有焦点，提示冲突而非回填覆盖。落后时试探重新获取快照，不盲重放。用增量事件与版本推进视图；数据库版本控制和 Agent 请求幂等不是同一保证。先核实指令意图，再调用生成；写词与分析路径不接生图接口。

## 进退策略

- 初始实现在 [独立 CLI PR #12](https://github.com/haotemans/huige/pull/12) 上隔离验证，其包含既有 #9、#11。远端 GPUI 主线 `acc6df8` 仍可用；不能把有冲突的历史 PR 盲目叠加。
- 先对新建合成库验证启动、重开、并发和回退。不得把个人库带入测试。以原 SQLite 内容保留为原则，不让旧版在新数据库的同一文件上同时写入；后续迁移须明确支持的版本与退回方式。
- 无窗口桥接验收只证明脚本、模块和状态更新。窗口截图、系统输入法和 DPI 需真实平台。未经用户审查补丁并确认提交，不建远端变更、不触发改后代码的 Actions；Windows 产物必须核对对应提交 SHA 和实际运行编号。
- 见 [HUIGE32 执行表](../huige32/EXECUTION.md)。完整 15 个强制验收项不以测试数量自动通过。
