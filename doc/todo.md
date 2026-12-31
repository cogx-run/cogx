# TODO

记录当前要落地的任务，按优先级排列；完成即删除或移出。每条写清做什么与验收标准；历史回归清单不再保留。

## P0 发布收尾与首次体验

- [ ] **ui-api 事件化与 plugin-api 收口**
  - 按 `doc/ui-api事件设计.md` 把 ui-api 改为事件表：`HostRequest` 带标签枚举、`business` / `ui` 两级 surface、`<域>.<动作>` 命名、统一列表与响应结构；typegen 生成 `HostEventMap` 与 `client.emit / on` 及命名空间薄封装。
  - 按 `doc/plugin-api设计.md` 收口 plugin-api：公开类型与 `cogx.d.ts` 由 Rust 契约生成、校验只留 Rust 一处、wire 名统一 snake_case、宿主事件名类型化。
  - 同步改写 `frontend/ui-api/src/ui-api.md`、《4.1.API详细设计》《2.插件规范》与 `assets/doc/plugin-api.md`。
  - 进度：Rust 事件枚举与穷尽分发、新事件名、线协议 `event/data` 字段、推送事件新命名、`HostEventMap` 生成与 `emit/on` 入口、前端全部调用点已切换；plugin-api 收口完成（wire 名 `open_url` / `request_auth`、宿主事件载荷由 Rust 生成并接入 `cogx.d.ts`、插件侧重复字段校验已删除、四处文档同步）；宿主处理器已直接接收 `HostRequest` 解码好的类型化入参，重复的 `parse_params` 与 `host/params.rs` 辅助已删除；`ui-api/src/coverage.test.ts` 增加裸宿主事件名字面量扫描并接入 `bun test`；列表响应已统一为 `items`（覆盖 workspace / plugin / instance / preset / theme / backup / permission / source / file / log / trash / cache / launcher / wallpaper / tab / data.residuals 等列表与分页结果），前端与文档同步。剩余：单条资源响应去包装（`{ workspace }` / `{ plugin }` 等直接返回资源本体）。
  - 验收：`bun run check` 通过；生成物无漂移；业务代码无裸事件名字面量；未知事件与字段错误的运行时映射符合设计。

- [ ] **GitHub Actions 自动发布与版本同步**
  - 新增 `.github/workflows/release.yml`：推送 `v*` tag 触发，`windows-latest` 与 macOS arm64 分别执行 `bun install --frozen-lockfile` 与 `bun run package`；校验 tag 与 `src-tauri/tauri.conf.json` 版本一致；创建 GitHub Release，上传 `dist/*.zip` 与 `SHA256SUMS.txt`。
  - 新增 `bun run version <x.y.z>`：以 `tauri.conf.json` 为主，同步根 `package.json` 与 `Cargo.toml` 的 `workspace.package.version`。
  - 可选 `ci.yml`：push / PR 执行 `bun run check`。
  - 验收：推送 `vX.Y.Z` 后自动产出 Windows / macOS zip 并挂 Release；版本不一致时构建失败；本地版本同步命令生效。

- [ ] **发布包剩余实机验证**
  - Windows：确认 `dist/CogX-<version>-windows-x64.zip` 仅含 `CogX.exe`；检查产品名、发布者、版权、图标；干净用户环境启动、WebView2 就绪、SmartScreen 提示；升级保留旧数据。
  - macOS：release 包基础回归已通过，保留多显示器/负坐标/休眠唤醒/托盘/窗口外观等剩余平台差异项。
  - 验收：两端发布包脱离源码目录可完整运行，平台差异与提示符合预期。

- [ ] **首批内置作品**
  - 在 `assets/plugins/` 放入 4–6 个精选作品：动态壁纸、桌面小宠、极简便签、番茄钟、怀旧掌机/小游戏、Weblet/GitHub 看板示例。
  - 验收：新工作区可直接看到并运行内置作品；每个作品展示不同能力，无重复。

- [ ] **首次启动引导**
  - 首次打开控制中心/工作区时展示内置作品与示例分屏预设，提供一键设为壁纸、打开桌宠、打开示例分屏预设。
  - 验收：新用户 3 分钟内能理解 CogX 能做什么并启用至少一个作品；不出现只有空工作区的首屏。

## P1 内容分享与分发

- [ ] **分屏预设与工作区模板导出/导入**
  - 冻结 `.cogx-collection.html`、`.cogw` 格式与选择面板；支持导出、导入与一键还原。
  - 验收：分享一个文件即可在另一台机器还原分屏预设/工作区；冲突与缺失作品有明确提示。

- [ ] **静态在线源 MVP**
  - 按《在线源设计》实现 `source.json` 解析、源登记、安装/更新/卸载；先支持 GitHub 静态源与官方源，不做后端与账号。
  - 验收：可订阅官方源并安装、更新作品；校验 `schema_version`、版本号与哈希；非法源与损坏包有明确错误。

- [ ] **CLI 与 DeepLink**
  - 按《指令设计》实现 `cogx` 命令与 `cogx://` 协议，以及官网 `cogx.run/go` 跳转页；高危动作不进指令，DeepLink 一律确认。
  - 验收：分享链接可唤起客户端并完成打开/安装；单实例转发与本地 IPC 有权限保护。

- [ ] **按需系统能力**
  - 系统通知：后台或未聚焦时走系统通知中心，失败回退宿主通知卡片窗。
  - 文件关联：先定义白名单 `meta.fileAssociations`，Windows 写 HKCU、macOS 用 Info.plist 静态声明。
  - 验收：通知与文件关联在 Windows/macOS 可用，失败有降级与日志；不注册可执行/脚本类型。

## P2 工坊与商业化

- [ ] **完整 CogX 工坊**
  - 在线源管理、发布、安装、更新、卸载、审核、评分、举报、精选与编排；主题与 UI 纳入同一套流程。
  - 验收：作者可发布作品，用户可订阅源、安装更新、评价举报；官方精品源可运营。

- [ ] **付费内容与作者激励**
  - 官方付费内容包（作品、主题、分屏预设、工作区模板）、精品源、作者分成、后续会员云同步。
  - 验收：付费内容可购买/授权/更新；作者收益与分成规则可执行。

## 暂缓 / 后续

- 系统右键菜单、全局快捷键、`permissions.exec`、软件启动台、局域网通信。
- 文件标签渲染器扩展、插件坞其它停靠形态、离线文档、`cogx.d.ts` 对外分发。
- 高频工具链（截图/录屏、图像处理、屏幕辅助、剪贴板与文本、轻量工作流、开发者小工具；工坊与莫尔上线后再做）：范围、思路与首批优先见《高频工具链设计》。
- Linux 与移动端平台验证、分屏预设自定义比例、日志诊断包。

## 待验证技术项

- Weblet 严格 CSP 真实站点注入实测。
- 宿主主窗内嵌插件 iframe 跨源隔离探针。
- 平台准入基线提示（旧系统或模拟版本检测失败）。
- 其余列表页接入 Rust 分页与查询（工作区管理、挂载源、主题与界面、运行中插件、分屏预设、权限与数据残留）。
- 主题管理页整合源码导入入口；导入候选最终名预览。

## 明确不做（当前阶段）

- 不做 Windows 代码签名、Apple 公证、MSI/NSIS 安装器，只发绿色 zip 与 macOS `.app` zip。
- 不做账号、云同步、广告与会员付费墙作为早期前置。
- 不做 macOS Intel / Universal 2 构建。
- 不做 `notify` / `confirm` 文本长度限制、已有 `.gitignore` 追加、Weblet Linux 站点数据替代路径、未授权页面导航拦截。
