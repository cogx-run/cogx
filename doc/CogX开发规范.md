# CogX 开发规范

> 本文面向 CogX 宿主开发，指导 Rust core、Tauri 窗口、控制中心和 CLI 落地。
>
> 重点是阶段一。后续阶段只保留必须提前遵守的规则。
>
> 其他文档与本文的技术口径冲突时，以本文为准。

---

## 一、目标与原则

CogX 是插件容器，不是内置所有功能的工具箱。

开发时守住四条原则：

1. **管理逻辑只放在 Rust core。** 控制中心和 CLI 都是入口，不各写一套业务逻辑。
2. **插件好写。** 插件只使用 `ctx` 和公开 API，不接触 Tauri 内部对象。
3. **边界清楚。** 能封禁的直接封禁，需要能力的先授权，管不住的风险如实说明。
4. **实现直白。** 先跑通完整流程，不做没有当前需求的抽象。

### 阶段一交付

- Rust core、工作区注册与授信。
- dock、solo、空页面和内置教程插件。
- 静态 `meta.json`、完整插件 ID。
- 剪贴板导入、zip 导入、工作区本地插件和开发目录（`dev`）。
- 默认禁用、权限、身份令牌和统一 `plugin_call`。
- 核心 `ctx` API、Rust 计时和错误回传。
- 网页小窗及其高风险提示。
- 本地网络、导航和远程代码封禁。
- `cogx://` 系统协议注册、冷启动与运行中深链处理、应用内确认。
- 控制中心，以及覆盖日常管理的核心 `cogx` CLI。

阶段一不做在线插件源、静态扫描、云同步和移动端。「插件市场」只保留空状态和后续入口，检索、源管理与在线安装到阶段三再接。

> **待确认：计时的跨重启恢复与跨端行为。** 当前不承诺重启后的触发、补发或跨设备同步，也不将其列为阶段一验收项。后续单独确认，本文不提前写死恢复规则。

---

## 二、整体架构

### 1. 进程与窗口

- **Rust core**：工作区、插件、权限、文件、网络、计时、日志和分发逻辑。
- **控制中心**：`index.html`，独立窗口、全局单例，不执行任何外部js。
- **工作区主窗口**：`main.html?workspace=<id>`，运行 dock 插件。
- **插件独立窗口**：`main.html?workspace=<id>&plugin=<source_id>/<plugin_id>`，运行 solo 插件。
- **CLI**：`cogx`，与控制中心共用 Rust core，不依赖 Tauri UI。

同一工作区只允许一个主窗口，重复打开时聚焦已有窗口。插件不能管理窗口，位置、尺寸、置顶和透明度由用户设置。

### 2. 模块职责

推荐按下面的职责拆分 Rust 模块。模块名可以调整，职责不要混回 UI。

| 模块           | 负责什么                                     |
| -------------- | -------------------------------------------- |
| `workspace`    | 工作区注册、身份核对、授信、路径和文件锁     |
| `plugin`       | 插件发现、元数据、完整 ID、导入和状态        |
| `runtime`      | 窗口运行、挂载、卸载、生命周期和令牌         |
| `permission`   | 权限注册表、授权检查和兼容性检查             |
| `ipc`          | 统一 `plugin_call`、参数校验、错误和结果返回 |
| `storage`      | 设置、插件数据、配置读取、防抖和刷盘         |
| `network`      | `ctx.fetch`、域名授权、重定向和请求日志      |
| `timer`        | 单调时钟、暂停、恢复、取消和休眠处理         |
| `log`          | 本地运行日志、筛选、脱敏和容量控制           |
| `distribution` | 阶段三的源、索引、安装、更新、备份和回滚     |
| `cli`          | 命令解析和 core 调用，不复制 core 规则       |

### 3. 统一调用链

所有管理操作走同一条链路：

1. 控制中心、CLI 或插件发起调用。
2. core 校验调用者身份、参数和当前状态。
3. core 执行业务规则并读写数据。
4. core 返回统一结果或错误。
5. UI 只展示结果，不自行推断权限，也不直接修改核心文件。

新功能先定义 core 输入、输出、状态变化和失败行为，再接 UI。

---

## 三、窗口与运行方式

### 1. dock 与 solo

- **dock**：插件共用主窗口，通过左侧导航切换。本地插件使用 Closed ShadowRoot 隔离样式。
- **solo**：插件独占一个 WebView，拥有独立窗口和 JS 环境。

`meta.json` 的 `solo` 只是首次打开的建议，用户设置优先。

dock 插件共享 JS 环境、`document` 和定时器，**没有强制安全隔离**。ShadowRoot 只解决样式问题，敏感插件应使用 solo。

### 2. 本地插件与网页小窗

| 类型     | 判断方式        | 页面入口                                                          | 工作区能力 |
| -------- | --------------- | ----------------------------------------------------------------- | ---------- |
| 本地插件 | 没有 `meta.url` | `ctx.root` 是 ShadowRoot，`ctx.document` 为 `undefined`           | 授权后可用 |
| 网页小窗 | 有 `meta.url`   | 子 WebView 加载网站，`ctx.document` 是页面文档，`ctx.root` 是浮层 | 永远不可用 |

网页小窗是渲染方式，不是第三种运行模式，也可以使用 dock 或 solo。

### 3. 空页面

没有已启用的 dock 插件时，主窗口显示空页面，中间提供两个按钮：

- 「CogX 控制中心」：定位到该工作区的「我的插件」。
- 「CogX 插件市场」：定位到该工作区的「插件市场」。

没有工作区时只打开控制中心。

### 4. 内置插件

内置插件随应用打包，代码目录不放在工作区，可以默认启用和预授权。用户可以禁用或收回授权，但不能删除。内置教程插件同样适用，其数据仍在工作区 `data/built-in/` 下。

---

## 四、插件包与身份

### 1. 最小插件包

```text
my_plugin/
├── meta.json
└── main.js
```

两个文件都必需。没有有效 `meta.json`，宿主不得执行 `main.js`。

“单文件插件”指作者只需编写一个 `main.js`。剪贴板导入时，宿主根据用户输入的名称生成合法插件 ID 和最小 `meta.json`。

### 2. 静态元数据

```json
{
  "name": "极简倒计时",
  "version": "1.0.0",
  "description": "一个本地优先的倒计时插件",
  "icon": "icon.png",
  "author": "作者名称",
  "license": "MIT",
  "repository": "https://github.com/example/timer",
  "engines": {
    "cogx": ">=0.1.0"
  },
  "solo": false,
  "platforms": {
    "windows": true,
    "macos": true,
    "linux": true,
    "ios": false,
    "android": false
  },
  "permissions": {
    "network": ["api.github.com"],
    "workspace": {
      "read": true,
      "write": false
    }
  }
}
```

网页小窗再增加 `"url": "https://example.com"`。

字段规则：

- `name` 是唯一必填字段，不能为空。
- `version` 本地缺省为 `0.1.0`；提交插件市场时必须填写合法 SemVer。
- `engines.cogx` 使用 SemVer 范围。不兼容时禁止启用，并提示升级或更换版本。
- `icon` 缺省使用名称的第一个 Unicode 字素，也可以填写插件目录内的相对路径。
- `permissions` 缺省为 `{}`，声明不等于已经授权。
- `solo` 缺省为 `false`。
- `platforms` 缺省支持全部已发布平台；标记为 `false` 的平台默认禁用并说明原因。
- `description`、`author`、`license`、`repository` 可选，主要用于展示和分发。
- 未识别的权限默认拒绝，并提示升级 CogX。

元数据无效、目录名非法或缺少 `main.js` 时，列入「未加载目录」并说明原因。

### 3. 完整插件 ID

完整 ID 固定为 `<source_id>/<plugin_id>`。

- `plugin_id` 是目录名，使用 `^[a-z][a-z0-9_]{0,63}$`。
- `source_id` 是稳定的来源命名空间，必须是单个安全路径段。
- `built-in`：内置插件。
- `local`：剪贴板、本地创建、zip 导入和工作区本地插件。
- `dev`：用户选择的工作区外开发目录。宿主直接扫描，不复制进工作区。
- 其他来源：使用插件源提供的稳定 `source_id`。

`meta.json` 不写 `id` 或 `source_id`，避免多处声明不一致。改变来源命名空间等于更换插件身份。

zip 根目录必须只有一个文件夹，文件夹名即 `plugin_id`。zip 导入后使用 `local/<plugin_id>`；市场安装保留市场来源身份。

### 4. 代码变更

非内置插件的 `meta.json`、JS 模块或影响运行行为的资源发生变化，一律视为重装：

1. 卸载当前实例。
2. 将插件设为禁用。
3. 关闭全部权限。
4. 恢复默认运行位置。
5. 重新识别；阶段三再执行静态扫描。
6. 等用户重新确认后启用。

开发目录没有安全豁免。重新启用单文件插件时可以不重启整个工作区，但不提供“保存代码后自动继续运行”的热重载。

---

## 五、工作区与数据

### 1. 全局工作区注册表

用户目录下保存 `.cogx_config.json`，记录工作区数组，第一项是默认打开的工作区。每条记录至少包含：

- `id`：稳定的工作区 ID。
- `path`：规范化后的绝对路径。
- `trusted`：是否已授信。

工作区内部的 `.cogx/workspace.json` 保存同一个 `id` 和工作区名称。全局记录与本地文件共同确认身份。内部路径统一使用 `/`，拒绝 UNC 工作区根目录。

### 2. 工作区目录

```text
my_workspace/
├── .cogx/
│   ├── workspace.json
│   ├── settings.json
│   ├── plugins/<source_id>/<plugin_id>/
│   │   ├── meta.json
│   │   ├── main.js
│   │   ├── config.default.jsonc
│   │   └── README.md
│   ├── data/<source_id>/<plugin_id>/
│   │   ├── data.json
│   │   └── config.jsonc
│   ├── backups/plugins/<source_id>/<plugin_id>/
│   └── logs/
├── 我的笔记.md
└── todo.txt
```

- `settings.json`：以完整插件 ID 为键，保存启停、排序、授权、运行位置和窗口偏好。
- `plugins/`：非内置插件的代码和作者资源。
- `data.json`：宿主维护的插件运行数据，使用纯 JSON。用户可以手动修改，但不推荐，内容可能被宿主覆盖。
- `config.default.jsonc`：作者提供的默认配置。
- `config.jsonc`：用户配置，允许注释。插件只能读取，不能修改。
- `backups/`：手动更新前的源码备份。
- `logs/`：请求和运行日志。

卸载默认保留数据，用户可以选择同时删除。

### 3. 工作区授信

- **未授信工作区**：不采用工作区带来的非内置插件启用和授权状态。用户需要逐个启用、逐项授权。
- **已授信工作区**：直接采用 `.cogx/settings.json` 中保存的状态。
- 用户手动完成的启用和授权按普通状态保存。
- 用户主动新建的工作区可以直接授信；陌生路径和重复 ID 必须按未授信处理。

### 4. 配置生效与落盘

- 配置在插件启用时读入。修改 `config.jsonc` 后，需要重新启用插件或重启工作区，不做文件监听。
- 授权变化先更新内存再落盘，立即生效。落盘失败必须提示，不能假称已经保存。
- 外部手改 `settings.json` 后，需要重启工作区。
- 全局注册表和工作区文件在写入时使用文件锁，避免 CLI 与应用并发写坏。
- JSON 写入采用临时文件和原子替换，避免留下写了一半的文件。发现核心文件损坏时保留原文件并报告错误，不静默重置。

---

## 六、启动与插件生命周期

### 1. 工作区启动顺序

1. 读取全局注册表，确定要打开的工作区。
2. 规范化路径，读取 `workspace.json`，核对 ID 和授信状态。
3. 读取 `settings.json`，加载内置插件并扫描非内置插件。
4. 将无效目录列入「未加载目录」，不执行其中代码。
5. 根据平台、`engines.cogx`、启停和授信规则计算可运行集合。
6. 创建或聚焦主窗口，挂载需要运行的 dock 插件；solo 插件按用户操作打开。
7. 没有已启用的 dock 插件时显示空页面。

扫描只发现插件，不等于自动启用非内置插件。

### 2. 插件状态

- `enabled`：是否启用，持久化到 `settings.json`。
- `location`：dock 或 solo，持久化到 `settings.json`。
- `mounted`：是否已加载，只存在内存。
- `error`：最近一次运行异常，只作为运行状态展示。

启用不等于挂载成功。挂载失败时保留用户的启用和授权选择，清理本次资源并标记「运行异常」。

### 3. 挂载顺序

1. 再检查启用状态、平台、版本和元数据。
2. 创建随机身份令牌，绑定完整插件 ID 和 WebView 标签。
3. 创建 `ctx.root`；网页小窗先建立子 WebView 和页面上下文。
4. 创建受限 `ctx`，不暴露 Tauri 内部对象。
5. 加载本地 ESM，或向网页小窗注入 `main.js`。
6. 调用默认导出函数，注册生命周期、总线和计时资源。
7. 默认函数完成后标记为已挂载；失败则记录错误并清理本次实例。

### 4. 导航、隐藏与卸载

- dock 切换视图时，旧插件触发 `onHide("nav")`，新插件触发 `onShow("nav")`。
- 隐藏不等于卸载，JS 和计时仍可运行，总线订阅继续有效。
- 尚未挂载的插件收不到总线事件。
- 禁用、重载、移除或页面释放时触发 `onUnmount`。
- 卸载时先让插件执行清理回调，再由宿主取消计时和订阅、强制刷盘、销毁令牌和视图。清理回调失败也要继续卸载并记录错误。

---

## 七、身份、权限与错误

### 1. 统一 `plugin_call`

插件挂载时，Rust 生成随机令牌，映射为：

`token -> <source_id>/<plugin_id> + webviewLabel`

所有插件 API，包括 `ctx.bus`，都走统一入口：

1. 校验令牌是否存在。
2. 校验窗口标签是否匹配。
3. 从令牌表取得完整插件 ID，不接受插件自报身份。
4. 校验插件是否启用、权限是否足够。
5. 校验参数、路径、域名和资源上限。
6. 执行、记录必要日志并返回结果。

插件卸载时销毁令牌。令牌防止冒充其他插件调用 API，不能防止同一 JS 环境里的内存窥探。

敏感命令不暴露给插件。控制中心使用独立的 `Admin(windowLabel)` 身份，且不执行插件代码。

### 2. 默认禁用、默认关闭

- 非内置插件安装、导入或扫描发现后，全部默认禁用、权限全关。
- 系统不自动为非内置插件授权。
- 用户可以先设置权限，再手动启用。
- 内置插件可以随包默认启用和预授权，用户可以收回授权，但不能删除。
- 代码发生变化后重新执行上述流程。

权限声明放在 `meta.json`，实际授权放在 `settings.json`，两者不能混用。

### 3. 权限注册表

Rust core、控制中心、CLI 和官方源 CI 共用一份权限注册表。每项至少包含：

- key；
- 名称和说明；
- 风险等级；
- 是否涉及隐私；
- 需要的声明格式。

`storage`、本地资源、计时和轻提示不需要额外权限，但仍校验插件身份。`bus` 是工作区公开协作通道，不用于传输秘密，也不能作为关键操作的唯一依据。

摄像头、麦克风、定位、通知、剪贴板读取等隐私能力禁用 Web 原生入口，只能通过 Rust API 和用户授权提供。

### 4. 错误模型

跨 IPC 错误至少包含：

- `code`：稳定的机器可读错误码。
- `message`：给用户和开发者看的说明。
- `capability`：可选，指出缺少哪项能力。

未授权调用统一返回 `E_PERMISSION_DENIED`，并引导用户前往控制中心。实现时还应区分参数错误、路径拒绝、网络拒绝、超时、文件不存在和内部错误，不让调用方靠匹配错误文案判断原因。

宿主捕获未处理异常和 Promise rejection，在导航和控制中心标记「运行异常」。控制中心提供「复制错误信息」，包含完整插件 ID、错误消息和堆栈。

---

## 八、安全实现

### 1. 本地插件网络与页面行为

本地插件联网统一走 `ctx.fetch`，由 Rust 按授权域名放行。

通过 CSP 和 WebView/Rust 回调封禁：

- 顶层导航到外部网站；
- 原生表单远程提交；
- `window.open` 和插件自行创建窗口；
- 外部协议；
- 远程 iframe、脚本、模块、HTML 和 CSS；
- Web 原生隐私弹窗。

静态扫描只能补充发现风险，不能替代运行时封禁。

### 2. 禁止远程代码和动态执行

本地插件只能运行随包分发的代码：

- JS 模块通过 `ctx.asset` 取得本地 URL 后导入。
- HTML、CSS、JSON 等本地资源通过 `ctx.fetch` 读取。
- 远程普通数据通过授权后的 `ctx.fetch` 获取。
- 禁止把远程 HTML、CSS、JS 当作资源加载。
- 禁止 `eval`、`new Function`、动态脚本和其他“下载文本后执行”的方式。

CSP 不开启 `unsafe-eval`。网页小窗加载的网站自身资源是明确例外。

### 3. 全局对象不是安全边界

插件规范禁止通过全局 `window`、`document`、Tauri 内部对象或其他插件 DOM 绕过 `ctx`。

但 dock 共享 JS 环境时，无法彻底阻止这些访问。因此实现重点是：

- 不把宿主敏感能力挂到插件可发现的全局对象上；
- 能在运行时封禁的入口直接封禁；
- 阶段三用静态扫描标注可疑写法；
- 明确披露共享环境风险，敏感插件建议 solo。

不要把“规范禁止访问全局对象”写成“宿主已经实现 JS 隔离”。

### 4. 工作区路径

`ctx.workspace` 只能访问工作区根目录，禁止进入 `.cogx`。

每次访问都要规范化路径并校验真实父目录，拒绝 `..`、符号链接、junction 和其他路径逃逸。不能只检查字符串前缀。网页小窗没有 `ctx.workspace`。

### 5. 静态扫描

阶段三加入 Rust AST 静态扫描，技术选型实现时再定。

- 安装、导入和代码变更后执行。
- 结果包含文件、行号、代码片段、风险等级和建议。
- 客户端只标注，不因风险等级替用户决定。
- 官方源 CI 可以拒绝高风险或违规包。
- 命中高风险时默认建议 solo，用户仍可修改。

扫描只能提高作恶门槛，不是安全证明。

### 6. 请求日志

- `ctx.fetch` 和 Rust 导航拦截事件记录完整插件 ID、结果和时间。
- 默认记录域名与路径，查询参数脱敏。
- 日志只存本地，有容量上限，可按插件筛选和清空。
- CSP 内部拦截及网页小窗原生请求按平台能力记录，不承诺完整覆盖。

日志用于审计，不代替权限封禁。

### 7. README 安全渲染

所有 README 都按不可信内容处理：

- 禁止原始 HTML、脚本和事件属性。
- 禁止远程资源。
- 链接经安全处理后交给系统浏览器。
- 不在拥有 Admin 能力的页面中直接渲染未净化内容。

---

## 九、核心 API 标准

### 1. 基本规则

所有跨 Rust IPC 或读写数据的 API 都是异步的，包括存储、配置、资源、计时、总线和提示。

`ctx.root`、`ctx.document` 是属性；生命周期回调注册是本地 JS 操作，不需要 `await`。

插件没有 `ctx.id`，也不能自报身份。当前也没有 `ctx.window` 和 `ctx.shortcut`。

### 2. UI 与本地模块

- 小插件可以直接在 `ctx.root` 内写 HTML 和局部样式。
- 外置 HTML、CSS 使用 `ctx.fetch("./...")` 读取。
- 创建 DOM 使用 `ctx.root.ownerDocument`，不要修改全局 `body`、根元素或全局 CSS。
- 本地 JS 和第三方库先放进插件目录，再用 `await import(await ctx.asset("./module.js"))` 加载。
- 禁止 CDN、远程模块和动态执行。
- `ctx.asset` 返回可直接加载的本地资源 URL，不得越出插件目录。插件只使用返回值，不自行拼接或解析。

资源逻辑路径示例：

`cogx://w/<workspaceId>/plugins/<source_id>/<plugin_id>/icon.png`

实际 WebView URL 由平台适配。支持自定义协议的平台可以使用 `cogx://`；Tauri 2 在 Windows 上通常映射为 `http://cogx.localhost/...`。资源 URL 与 `cogx://workspace/...` 这类系统深链是两套入口，不要混淆。

### 3. 存储与配置

- `ctx.storage.get(key, fallback)`：读取可 JSON 序列化的值。
- `ctx.storage.set(key, value)`：写入 `data.json`，使用 300ms 防抖落盘。
- `ctx.storage.delete(key)`：删除一个键。
- `ctx.storage.clear()`：清空当前插件数据。
- `await ctx.storage.set()` 只表示宿主已接收并排队，不代表已经写盘。
- 禁用、卸载和重启工作区前，宿主强制刷盘。
- `ctx.getConfig(key, fallback)`：文件缺失、键缺失或解析失败时返回 fallback。
- `ctx.getConfig()`：返回整份用户配置。
- 配置属于用户，插件运行状态写入 `storage`。

### 4. 工作区文件

本地插件在授权后使用：

- `ctx.workspace.read(path)`
- `ctx.workspace.write(path, text)`
- `ctx.workspace.list(path)`
- `ctx.workspace.remove(path)`

网页小窗永远没有这组能力。

### 5. 资源与网络

- `ctx.asset("./x")`：返回插件本地资源的可加载 URL，具体格式由宿主和平台决定。
- `ctx.fetch("./x")`：读取插件目录内静态资源，不需要网络权限。
- `ctx.fetch("https://...")`：走 Rust 网关，按 `permissions.network` 和实际授权放行。
- 响应对象至少支持 `text()` 和 `json()`；失败时 Promise reject，并返回统一错误。
- 重定向目标也必须通过白名单检查。
- 私网地址默认拒绝，`127.0.0.1` 必须显式声明。
- 默认超时 30 秒，响应体上限 32 MB。
- 网页小窗页面的原生 `fetch` 不经过 Rust；插件自己的 `ctx.fetch` 仍经过。

阶段一完成 `cogx://` 系统协议注册与深链处理：

- `cogx://workspace/open?path=D:/notes`
- `cogx://plugin/run?workspace=<workspaceId>&plugin=<source_id>/<plugin_id>`

实现规则：

1. 协议注册和系统事件接收由平台适配层负责。冷启动参数和应用运行中收到的深链，都转换成同一个 core 命令。
2. core 校验协议、路径、工作区 ID 和完整插件 ID，非法参数直接拒绝。
3. 打开前必须显示应用内确认，说明目标工作区或插件；取消确认不能产生副作用。
4. 确认只负责打开或聚焦，不改变工作区授信、插件启停和权限。陌生工作区仍按未授信处理，禁用插件不能被深链自动启用。
5. 已启用插件按用户设置的 dock 或 solo 位置打开；未启用或状态异常时，引导用户前往控制中心。

### 6. 计时

- `ctx.timer.after(ms, callback)`：只触发一次。
- `ctx.timer.every(ms, callback)`：周期触发。
- 句柄支持 `remaining()`、`pause()`、`resume()`、`cancel()`。
- 单位为毫秒，真值保存在 Rust。运行期使用单调时钟，不用 JS 累加 tick。
- 最小化、遮挡或切换插件不影响计时。事件可能晚到，`remaining()` 返回 Rust 真值。
- 单调时钟在部分平台不计入休眠时间。宿主还要保存墙钟锚点，在唤醒时对账；已过期的一次性计时立即触发，周期任务不补发历史次数。
- 禁用、卸载和关窗时自动清理。

> 跨重启恢复和跨端行为待确认。当前实现不要自行增加补触发、补发或同步规则。

### 7. 生命周期、总线与提示

- `ctx.onShow(callback)`：reason 为 `nav | restore | reveal`。
- `ctx.onHide(callback)`：reason 为 `nav | minimize | taken-over`。
- `ctx.onUnmount(callback)`：禁用、重载、移除或页面释放时调用。
- `ctx.bus.emit(name, data)`：发送工作区事件。
- `ctx.bus.on(name, callback)`：订阅事件，返回异步退订函数。
- 回调收到 `(data, event)`，`event.source` 由 Rust 附加完整插件 ID。
- 总线不保证跨重启投递，也不验证事件内容是否可信。
- `ctx.toast(message)`：显示轻提示。

---

## 十、完整本地插件 API 示例

下面是一份调用方式总示例，不是要求插件在启动时执行所有操作。示例假设插件包包含 `module.js`、`data.json` 和 `assets/logo.png`，并已按需授予工作区和 `api.github.com` 网络权限。

```js
export default async function (ctx) {
  // 本地插件使用 ctx.root；ctx.document 在本地插件中为 undefined。
  // 创建元素时使用 ctx.root.ownerDocument，不使用全局 document。
  const doc = ctx.root.ownerDocument;
  const style = doc.createElement("style");
  style.textContent = "button { margin: 4px; } #output { white-space: pre-wrap; }";
  ctx.root.appendChild(style);

  const view = doc.createElement("div");
  view.innerHTML = `
    <div>
      <button id="add">增加计数</button>
      <button id="clear">清空插件数据</button>
      <button id="workspace">演示工作区读写</button>
      <button id="local">读取本地 JSON</button>
      <button id="remote">读取远程文本</button>
      <button id="assets">加载本地模块和图片</button>
      <button id="emit">发送总线事件</button>
      <button id="pause">暂停</button>
      <button id="resume">恢复</button>
      <button id="cancel">取消</button>
      <p>计数：<b id="count"></b></p>
      <p>剩余秒数：<b id="remaining"></b></p>
      <img id="logo" alt="" width="32">
      <pre id="output"></pre>
    </div>
  `;
  ctx.root.appendChild(view);

  const output = ctx.root.querySelector("#output");
  const countEl = ctx.root.querySelector("#count");
  const remainingEl = ctx.root.querySelector("#remaining");

  // 用户配置：读取单键和整份配置，插件不能修改配置。
  const intervalMinutes = await ctx.getConfig("interval", 60);
  const allConfig = await ctx.getConfig();
  const step = allConfig.step ?? 1;

  // 插件数据：只存可 JSON 序列化的值。
  let count = await ctx.storage.get("count", 0);
  countEl.textContent = String(count);
  await ctx.storage.set("temporaryKey", true);
  await ctx.storage.delete("temporaryKey");

  // 统一处理按钮错误，实际插件也可以让宿主捕获未处理异常。
  const bind = (id, action) => {
    ctx.root.querySelector(`#${id}`).onclick = async () => {
      try {
        await action();
      } catch (err) {
        output.textContent = `${err.code ?? "E_UNKNOWN"}: ${err.message}`;
        if (err.code === "E_PERMISSION_DENIED") {
          await ctx.toast(`请在控制中心授权：${err.capability ?? "所需能力"}`);
        }
      }
    };
  };

  bind("add", async () => {
    count += step;
    countEl.textContent = String(count);
    await ctx.storage.set("count", count);
    await ctx.toast("已保存");
  });

  bind("clear", async () => {
    await ctx.storage.clear();
    count = 0;
    countEl.textContent = "0";
  });

  bind("workspace", async () => {
    // 工作区写、读、列目录和删除；路径不能进入 .cogx。
    await ctx.workspace.write("cogx-example.txt", "hello");
    const text = await ctx.workspace.read("cogx-example.txt");
    const files = await ctx.workspace.list("");
    await ctx.workspace.remove("cogx-example.txt");
    output.textContent = `${text}\n工作区根目录共 ${files.length} 项`;
  });

  bind("local", async () => {
    // 本地静态资源不需要网络权限。
    const response = await ctx.fetch("./data.json");
    const data = await response.json();
    output.textContent = JSON.stringify(data, null, 2);
  });

  bind("remote", async () => {
    // 远程请求及重定向都检查授权域名。
    const response = await ctx.fetch("https://api.github.com/zen");
    output.textContent = await response.text();
  });

  bind("assets", async () => {
    // JS 模块先取得宿主资源 URL，再动态导入；其他资源也可使用该 URL。
    const moduleUrl = await ctx.asset("./module.js");
    const module = await import(moduleUrl);
    const imageUrl = await ctx.asset("./assets/logo.png");
    ctx.root.querySelector("#logo").src = imageUrl;
    output.textContent = module.message ?? "本地模块已加载";
  });

  // 总线订阅：event.source 是宿主附加的完整插件 ID，不是发送方自报身份。
  const off = await ctx.bus.on("demo:ping", (data, event) => {
    output.textContent = `来源：${event.source}\n数据：${JSON.stringify(data)}`;
  });

  bind("emit", async () => {
    await ctx.bus.emit("demo:ping", { count });
  });

  // 一次性计时和周期计时都以 Rust 中的真值为准。
  const once = await ctx.timer.after(intervalMinutes * 60 * 1000, async () => {
    await ctx.toast("计时结束");
  });

  const every = await ctx.timer.every(1000, async () => {
    const ms = await once.remaining();
    remainingEl.textContent = String(Math.ceil(ms / 1000));
  });

  bind("pause", async () => once.pause());
  bind("resume", async () => once.resume());
  bind("cancel", async () => once.cancel());

  // 隐藏不等于卸载；这些注册函数本身不需要 await。
  ctx.onShow((reason) => {
    output.textContent = `显示：${reason}`;
  });
  ctx.onHide((reason) => {
    output.textContent = `隐藏：${reason}`;
  });

  ctx.onUnmount(async () => {
    // 宿主最终也会清理资源，插件仍应主动退订和取消自己的任务。
    await off();
    await once.cancel();
    await every.cancel();
  });
}
```

---

## 十一、网页小窗

### 1. 运行与导航

- `url` 有值时，用子 WebView 加载网站并注入 `main.js`。
- 导航只允许声明域名及子域，其他链接交系统浏览器。
- 默认禁用 Service Worker、下载、`window.open` 和外部协议。
- dock 模式由宿主提供前进、后退和刷新。
- 同一站点共享数据目录和登录态，不同站点隔离。
- 页面重载或允许的导航完成后，宿主重新建立页面上下文并注入代码，同时回收旧页面的令牌和运行资源。

### 2. 桥与能力

- 只开放窄 capability，统一走 `plugin_call`。
- 按 WebView、令牌和当前 URL 校验插件身份与域名。
- 桥不挂在全局 `window`，但页面脚本仍可能发现并借用桥。
- 不提供 `ctx.workspace`，`storage`、`getConfig` 和本地资源仍可使用。
- 页面原生网络不经过 CogX，不能承诺完整记录。

### 3. 页面示例

```js
export default async function (ctx) {
  // ctx.document 是第三方页面的真实 document，只修改必要节点。
  const button = ctx.document.createElement("button");
  button.textContent = "记录标题";
  button.onclick = async () => {
    await ctx.storage.set("lastTitle", ctx.document.title);
    await ctx.toast("标题已记录");
  };
  ctx.document.body.appendChild(button);

  // ctx.root 是插件浮层，默认不接收鼠标事件，按钮需自行开启。
  ctx.root.innerHTML = `
    <button id="ping" style="position:fixed;right:16px;bottom:16px;pointer-events:auto">
      点我
    </button>
  `;
  ctx.root.querySelector("#ping").onclick = async () => {
    await ctx.toast("pong");
  };

  ctx.onUnmount(() => {
    button.remove();
  });
}
```

SPA 可能重渲染，注入节点需要按需重新挂载。不要把密钥放在页面可读取的位置。

### 4. 必须披露的风险

网页小窗可以读取和修改页面，并在用户登录后代表用户操作。页面原生网络可能绕开 CogX 外发数据，站点 XSS 或恶意脚本还可能影响网站账号、同源数据和插件数据。

安装时按域名提示，详情页和 README 顶部必须显示高风险说明。禁止工作区访问只能缩小影响范围，不能消除这些风险。

---

## 十二、控制中心与 CLI

### 1. 控制中心

插件相关位置固定为两个页面：

- **我的插件**：管理已安装插件，包括启停、排序、运行位置、权限、配置、README、日志、错误、更新和回滚。
- **插件市场**：管理未安装插件，包括按来源检索、搜索、详情和安装，同时负责插件源管理。

其余页面：

- **工作区**：列表、新建、切换、默认项、打开目录、移除注册。
- **窗口与主题**：窗口列表、置顶、透明度、边框和日夜模式。
- **故障处理**：存储刷盘、工作区重启、无响应检测。
- **本地入口**：zip 导入、从剪贴板创建、教程与 API 文档。

阶段一先实现「我的插件」和市场空状态。市场检索、源管理、在线安装、更新和回滚到阶段三接入。

所有插件源默认禁用，启用后市场才显示内容。安装或创建的插件进入「我的插件」，仍默认禁用。

剪贴板创建时，用户输入名称，宿主生成合法 ID 和最小 `meta.json`。

### 2. 核心 CLI

阶段一实现可用的 `cogx -h` 和核心命令，至少覆盖：

- 工作区列表、新建、切换和移除注册；
- 插件列表、安装、卸载、启停、授权和排序；
- zip 导入与剪贴板创建对应的插件创建能力；
- 日志、运行状态和错误查询。

阶段三再增加源管理、手动检查、单个更新和批量更新。

CLI 与控制中心调用同一套 core。应用运行时通过单实例通道交付命令；未运行时直接操作 core。两种情况都使用相应文件锁，失败时返回非零退出码和明确错误。

---

## 十三、分发、安装、更新与回滚

本节主要在阶段三实现，阶段二冻结目录、元数据、索引和下载指针格式。

### 1. 来源

- **官方免费源**：作者发布 zip，通过 PR 或 Issue 表单提交下载指针。
- **第三方 HTTP 源**：公开静态索引和 zip 下载地址。
- **本地目录源**：扫描固定目录，没有远程索引和包哈希。
- **Steam 创意工坊**：仅 Steam 版提供，由 Steam 下载，CogX 扫描约定目录。
- **官方精选源**：阶段四提供，付费内容需要账号和服务端权益校验。
- **本地 zip**：是导入方式，不是来源。

GitHub、Gitee、对象存储和普通网站都只是通用 HTTP 托管，不增加平台专用协议。

所有源默认禁用。未获用户授权前，不主动连接第三方源。禁用源不会卸载已经安装的插件。

### 2. 索引与包体分离

索引用于浏览，zip 用于安装，两者可以放在不同位置。

索引条目至少包含：

- `plugin_id`、名称、介绍、作者、图标和分类；
- 版本、更新时间、平台和 `engines.cogx`；
- 权限摘要、状态和风险标记；
- zip 下载地址、`sha256` 和体积。

官方源使用两层静态文件：

- `latest.json`：很小的当前指针，不缓存。
- `index.<hash>.json`：文件名带内容哈希，可以长期缓存。

客户端先读指针，再读完整索引。搜索和筛选在客户端完成，不需要服务端分页。

阶段三同时实现稳定 `source_id`、索引签名、来源身份校验和防冒充规则。包体 `sha256` 只核对下载完整性，不代表代码安全。

### 3. 作者上架与 CI

作者提交的下载指针至少包含 `plugin_id`、`version` 和 `download`。

CI 负责：

1. 下载 zip，防止路径逃逸，检查目录结构和文件大小。
2. 静态读取 `meta.json`，检查必填字段、SemVer、平台、权限和 `engines.cogx`。
3. 比对下载指针与包内版本，计算实际 `sha256` 和体积。
4. 检查版本递增，执行静态扫描并生成权限摘要。
5. 审核通过后生成静态索引，不把索引产物推回主分支。

人工主要检查空壳、重复、冒充和明显恶意内容。权限扩张的更新优先人工复核。

免费源不需要数据库、上传后台或常驻抓取服务。

### 4. 安装

1. 校验 zip 结构和路径，核对 `sha256`。
2. 读取并校验元数据、平台和兼容性。
3. 先写入临时目录，成功后再移动到对应来源目录。
4. 市场安装保留 `<source_id>/<plugin_id>`，zip 导入使用 `local/<plugin_id>`。
5. 加入「我的插件」，默认禁用、权限全关。
6. 阶段三展示静态扫描结果，但不替用户做安装决定。

格式错误、哈希不符或元数据无效时不安装，也不留下半成品目录。

### 5. 更新与回滚

CogX 可以自动检查更新，但下载和安装必须由用户确认。支持单个更新和勾选后的批量更新。

更新前备份当前源码：

`.cogx/backups/plugins/<source_id>/<plugin_id>/<version>_<yyyymmddTHHMMSSZ>.zip`

更新保留插件数据。更新或回滚后都按代码变更处理：禁用、权限重置、运行位置恢复默认、重新识别和扫描。

回滚只恢复选定源码，不恢复历史数据。备份由用户管理，默认不进入未来的云同步。

创意工坊和 DLC 的文件由 Steam 下载，只要文件发生变化，同样按代码变更处理。

### 6. 下架状态

索引状态只影响分发，不删除用户文件和数据：

- `normal`：正常。
- `deprecated`：停止维护，仍可安装，但显示提示。
- `disabled`：禁止新安装，通知已安装用户，不强制卸载。

---

## 十四、阶段一实施顺序

按依赖关系推进，每一步都保持可运行、可验证。

### 第一步：core 基础

- 定义完整插件 ID、工作区记录、插件状态、权限和统一错误。
- 实现注册表、工作区目录、文件锁、原子写入和路径规范化。
- 先写 core 测试，再接任何 UI。

### 第二步：插件发现与状态

- 读取 `meta.json`，扫描内置、`local` 和 `dev` 插件。
- 实现无效目录报告、授信规则、启停、排序和运行位置。
- 实现剪贴板和 zip 导入。

### 第三步：窗口与运行时

- 实现控制中心单例、工作区主窗口、solo 窗口和空页面。
- 实现 dock 导航、ShadowRoot、挂载、隐藏、卸载和异常清理。
- 实现 `cogx://` 协议注册、冷启动与运行中接收、统一 core 路由和确认窗口。
- 实现身份令牌、统一 `plugin_call` 和 Admin 身份。

### 第四步：核心能力

- 实现存储、配置、本地资源、工作区文件、总线、提示和错误回传。
- 实现 Rust 网络网关、路径防护、导航封禁和日志。
- 实现 Rust 计时及休眠处理，不实现尚未确认的跨重启或跨端恢复规则。

### 第五步：管理入口

- 控制中心接通全部阶段一 core 能力。
- CLI 接通工作区、插件、权限、日志和状态等核心命令。
- 验证应用运行与未运行两种 CLI 路径，结果保持一致。

### 第六步：网页小窗与整体验证

- 实现子 WebView、页面注入、导航限制、桥校验和高风险提示。
- 用自研插件覆盖全部 API 和异常路径。
- 安全校验与对应能力同步完成，最后再做一次集中复核。

---

## 十五、阶段一验收清单

### 工作区与数据

- 新建、打开、切换和移除工作区都正确。
- 未授信工作区不会继承非内置插件的启用和授权。
- CLI 与应用并发操作不会写坏注册表或设置。
- 异常中断不会留下半个 JSON 文件。
- 路径穿越、符号链接和 `.cogx` 访问均被拒绝。

### 插件与权限

- 无效元数据不会执行代码，并能看到未加载原因。
- 非内置插件导入后默认禁用、权限全关。
- 代码变化后禁用、权限重置、运行位置恢复默认。
- 未授权网络、重定向和私网地址均被拒绝。
- 插件不能通过自报 ID 冒充其他插件。

### 运行与 API

- dock、solo、空页面和导航生命周期正确。
- dock 隐藏后计时和总线订阅仍有效，卸载后资源被清理。
- 存储防抖、禁用前刷盘和配置回退符合规则。
- 本地模块能加载，远程代码和动态执行被阻止。
- 未处理异常能在控制中心看到并复制完整信息。
- 窗口遮挡、最小化和休眠唤醒后的运行期计时符合规则。
- 跨重启恢复与跨端行为不参与本轮验收，等待单独确认。

### 控制中心、CLI、系统协议与网页小窗

- 控制中心和核心 CLI 能完成一致的日常管理。
- CLI 在应用运行和未运行时都能正确使用 core 与文件锁。
- 冷启动和运行中收到 `cogx://` 深链时，都经过同一个 core 流程和应用内确认。
- 取消确认不产生副作用；陌生工作区不自动授信，禁用插件不自动启用。
- 网页小窗只允许声明域名及子域导航，其他链接交系统浏览器。
- 网页小窗没有工作区能力，安装和启用前显示高风险提示。
- 至少 5 款自研插件日用，连续 7 天零崩溃。
- 不懂代码的用户能按 Prompt 完成生成、导入、启用、复制错误和重新导入。

---

## 十六、后续阶段与已知边界

### 后续阶段

- **阶段二**：集中开发《莫尔》插件并发布独立版，只修复真实开发暴露的底座问题。
- **阶段三**：开源、插件市场、在线源、创意工坊、静态扫描、索引签名、更新和回滚。
- **阶段四**：账号、储值、会员、官方精选源、付费插件和云同步。
- **阶段五**：移动端、局域网同步和跨端工作区。
- **阶段六**：增加公开系统 API，具体功能仍由插件承载。

### 已知边界

1. dock 本地插件共享 JS 环境，没有强制隔离，可能读取其他插件内容或监听整窗输入。
2. 身份令牌只防冒充调用，不防内存窥探。
3. 网页小窗原生网络无法由 Rust 完整管控和记录。
4. 网页小窗的桥对页面可见，站点脚本可能借用当前插件能力。
5. 静态扫描不能识别所有刻意隐藏的恶意行为。
6. 工作区总线是公开协作通道，事件可能来自任何已启用插件。
7. 不做 JS 侧强制隔离，独立 realm 等强化列为远期技术债。
8. 计时的跨重启恢复和跨端行为尚未确认，不按已确定需求实现。

---

## 附录：插件生成 Prompt Protocol

这段 Prompt 用于让普通对话 AI 生成单个本地插件，不用于指导 CogX 宿主开发。

```markdown
你是一个 CogX 桌面插件开发专家。请编写一个符合 CogX 标准的单代码文件插件 main.js。

规则：

1. 只输出一个 JavaScript 代码块，不要输出 meta.json、打包配置或解释；
2. 必须 export default async function(ctx) {...}，不要导出 meta；
3. 用 ctx.root 挂载 UI，样式只作用于 ctx.root；
4. 所有存储、配置、资源、计时、总线和 toast 调用都必须 await；
5. 数据使用 await ctx.storage.get(k, fallback) / set(k, v)，只存可 JSON 序列化的值；
6. 用户配置使用 await ctx.getConfig(k, fallback)，不要修改；
7. 计时使用 await ctx.timer.after / every，不要用 setInterval 做长周期计时；
8. 在 ctx.onUnmount 中清理自己创建的监听和任务；
9. 不访问全局 document、window 或其他插件 DOM；创建元素使用 ctx.root.ownerDocument；
10. 禁止远程 JS、HTML、CSS、CDN、eval、new Function 和动态脚本；
11. 本地模块通过 await import(await ctx.asset("./module.js")) 加载；
12. 禁止 Node、Electron、invoke、**TAURI_INTERNALS**、localStorage 和 IndexedDB；
13. 不假设宿主提供 Vue、React、Tailwind、全局 CSS 或其他库。

我的需求是：[用户输入需求]
```

网页小窗需要另一段专用 Prompt：明确允许 `ctx.document`，禁止 `ctx.workspace`，并说明页面原生网络不受 CogX 完整控制。
