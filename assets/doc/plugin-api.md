# plugin-api.md

插件页加载时注入只读的 `window.cogx`。

TypeScript 插件可在控制中心 → 全局管理 → AI助手 页面点击「下载类型声明」，把 `cogx.d.ts` 保存到系统下载目录（同名覆盖），再把它加入 `tsconfig.json` 的 `include`（或通过 `/// <reference path="..." />` 引入），即可获得 `cogx`、`window.cogx` 的类型提示与宿主事件载荷收窄。

## 插件目录与 `index.html`

`<工作区>/.cogx/plugins/<plugin-name>/`，`plugin-name` 仅小写字母、数字、连字符；入口 `index.html`。

```html
<!doctype html>
<html lang="zh-CN">
  <head>
    <meta charset="utf-8" />
    <title>示例插件</title>
    <!-- 无 cogx-meta.title 时回退 <title> -->
    <meta name="description" content="一句话简介" />
    <!-- 同理可作回退 -->
    <link rel="icon" href="./icon.png" />
    <style>
      /* 一般插件页面加载主题 common + plugin 样式；可直接用主题变量 */
      html,
      body {
        margin: 0;
        width: 100%;
        height: 100%;
        overflow: hidden;
      }
      body {
        background: var(--background);
        color: var(--foreground);
        font-family: var(--font-sans);
      }
    </style>

    <script id="cogx-meta" type="application/json">
      {
        // JSONC：允许注释、尾逗号、无引号键名；非法字段逐项降级
        "title": "示例插件", // 缺省：<title> 或目录名
        "description": "一句话简介", // 缺省空
        "version": "1.0.0", // 缺省 "0.0.0"
        "keywords": ["示例", "工具"], // 缺省 []
        "author": "作者", // 缺省空
        "icon": "./icon.png", // 仅插件目录内相对路径；非法忽略
        "defaultMode": "dock", // "dock" | "solo"；缺省 "dock"
        "navbar": false, // 默认是否显示导航栏；Weblet 缺省 true
        "shortcuts": [
          // 只声明事件与推荐键：global 进入控制中心快捷键管理下拉框，plugin 只在插件页面聚焦时生效
          { "id": "toggle", "title": "开始 / 暂停", "scope": "global", "default": "Ctrl+Alt+T" }
        ],

        "solo": {
          // 默认 360×480，最小 200×200
          "width": 360,
          "height": 480,
          "minWidth": 200,
          "minHeight": 200,
          "titlebar": true, // false = 自绘标题栏；拖拽区元素标 data-cogx-drag-region
          "resizable": true,
          "transparent": false // 用户可在插件管理手动覆盖；Weblet 永远不透明
        },

        "weblet": {
          // 仅 Weblet 声明；url 须 http/https 且无空白，非法则忽略并按一般插件运行
          "url": "https://example.com",
          "userAgent": "Mozilla/5.0 ...", // 可选，缺省用默认 UA
          "openExternal": ["accounts.google.com", "*.auth.example.com"] // 可选，命中交系统浏览器
        },

        "permissions": {
          // 只是申请；用户授权后生效
          "network": [{ "host": "api.example.com", "reason": "同步数据" }], // 可写 host:port
          "workspace": [{ "access": "read", "reason": "读取笔记" }], // "read" | "write"
          "csp": { "static": { "reason": "加载远程图片" } } // 仅外部静态资源
        },

        "config": {
          // JSON Schema 子集，驱动设置表单
          "token": { "type": "string", "title": "令牌", "default": "" }
        }
      }
    </script>

    <!-- 可选说明书：Markdown（也可用 <template id="cogx-readme"> HTML） -->
    <script id="cogx-readme" type="text/markdown">
      # 示例插件

      说明文本。
    </script>
  </head>
  <body>
    <button id="inc">+1</button>
    <script>
      document.getElementById("inc").addEventListener("click", async () => {
        const text = await cogx.storage.read({ path: "count" });
        const next = Number(text.content || "0") + 1;
        await cogx.storage.write({ path: "count", content: String(next) });
      });
    </script>
  </body>
</html>
```

- 形态：一般插件支持 Dock 与 Solo；Weblet 见下节。Solo / Weblet 实际最小宽度不低于 360。
- 壁纸模式：一般插件可在「全局管理 → 壁纸模式」或右键「以壁纸模式启动」运行；页面按 `100vw` / `100vh` 适配并禁止滚动；所有 API 正常可用；与 Dock / Solo 互斥，不改插件默认形态。
- 同工作区同一插件只运行一个实例。

## Weblet（网页小窗）

- 声明：`#cogx-meta` 写 `"weblet": { url, userAgent?, openExternal? }`；`url` 仅 http/https 且不含空白，非法则忽略、按一般插件运行。
- 页面主体是远程网站；宿主在远程页面挂载后把本地 `index.html` 的 `<body>` 内容（放进 `[data-cogx-weblet-content]` 容器）、样式与脚本注入进去：样式进 `<head>`，脚本按顺序执行，本地静态资源内联为 data URL。可用相对路径或 `cogx.fetch("./...")` 读插件目录（以 `index.html` 虚拟根为基准）。
- 仅 Solo：强制系统标题栏、不透明、不参与鼠标穿透、导航栏默认开启；不支持壁纸，分屏预设只能放 Solo 槽；`cogx.window` 抛 `NOT_SUPPORTED`。远程页面保留原生右键菜单与原生网络请求；`http(s)` 导航留在窗口内，命中 `openExternal`（按主机名、忽略大小写与端口；`*.example.com` 只匹配子域，裸 `*` 无效）才交系统浏览器。
- 主题：不加载 `common` / `plugin` 页面样式；注入完整 `cogx-base.css`（reset、滚动条/选区与 `.cogx-*` 公开类）与当前主题 `common` 变量；未以 `--cogx-` 开头的变量统一加 `--cogx-` 前缀（如 `var(--cogx-background)`），避免覆盖站点变量。
- 站点数据按「工作区 + 插件」独立隔离，可在插件详情「清空站点数据」或工作区数据管理「清除站点数据」清理；不显示开发者工具栏。

## `window.cogx`

```js
// ---------- 只读上下文 ----------
cogx.instance;
// { workspaceId, pluginId, source, pluginName, mode: "dock"|"solo"|"wallpaper",
//   language: "zh-cn"|"en",
//   auth: { network: string[], workspace: { read: string[], write: string[] },
//           csp: { static: boolean }, quotaMb: number } }
// language 与 auth 实时更新，变更时先由宿主推送；auth 是实际授权，meta.permissions 是申请项。

cogx.meta;   // 合并降级后的元数据，字段见 #cogx-meta
cogx.config; // 当前配置值：合法存储值 → default → null；保存后宿主整体替换并推送 config-change

// ---------- 文件：storage 免授权硬删；workspace 需 workspace 授权，删除进回收站 ----------
await cogx.storage.read({ path: "count" });              // { content: string }
await cogx.storage.read({ path: "a.bin", responseType: "binary" }); // { content: ArrayBuffer }
await cogx.storage.write({ path: "count", content: "42" }); // string | JSON 值 | ArrayBuffer
await cogx.storage.list({ path: "" });                   // { entries: [{ path, isDirectory, size, modified }], truncated }
await cogx.storage.delete({ path: "count" });            // { ok: true }
await cogx.storage.usage();                              // { used, quota }（字节）
await cogx.workspace.read({ path: "notes/a.txt" });      // 其余方法签名与 storage 相同

// ---------- 定时：计时在宿主，页面只收回调；ctx = { now, elapsed, missed } ----------
const { id } = await cogx.timer.every({ ms: 1000, handler: (ctx) => {} });
await cogx.timer.after({ ms: 500, handler: () => {} });
await cogx.timer.at({ time: Date.now() + 5000, handler: () => {} });
await cogx.timer.clear({ id });

// ---------- 插件间 ----------
await cogx.plugin.run({ target: "local.other" }); // 精确插件标识或同源插件名；300ms / 次、60 次 / 分
await cogx.plugin.exit();                         // 结束自身；之后 API 抛 NOT_FOUND

// ---------- Solo 窗口控制（Dock iframe 与 Weblet 抛 NOT_SUPPORTED） ----------
await cogx.window.minimize();         // { ok: true }
await cogx.window.toggleMaximize();   // { maximized, fullscreen }
await cogx.window.toggleFullscreen(); // { maximized, fullscreen }
await cogx.window.close();            // { ok: true }
await cogx.window.getState();         // { maximized, fullscreen }

// ---------- 快捷键：meta.shortcuts 声明事件，按 id 注册处理器 ----------
const offShortcut = cogx.shortcuts.on("toggle", () => {}); // 返回取消订阅函数
offShortcut();
// global 事件由用户在控制中心「快捷键管理」绑定后经宿主触发；plugin 事件只在插件页面聚焦时由注入脚本匹配
// meta.shortcuts: [{ id, title, scope: "global"|"plugin", default?: "Ctrl+Alt+T" }]

// ---------- 通知 / 确认 / 外链 / 授权 ----------
await cogx.notify({ title, body, data? });                       // 2s 内合并，15 次 / 分
await cogx.confirm({ title, message, confirmText?, cancelText? }); // { confirmed: boolean }；500ms 间隔，30 次 / 分
await cogx.openUrl({ url });                                     // 仅 http/https；1s 间隔，15 次 / 分
await cogx.requestAuth(); // { ok: true } 仅表示受理；弹窗可取消；2s 内合并，10 次 / 分

// ---------- 事件：自定义事件可收可发；宿主事件只可 on ----------
const sub = await cogx.on({ event: "count-changed", handler: ({ event, sender, data }) => {} });
await cogx.emit({ event: "count-changed", data: { count: 42 }, targets? });
await cogx.off({ id: sub.id });
// 宿主事件 sender 固定 "CogX"，插件不能 emit；"_cogx_" 前缀既不能 emit 也不能 on。

// ---------- fetch：本地读取与出网统一接口，返回 Response 风格对象 ----------
const res = await cogx.fetch({ url: "./assets/data.json" });
// { status, ok, headers, text(), json(), arrayBuffer() }
if (res.ok) console.log(await res.json());
await cogx.fetch({
  url: "https://api.example.com/x", // http(s) 需 meta.permissions.network 且用户放行
  method: "POST",
  headers: { "content-type": "application/json" }, // 禁止 cookie/origin/referer/host
  body: "{}",                   // string | ArrayBuffer
  timeout: 30_000               // 毫秒，缺省 30s
});
```

## 宿主保留事件

```js
// 页面真正可见 ↔ 隐藏切换时推送；失焦但可见不推送。隐藏时应暂停循环。
cogx.on({ event: "visibility-change", handler: ({ data }) => { data.visible; /* boolean */ } });

// 配置变更：data.changes 为变化的顶层键；随后以 cogx.config 为准。
cogx.on({ event: "config-change", handler: ({ data }) => { data.changes; /* string[] */ } });

// 语言或授权变更：data.changes 含 "language" | "auth"，并带对应新值；以 cogx.instance 为准。
cogx.on({ event: "instance-change", handler: ({ data }) => {
  data.changes; data.language?; data.auth?;
}});

// 用户点击通知卡：data 为 notify 时传入的原始 data。
cogx.on({ event: "notify-click", handler: ({ data }) => {} });
```

## 规则与限额

- `cogx.fetch({ url: "./..." })` 本地读取：只读插件代码目录，以当前页面为基准（Weblet 以 `index.html` 虚拟根为基准）；免授权、无大小上限；越界与点开头路径段拒绝；Weblet 本地读取返回 `content-type` / `content-length`，`timeout` 约束整体读取。
- `http(s)` 出网：响应体上限 32 MB，重定向上限 10 次，默认超时 30s；并发 8、排队 32、全局并发 64。插件页面禁止脚本原生出网。
- `meta.permissions.csp.static` + 用户放行后，页面下次加载才放行外部样式/图片/媒体/字体；外部脚本、外部 iframe、`connect-src` 永不放开；Weblet 不受该策略限制。
- 错误统一抛 `{ code, message }`，`code` ∈ `PERMISSION_DENIED` `NOT_FOUND` `INVALID_ARGUMENT` `NOT_SUPPORTED` `TOO_LARGE` `TOO_MANY` `RATE_LIMITED` `DISCONNECTED` `TIMEOUT` `NETWORK_ERROR` `INTERNAL` `SHORTCUT_INVALID` `SHORTCUT_MODIFIER_REQUIRED` `SHORTCUT_RESERVED` `SHORTCUT_DUPLICATE` `SHORTCUT_EVENT_INVALID` `SHORTCUT_LIMIT_EXCEEDED`；后 6 个仅宿主快捷键校验（`shortcut.update`）使用，插件 API 不会抛出；无 `actionUrl`。字段、权限、配额与限流只在宿主校验；插件侧只拦截非函数回调与不可序列化内容。
- `storage` 配额默认 1024 MB，用户可在授权弹窗修改；`cogx.instance.auth.quotaMb` 为当前配额。
- `ArrayBuffer` 可用于 `storage/workspace.write` 的 `content`、`read({ responseType: "binary" })` 的 `content`、`fetch` 的 `body` / `arrayBuffer()` 与 `emit` 的 `data`。
- 限流（归一化到 60s 窗口，除 `emit` 为 1s）：`notify` 2s 合并 / 15；`confirm` 500ms / 30；`openUrl` 1s / 15；`requestAuth` 2s 合并 / 10；`plugin.run` 300ms / 60；`emit` 100 / 1s。触发拒绝抛 `RATE_LIMITED`。
