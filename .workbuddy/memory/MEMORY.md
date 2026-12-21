# 项目长期记忆

## 架构与 API 称呼

- 宿主 UI 层：`frontend/views`（Vite 多页面，5 个 HTML：control/workspace/dock/presets/dialog）；所有宿主能力都经 host-api（导入路径 `@src/api`，文档 `frontend/views/src/api/host-api.md`）。
- 插件侧：`frontend/cogx-api`（注入脚本，提供 `window.cogx`）；文档 `frontend/cogx-api/cogx-api.md`。
- 所有本地页面只用两个域名：宿主域 `cogx.localhost`（5 个宿主页面按路径区分）与插件域 `<插件名>.<来源>.<短ID>.localhost`；Weblet 页面本身加载远程网站，本地资源由 Rust 经 IPC 注入/代读。
- 除同源静态资源加载外，所有通信都校验令牌；令牌表是窗口/插件状态的唯一来源（含 Solo 窗口运行态）。

## 契约约定（2026-12-21）

- 宿主保留事件仅 `visibility`、`config`、`instance-change`、`notify-click`；宿主事件 `sender` 固定 `"CogX"`，插件事件 sender 为完整插件标识。`_cogx_` 仍为内部保留前缀。
- `cogx.instance` 为只读上下文，含身份 5 字段 + 实时 `language` 与 `auth`（`{network, workspace:{read,write}, quotaMb}`）；`instance-change` 载荷 `{changes:[...], 新字段值}`，插件以 `cogx.instance` 为准。
- 插件错误与宿主错误统一 `{code, message}`，不再有 `actionUrl`/`action_url`；`cogx.openUrl` 只收 http/https；授权引导用 `cogx.requestAuth()`（2 秒节流、10 次/分钟），授权提示窗按钮经 host-api + `settings-open` 消息定位控制中心，不走 DeepLink。
- `notify` 超限：控制中心一次提示 + “禁用该插件”按钮（`plugin-rate-limit` 推送）；`emit` 100 次/秒超限直接抛 `RATE_LIMITED` 并聚合日志。
- 窗口背景透明度只通过原生窗口背景 `Color` RGBA 设置，不注入页面 CSS、不改页面背景。
- 所有界面文案走前端 i18n；Rust 不持有译文；导航栏按钮为纯 SVG 图标无文字。
- 改动流程：先同步 `more-lore/1.CogX` 文档与 API 文档，再改代码；改前列改动清单，收到“开始执行”后才动工。DeepLink/CLI 仅作为后续生态分享设计，插件授权不依赖它。
