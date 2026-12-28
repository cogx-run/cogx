# plugin-api.md

> CogX 插件 API 速查：`window.cogx` 对象、命名空间、事件、授权申请、错误与限额。TypeScript 类型可从 `frontend/plugin-api/src/public-types.ts` 或生成的 `cogx.d.ts` 获取。

## 注入与形态

- 插件页面加载时自动注入只读的 `window.cogx`；一般插件令牌保存在注入脚本闭包内，页面不需要也不应该手动传令牌。
- 一般插件（Solo 形态与 Dock 形态完全一致）与 Weblet 使用同一份 plugin-api，签名、返回值与错误语义一致；系统标题栏与边框由 `meta.solo.titlebar` 申请，一般插件允许用户覆盖；Weblet 必须保留系统标题栏且不可关闭；一般 Solo 插件可以由用户在插件管理中开启透明背景，用户手动设置优先于 meta 申请；Weblet 固定不透明，不能开启透明背景。
- 一般插件页面通过 WS 二进制帧通信；Weblet 由引擎级初始化脚本注入，通过 Tauri IPC 二进制帧与私有推送通道通信，不携带令牌，宿主按 WebView 标签查内存令牌表识别身份。传输层统一封装，插件侧调用方式没有差别。
- 普通网页里不存在 `window.cogx`，外部访问前先判断 `window.cogx` 是否存在。
- 除同源静态资源加载与 Weblet 按 WebView 标签绑定的 IPC 外，所有通信帧都校验令牌。
- 壁纸镜像：一般插件（非 Weblet）可由用户在控制中心「工作区设置 → 壁纸镜像」选为显示器动态壁纸。壁纸页是插件的只读镜像，使用独立令牌与独立镜像域运行，不要求插件启动或工作区主窗打开；壁纸页不注入导航栏与开发者工具栏。
- 鼠标镜像同步：宿主在一般插件页与壁纸镜像页注入同步脚本，通过低延迟 WS 中继连接 `/__plugin_api/wallpaper-sync`。插件页作为事件源上报指针移动（按帧合并）与按下/松开，壁纸页显示彩色光圈（按下变小变深、松开恢复）并尽力在对应坐标合成 pointer / mouse / click 事件，用于按钮、下拉等简单交互保持同步；无法同步复杂交互（如原生文件选择、输入法、拖拽），也不保证与真实鼠标完全等价。同一插件的全部源页面关闭后壁纸光圈自动隐藏。
- 壁纸镜像写保护：当同一工作区同一插件的正常交互实例与壁纸镜像同时运行时，壁纸镜像的写入与副作用方法——`storage.write`、`storage.delete`、`workspace.write`、`workspace.delete`、`events.emit`、`notify`、`confirm`、`openUrl`、`requestAuth`、`plugin.run`、`plugin.exit`、`window.minimize`、`window.toggle_maximize`、`window.toggle_fullscreen`、`window.close` 以及内部 `open_plugin_settings` / `open_devtools` / `start_dragging`——会被宿主拦截：除 `confirm` 返回 `{ confirmed: false }` 外统一返回伪造成功 `{ ok: true }`，不落盘、不发送任何请求；`storage.read/list/usage`、`workspace.read/list`、`events.on/off`、`timer.*`、`fetch` 与内部握手仍按原样工作。仅壁纸镜像单独运行时所有 API 正常可用；正常插件启动或关闭时写保护状态自动切换。

## 类型声明

- 公开类型的唯一源码入口是 `frontend/plugin-api/src/public-types.ts`；`bun run precompile` 会据此生成 `frontend/plugin-api/cogx.d.ts`，不要手改生成文件。
- 声明文件包含 `Cogx`、`CogxInstance`、`CogxMeta`、`StorageApi`、`WorkspaceApi`、`EventsApi`、`WindowApi`、`WindowState`、各方法入参与返回值类型，并额外声明全局 `cogx` 与可选的 `window.cogx`。
- TypeScript 插件可在自己的 `tsconfig.json` 里把 `cogx.d.ts` 加入 `include`，或通过 `/// <reference path="..." />` 引入，即可获得方法签名、返回类型与字段补全；普通网页代码仍先用 `if (window.cogx)` 判断。
- 修改公开类型时只改 `src/public-types.ts`，再运行构建，并同步本文件与《4.1.API详细设计》。

## 只读对象

- `cogx.instance`：当前实例的只读上下文，身份字段在实例生命周期内固定，`language` 与 `auth` 为实时值（属性直读，变更时先由宿主推送更新）。
  - `workspaceId`、`pluginId`、`source`、`pluginName`、`mode`：身份信息。
  - `language`：当前界面语言 `"zh-cn"` 或 `"en"`；初值来自引导数据（宿主启动时已按系统 locale 初始化并写入 `settings.json`，引导数据始终携带具体语言代码），不读取浏览器语言；引导数据结构非法时不会启用 `window.cogx`；控制中心切换后宿主推送 `instance-change`。
  - `auth`：当前插件实际获得的授权快照，来自 `auth/<插件标识>.json`（运行期镜像在令牌项中）：`{ network: string[], workspace: { read: string[], write: string[] }, csp: { static: boolean }, quotaMb: number }`。它表示“用户实际给了什么”；`meta.permissions` 才表示“插件申请了什么”。
- `cogx.meta`：合并降级后的插件元数据（`title`、`description`、`version`、`keywords`、`author`、`icon`、`defaultMode`、`navbar`、`solo`、`weblet`、`permissions`、`config` 等）。`#cogx-meta` 按宽松 JSON（JSONC：允许注释、尾逗号与无引号键名）解析，结构非法时由 Rust 逐字段降级；插件侧按契约读取引导数据里的结果，不再重复维护默认值表。`solo` 含 `width`、`height`、`minWidth`、`minHeight`、`titlebar`、`resizable`、`transparent`：`titlebar` 控制系统原生标题栏与边框是否显示（默认 `true`），`resizable` 控制是否允许缩放（默认 `true`），`transparent` 控制 Webview 背景是否透明（默认 `false`；一般 Solo 插件可由用户手动开启透明，用户手动覆盖优先于这里的声明；Weblet 固定不透明，不能开启透明背景）；Solo/Weblet 窗口实际最小宽度统一不低于 360；Weblet 的系统标题栏始终开启。`weblet` 含 `url`、`userAgent`、`openExternal`：`openExternal` 是应用外跳转名单，命中的 http/https 导航交系统默认浏览器打开，其余导航一律留在 Weblet 窗口内完成。`permissions.csp.static` 申请外部静态资源放宽项。`navbar` 只是插件声明的默认值；宿主提供的胶囊导航栏由 plugin-api 自身固定结构与最小基础样式渲染在 Shadow DOM 中，挂载在所有顶层插件页面（Solo 窗口、Weblet 窗口与 Dock iframe），多页面里内嵌的同源 iframe 不挂载；挂载按控制中心开关、Weblet 默认开启与 `meta.navbar` 合并后的有效值决定，主题导航栏 CSS 追加在基础样式之后，并把主题 `common` 中的自定义属性注入 Shadow DOM 的 `:host`，让导航栏跟随当前主题色；一般插件在页面 ready 后异步推送，Weblet 随初始化脚本同步注入，两者都会在主题切换时热更新导航栏样式（Weblet 仍不加载主题页面 CSS）。Weblet 初始化脚本还会写入 `<style data-cogx-base>`：完整注入 `cogx-base.css` 的基础 reset、公开工具类与滚动条/选区规则，变量统一加 `--cogx-` 前缀并改写 `var()` 引用避免覆盖站点变量；reset 放在 `@layer base` 内，站点未分层的样式仍可覆盖，`.cogx-*` 公开工具类放在层外；主题切换时同步热更新。导航栏不做任何存储，每次启动历史栈清空并默认收起；收起态是贴近左下角的圆角方形交叉工具图标按钮（不是圆圈），鼠标悬停自动展开胶囊并带展开动画，移出自动收起，不提供独立的收起按钮。展开后按钮依次为后退、前进、刷新、主页、设置（点击后经内部方法定位控制中心当前插件的设置页）；Weblet 额外显示地址栏，地址文本不可选中，点击地址栏直接复制完整地址并弹出“已复制 / Copied”小提示，不再提供独立复制按钮；导航栏按钮与地址栏统一使用玻璃 hover 效果。
- `cogx.config`：当前用户配置值，属性直读的只读对象；键集合与 `meta.config` 声明一致，取值按“合法存储值 → `default` → `null`”降级。控制中心保存后宿主整体替换配置并推送 `config-change` 事件（`data: { changes: ["<key>", ...] }`）。
- 没有顶层 `cogx.language`；语言在 `cogx.instance.language`。

## 命名空间与方法

- `cogx.storage`：`read({ path, responseType? })`、`write({ path, content })`、`list({ path })`、`delete({ path })`、`usage()`。
- `cogx.workspace`：`read`、`write`、`list`、`delete`；签名与 `storage` 一致，需要 `workspace` 授权，删除走回收站软删。
- `cogx.timer`：`every({ ms, handler })`、`after({ ms, handler })`、`at({ time, handler })`、`clear({ id })`。
- `cogx.plugin`：`run({ target })`（精确插件标识或同源插件名，不支持通配；300 毫秒 1 次、一分钟最多 60 次）、`exit()`（结束自身实例，之后任何 API 抛 `NOT_FOUND`，message 为 `plugin instance has ended`）。
- `cogx.window`：窗口控制，仅在一般插件 Solo 窗口可用；Dock 形态 iframe 与 Weblet 调用抛 `NOT_SUPPORTED`。方法：`minimize()`、`toggleMaximize()`、`toggleFullscreen()`、`close()`、`getState()`；`minimize` 与 `close` 返回 `{ ok: true }`，`toggleMaximize`、`toggleFullscreen` 与 `getState` 返回 `{ maximized: boolean, fullscreen: boolean }`。插件把 `meta.solo.titlebar` 设为 `false`（或用户关闭系统标题栏）时需要自己画标题栏，拖拽区给元素标 `data-cogx-drag-region`，注入脚本会把按下事件转成窗口拖动；拖拽区内的按钮、链接、输入控件等交互元素不触发窗口拖动，点击事件正常生效。
- `cogx.requestAuth()`：请求宿主弹出当前插件的独立授权弹窗（无入参，宿主从令牌识别插件）；2 秒内只弹一次、一分钟最多 10 次，超限抛 `RATE_LIMITED`。弹窗内用户可自行修改配额、勾选网络域名与工作区文件并保存授权，也可取消；返回值保持 `{ ok: true }` 表示已受理弹窗请求，取消不会抛错也不修改授权；弹窗保存后的最终授权状态以 `cogx.instance.auth` 与 `instance-change`（`changes: ["auth"]`）为准，调用方可在需要时重新读取 `cogx.instance.auth`。独立授权弹窗标题显示“来自 xxx 工作区 xxx 插件的授权申请”。
- `cogx.on({ event, handler })`、`cogx.off({ id })`、`cogx.emit({ event, data?, targets? })`。
- `cogx.notify({ title, body, data? })`、`cogx.confirm({ title, message, confirmText?, cancelText? })`。
- `cogx.openUrl({ url })`：只接受 `http://` 与 `https://`，1 秒 1 次、一分钟最多 15 次；页面里 `target="_blank"` 与 `window.open` 会自动转交此 API（Weblet 命中 `meta.weblet.openExternal` 时交系统浏览器，否则留在当前窗口内跳转）。不再接受 `cogx://` 深链。
- `cogx.fetch({ url, method?, headers?, body?, timeout? })`：出网请求单实例并发 8、排队 32、全局并发 64，超限抛 `RATE_LIMITED`；拒绝日志按实例与 60 秒窗口聚合；响应体上限 32 MB。

## 宿主保留事件

宿主发出的事件 `sender` 固定为 `"CogX"`，插件不能 `emit`，但可以 `on` 订阅；`_cogx_` 前缀仍是内部保留命名空间，既不能 `emit` 也不能订阅。

- `visibility-change`：负载 `{ visible: boolean }`；只在插件页面真正可见↔隐藏切换时推送（包括 Dock 形态切走、主窗最小化/遮挡、Solo 窗口隐藏）。**失焦但可见不会推送**（例如挂副屏时用户在玩别的应用，动画应继续）；隐藏时插件应暂停循环，恢复后按当前状态重建。
- `config-change`：负载 `{ changes: ["<key>", ...] }`；收到后以 `cogx.config` 为准。
- `instance-change`：负载 `{ changes: ["language" | "auth", ...], ... }`，同时携带变更字段的新值；收到后以 `cogx.instance` 为准，可据 `changes` 判断是哪个字段变化。
- `notify-click`：负载是通知当初保存的 `data`；用户点击通知卡时宿主推送。

## 二进制数据

- `cogx.storage.write` 的 `content`、`cogx.storage.read({ responseType: "binary" })` 的返回值、`cogx.fetch` 的 `body` 与 `arrayBuffer()`、`cogx.emit` 的 `data` 均支持 `ArrayBuffer`。
- WS 与 Tauri IPC 传输层统一只走二进制帧/载荷，原始二进制不做 base64、JSON 或 UTF-8 转换，全部转换收口在 `window.cogx` 内。

## `cogx.fetch` 本地读取

- 本地相对地址按 Web 规则解析：一般插件以当前页面地址为基准（走插件域无状态 HTTP 静态资源服务），Weblet 以插件 `index.html` 的虚拟根为基准（由宿主经 Tauri IPC 分块代读插件文件）。两者底层实现不同，但对插件返回相同形状的 Response 风格对象与错误语义；Weblet 本地读取同样返回 `content-type` 与 `content-length`，`timeout` 约束整个读取过程而非单块。
- 本地读取只读插件源码目录，越界与路径中任一点开头的段一律拒绝；免授权、不校验令牌、不记审计日志，没有大小上限。
- `http://` / `https://` 走出网通道，需要 `meta.permissions.network`（网络出口权限）声明且用户放行；主机项可写 `host` 或 `host:port`，带端口时只匹配该端口，不带端口时匹配该主机任意端口。响应体上限 32 MB。一般插件页面禁止脚本原生出网，强迫走 `cogx.fetch`；Weblet 远程页面本身保持完整浏览器行为。
- 一般插件页面加载外部样式、图片、媒体、字体默认被 CSP 拒绝；声明 `meta.permissions.csp.static` 且用户在控制中心放行后，下一次页面加载/刷新才会放行外部静态资源。外部脚本、外部 iframe 与 `connect-src` 始终不放开；Weblet 远程页面不受该策略限制。

## 错误结构

所有异步 API 失败时抛结构化异常：`{ code, message }`。

- `code`：十一个标准错误码之一：`PERMISSION_DENIED`、`NOT_FOUND`、`INVALID_ARGUMENT`、`NOT_SUPPORTED`、`TOO_LARGE`、`TOO_MANY`、`RATE_LIMITED`、`DISCONNECTED`、`TIMEOUT`、`NETWORK_ERROR`、`INTERNAL`。
- `message`：面向插件/用户的说明。
- 不再有 `actionUrl` 字段；需要授权引导时调用 `cogx.requestAuth()`。

## 最小示例

```javascript
const { content } = await cogx.storage.read({ path: "count" });
await cogx.storage.write({ path: "count", content: "42" });

const res = await cogx.fetch({ url: "./assets/data.json" });
if (res.ok) console.log(await res.json());

await cogx.emit({ event: "count-changed", data: { count: 42 } });

const currentLanguage = cogx.instance.language;
cogx.on({
  event: "instance-change",
  handler: ({ data }) => {
    if (data.changes.includes("auth")) console.log(cogx.instance.auth);
  },
});
try {
  await cogx.workspace.read({ path: "notes/a.txt" });
} catch (err) {
  if (err.code === "PERMISSION_DENIED") await cogx.requestAuth();
}
```
