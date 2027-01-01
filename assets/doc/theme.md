# theme.md

主题是纯 CSS + 静态资源目录，不含脚本。工作区私有主题目录：`<工作区>/.cogx/themes/<theme-name>/`，`theme-name` 仅小写字母、数字、连字符；标识 `<source>.<theme-name>`。

```text
<theme-name>/
├── meta.json          # 必需
├── common.css         # 可选：公共变量与公共样式
├── control.css        # 可选：控制中心
├── workspace.css      # 可选：工作区主窗
├── dock.css           # 可选：独立插件坞
├── presets.css        # 可选：独立分屏预设窗
├── dialog.css         # 可选：弹窗
├── plugin.css         # 可选：一般插件页面
├── navbar.css         # 可选：导航栏
├── assets/            # 可选：图片、字体等
└── readme.md          # 可选：说明书，由 meta.json.readme 指定
```

未在 `meta.json` 声明的文件不会被读取。

## meta.json

```jsonc
{
  "title": "我的主题", // 缺省为主题名
  "version": "1.0.0", // 缺省 "0.0.0"
  "author": "作者", // 缺省空
  "description": "一句话简介", // 缺省空
  "keywords": ["关键词"], // 缺省 []
  "ui": ["*"], // 必填：兼容的 UI 标识，["*"] = 通用
  "readme": "./readme.md", // 可选：相对路径，支持 .md / .html
  "style": {
    "common": ["./common.css"],
    "control": ["./control.css"],
    "workspace": ["./workspace.css"],
    "dock": ["./dock.css"],
    "presets": ["./presets.css"],
    "dialog": ["./dialog.css"],
    "plugin": ["./plugin.css"],
    "navbar": "./navbar.css", // 单文件
  },
}
```

- 上面是带注释的示意；`meta.json` 必须写成标准 JSON（不能带注释与尾逗号），解析失败的主题会被忽略。
- `ui` 必填；不兼容当前 UI 的主题在列表中置灰不可选。
- `style` 数组按顺序加载；路径须为主题包内相对路径且以 `.css` 结尾。
- `common` 加载到宿主页面与一般插件页面；`plugin` 只加载到一般插件页面；Weblet 不加载 `common` / `plugin` 页面样式，只在远程页面注入 `cogx-base.css` 与当前主题 `common` 变量（变量加 `--cogx-` 前缀，见 `plugin-api.md`）。
- `navbar.css` 只作用于导航栏 Shadow DOM：不加载 `common` 规则但可直接用其变量，`url()` 内联为 `data:`。
- 工作区主题影响该工作区的主窗、独立插件坞、分屏预设窗与插件弹窗；控制中心只能选内置或全局主题；未选主题使用默认基调。
- 切换 UI 清空全部主题选择与时间表；删除主题清空引用它的选择与时间表规则。

## CSS 规则

- 禁用 `@import`；需要拆分时在 `style` 数组按顺序声明多个文件。
- `url()` 只允许主题目录内相对路径；禁止绝对路径、协议地址、`data:`、`file://`、`//`、`..` 越界与隐藏文件。
- 允许格式：PNG/JPEG/WebP/AVIF/GIF/SVG/ICO/WOFF/WOFF2/TTF/OTF。
- 只用标准 CSS、公开变量与 `data-cogx-*` 钩子；不依赖 UI 内部类名与 DOM 结构。
- 加载顺序：基础样式 → UI 样式 → `common` → 页面专属样式；导航栏主题样式排基础导航样式之后。
- 宿主样式在 `@layer base` / `@layer components` / `@layer utilities`；主题样式不在任何 `@layer` 内，无需 `!important` 即可覆盖。
- 运行时动态布局（侧栏宽度、标签宽度、目录缩进、主题色卡色块等）用内联样式；主题改容器、尺寸令牌与钩子，不覆盖这些内联值。
- 公开工具类：`.cogx-hover`、`.cogx-hover--subtle`、`.cogx-highlight`、`.cogx-scroll-area`。

## 公开变量（默认基调 light）

覆盖同名变量即可换肤；无明暗切换字段，深色主题在同一 `:root` 写深色值。

```css
:root {
  color-scheme: light;

  /* 基础与表面 */
  --background: #f9fafb;
  --foreground: #0f0f10;
  --card: #fdfdfe;
  --card-foreground: #0f0f10;
  --popover: #fdfdfe;
  --popover-foreground: #0f0f10;

  /* 交互与语义 */
  --primary: #171b1f;
  --primary-foreground: #fafafa;
  --secondary: #eaebec;
  --secondary-foreground: #2a2b2d;
  --muted: #eff0f1;
  --muted-foreground: #555556;
  --accent: #e7e8e9;
  --accent-foreground: #252728;
  --destructive: #ba2b2e;

  /* 边框与焦点 */
  --border: #dddedf;
  --input: #dddedf;
  --ring: #7d8185;

  /* 图表 */
  --chart-1: #83868a;
  --chart-2: #72757a;
  --chart-3: #5e6468;
  --chart-4: #515257;
  --chart-5: #3f4345;

  /* 侧边栏 */
  --sidebar: #f5f6f7;
  --sidebar-foreground: #0f0f10;
  --sidebar-primary: #171b1f;
  --sidebar-primary-foreground: #fafafa;
  --sidebar-accent: #e7e8e9;
  --sidebar-accent-foreground: #252728;
  --sidebar-border: #dddedf;
  --sidebar-ring: #7d8185;

  /* 窗口外壳与标题栏（主题通常无需覆盖） */
  --cogx-window-background: var(--background);
  --cogx-window-border: color-mix(in srgb, var(--foreground) 20%, var(--background));
  --cogx-window-gradient: linear-gradient(
    180deg,
    color-mix(in srgb, var(--primary) 6%, transparent),
    transparent 42%
  );
  --cogx-titlebar-gradient: linear-gradient(
    180deg,
    color-mix(in srgb, var(--primary) 7%, transparent),
    transparent
  );
  --cogx-surface-texture: radial-gradient(
    circle at 1px 1px,
    color-mix(in srgb, var(--foreground) 5%, transparent) 1px,
    transparent 0
  );
  --cogx-titlebar-background: var(--background);
  --cogx-titlebar-foreground: var(--foreground);
  --cogx-titlebar-border: var(--border);
  --cogx-titlebar-height: 2.25rem;

  /* 圆角 */
  --radius: 0.625rem;
  --radius-sm: calc(var(--radius) * 0.6);
  --radius-md: calc(var(--radius) * 0.8);
  --radius-lg: var(--radius);
  --radius-xl: calc(var(--radius) * 1.4);
  --radius-2xl: calc(var(--radius) * 1.8);
  --radius-3xl: calc(var(--radius) * 2.2);
  --radius-4xl: calc(var(--radius) * 2.6);

  /* 字体 */
  --font-sans: "Inter Variable", "Inter", "Microsoft YaHei", "PingFang SC", system-ui, sans-serif;
  --font-mono: "JetBrains Mono", "Cascadia Code", "Consolas", monospace;
  --font-weight-normal: 400;
  --font-weight-medium: 500;
  --font-weight-semibold: 600;

  /* 字号与行高 */
  --font-size-2xs: 0.6875rem;
  --line-height-2xs: 1rem;
  --font-size-xs: 0.75rem;
  --line-height-xs: 1rem;
  --font-size-sm: 0.875rem;
  --line-height-sm: 1.25rem;
  --font-size-base: 1rem;
  --line-height-base: 1.5rem;
  --font-size-lg: 1.125rem;
  --line-height-lg: 1.75rem;
  --font-size-xl: 1.25rem;
  --line-height-xl: 1.75rem;
  --font-size-2xl: 1.5rem;
  --line-height-2xl: 2rem;

  /* 间距（4px 网格） */
  --spacing-2xs: 0.125rem;
  --spacing-xs: 0.25rem;
  --spacing-sm: 0.5rem;
  --spacing-md: 0.75rem;
  --spacing-lg: 1rem;
  --spacing-xl: 1.5rem;
  --spacing-2xl: 2rem;
  --spacing-3xl: 3rem;
  --spacing-4xl: 4rem;
}
```

## 示例

```css
/* common.css：覆盖变量，所有宿主页面与一般插件页面生效 */
:root {
  --primary: #2563eb;
  --primary-foreground: #f8fafc;
  --radius: 0.75rem;
}

/* control.css：用窗口根与区域钩子定制，不依赖内部类名 */
[data-cogx-control-window] [data-cogx-titlebar] {
  height: var(--cogx-titlebar-height);
  background: var(--cogx-titlebar-background);
  border-bottom: 1px solid var(--cogx-titlebar-border);
}
[data-cogx-control-window] [data-cogx-shell-sidebar] {
  background: var(--sidebar);
}

/* plugin.css：只作用于一般插件页面；插件自行用公开变量写样式 */
:root {
  --accent: #dbeafe;
}

/* navbar.css：导航栏 Shadow DOM 内，可用 common 变量 */
[data-cogx-navbar-capsule] {
  background: color-mix(in srgb, var(--background) 82%, transparent);
  border: 1px solid var(--border);
  border-radius: 9999px;
}
```

## data-cogx 钩子

- 窗口根：`[data-cogx-workspace-window]`、`[data-cogx-control-window]`、`[data-cogx-dock-window]`、`[data-cogx-presets-window]`、`[data-cogx-dialog-window][data-cogx-window-kind="auth"|"confirm"|"fault"|"notify"|"quota"]`。
- 共享外壳与区域：`[data-cogx-shell]`、`[data-cogx-shell-block]`（`cogx-workspace-app` / `cogx-control-app`）、`[data-cogx-titlebar]`、`[data-cogx-shell-header]`、`[data-cogx-shell-sidebar-header]`、`[data-cogx-shell-tabbar]`、`[data-cogx-sidebar]`、`[data-cogx-shell-sidebar]`、`[data-cogx-sidebar-resizer]`、`[data-cogx-shell-main]`、`[data-cogx-shell-content]`、`[data-cogx-workspace-sidebar]`、`[data-cogx-workspace-content]`、`[data-cogx-control-sidebar]`、`[data-cogx-control-main]`、`[data-cogx-control-page]`、`[data-cogx-control-page-inner]`、`[data-cogx-presets-content]`。
- 标题栏与窗口按钮：`[data-cogx-titlebar-drag]`、`[data-cogx-titlebar-title]`、`[data-cogx-window-controls]`、`[data-cogx-window-control="minimize"|"maximize"|"close"]`、`[data-cogx-resize-handles]`。
- 标签栏：`[data-cogx-tabs]`、`[data-cogx-tabs-row]`、`[data-cogx-tab]`；激活标签 `[data-cogx-active="true"]`。
- 独立插件坞：`[data-cogx-dock-shell]`（`[data-cogx-glass="true"|"false"]`）、`[data-cogx-dock-titlebar]`、`[data-cogx-dock-content]`、`[data-cogx-dock-grid]`、`[data-cogx-dock-card]`（运行/激活：`[data-cogx-running="true"]` / `[data-cogx-active="true"]`）、`[data-cogx-dock-pin]`、`[data-cogx-dock-close]`。
- 目录树：`[data-cogx-explorer]`（工作区文件列表）、`[data-cogx-tree]`（授权弹窗目录树）；共用 `.cogx-tree-row`、`.cogx-tree-row__caret`、`.cogx-tree-row__icon`、`.cogx-tree-row__name`、`.cogx-tree-row__spinner`。
- 导航栏（Shadow DOM）：`[data-cogx-navbar-host]`、`[data-cogx-navbar-capsule]`、`[data-cogx-navbar-action="back"|"forward"|"reload"|"home"|"settings"|"copy-address"|"expand"]`、`[data-cogx-navbar-address-row]`、`[data-cogx-navbar-address]`、`[data-cogx-navbar-copied]`。

## 插件页面用法

一般插件页面加载 `common` + `plugin` 并随主题热更新，可直接用公开变量（如 `var(--background)`、`var(--border)`、`var(--radius-lg)`、`var(--font-sans)`）；Weblet 远程页面用带 `--cogx-` 前缀的同名变量（如 `var(--cogx-background)`）与 `.cogx-*` 公开工具类。
