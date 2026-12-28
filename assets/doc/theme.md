# theme.md

## 主题结构

主题是一个目录，目录名即主题名（小写字母、数字、连字符）；工作区私有主题放在 `<工作区路径>/.cogx/themes/<主题名>/`，来源为 `local`。主题标识固定为 `<source>.<theme-name>`。

```text
<theme-name>/
├── meta.json          # 必需：主题元数据与样式声明
├── common.css         # 可选：公共变量与公共样式
├── control.css        # 可选：控制中心
├── workspace.css      # 可选：工作区主窗
├── dock.css           # 可选：独立插件坞窗口
├── presets.css        # 可选：独立场景预设窗口
├── dialog.css         # 可选：弹窗
├── plugin.css         # 可选：一般插件页面
├── navbar.css         # 可选：导航栏（单文件，不是数组）
├── assets/            # 可选：图片、字体等静态资源
└── readme.md          # 可选：说明书，由 meta.json 的 readme 指定
```

未在 `meta.json` 中声明的 CSS、说明书、资源不会被读取；主题不能包含脚本。

## meta.json

```jsonc
{
  "title": "我的主题", // 缺省为主题名
  "version": "1.0.0", // 缺省 0.0.0
  "author": "作者", // 缺省空
  "description": "一句话简介", // 缺省空
  "keywords": ["关键词"], // 缺省 []
  "ui": ["*"], // 必填：支持的 UI 标识数组，["*"] 表示通用主题
  "readme": "./readme.md", // 可选：说明书相对路径，支持 .md / .html
  "style": {
    "common": ["./common.css"],
    "control": ["./control.css"],
    "workspace": ["./workspace.css"],
    "dock": ["./dock.css"],
    "presets": ["./presets.css"],
    "dialog": ["./dialog.css"],
    "plugin": ["./plugin.css"],
    "navbar": "./navbar.css", // 可选，单文件
  },
}
```

- `ui` 必填；可以写多个 UI 标识或 `"*"`；不兼容当前 UI 的主题在列表中置灰不可选。
- `style` 数组按声明顺序加载；所有路径必须是主题包内相对路径且以 `.css` 结尾。
- `common` 加载到宿主页面与一般插件页面；`plugin` 只加载到一般插件页面；Weblet 不加载页面主题样式，只接收 `common` 变量用于导航栏、滚动条与基础样式。
- `navbar.css` 只作用于导航栏 Shadow DOM；它不加载 `common` 样式规则，但能直接使用 `common` 变量，`url()` 资源会被内联。
- 工作区主题影响该工作区的主窗、独立插件坞、场景预设窗与插件弹窗；控制中心只能选内置或全局主题；空主题使用默认基调。
- 切换 UI 会清空所有已选主题与主题时间表；删除主题会清空引用它的选择与时间表规则。

## CSS 规则

- 不允许 `@import`；需要拆分时在 `style` 数组按顺序声明多个文件。
- 允许 `url()` 但只允许主题目录内的相对路径；不允许绝对路径、协议地址、`data:`、`file://`、`//`、`..` 越界、隐藏文件。
- 支持常见图片与字体格式（PNG/JPEG/WebP/AVIF/GIF/SVG/ICO/WOFF/WOFF2/TTF/OTF）。
- 主题应只使用标准 CSS、公开视觉变量与 `data-cogx-*` 钩子，不依赖 UI 内部类名与 DOM 结构。
- 宿主页面加载顺序：基础样式 → UI 样式 → `common` → 当前页面专属样式；导航栏样式排在基础导航栏样式之后。
- 无明暗切换字段；深色主题直接覆盖同名变量。
- 公开工具类：`.cogx-hover`、`.cogx-hover--subtle`、`.cogx-highlight`、`.cogx-scroll-area`。

## 公开视觉变量（默认基调为 neutral 亮色）

```css
:root {
  /* 基础与表面 */
  --background: #ffffff;
  --foreground: #0a0a0a;
  --card: #ffffff;
  --card-foreground: #0a0a0a;
  --popover: #ffffff;
  --popover-foreground: #0a0a0a;

  /* 交互与语义 */
  --primary: #171717;
  --primary-foreground: #fafafa;
  --secondary: #f5f5f5;
  --secondary-foreground: #171717;
  --muted: #f5f5f5;
  --muted-foreground: #737373;
  --accent: #f5f5f5;
  --accent-foreground: #171717;
  --destructive: #e7000b;

  /* 边框、表单与焦点 */
  --border: #e5e5e5;
  --input: #e5e5e5;
  --ring: #a1a1a1;

  /* 图表 */
  --chart-1: #d4d4d4;
  --chart-2: #737373;
  --chart-3: #525252;
  --chart-4: #404040;
  --chart-5: #262626;

  /* 侧边栏与导航 */
  --sidebar: #fafafa;
  --sidebar-foreground: #0a0a0a;
  --sidebar-primary: #171717;
  --sidebar-primary-foreground: #fafafa;
  --sidebar-accent: #f5f5f5;
  --sidebar-accent-foreground: #171717;
  --sidebar-border: #e5e5e5;
  --sidebar-ring: #a1a1a1;

  /* 窗口外壳与标题栏令牌（主题通常无需覆盖） */
  --cogx-window-background: var(--background);
  --cogx-window-border: color-mix(in srgb, var(--foreground) 20%, var(--background));
  --cogx-window-gradient: linear-gradient(
    180deg,
    color-mix(in srgb, var(--primary) 7%, var(--background)) 0%,
    var(--background) 42%,
    var(--background) 100%
  );
  --cogx-titlebar-background: var(--background);
  --cogx-titlebar-gradient: linear-gradient(
    90deg,
    color-mix(in srgb, var(--primary) 9%, var(--background)) 0%,
    var(--background) 55%,
    var(--background) 100%
  );
  --cogx-surface-texture: radial-gradient(
    circle at 1px 1px,
    color-mix(in srgb, var(--foreground) 6%, transparent) 1px,
    transparent 0
  );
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

  /* 间距（4px 网格，2xs 为 2px） */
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

## 导航栏钩子

- 导航栏挂在 Shadow DOM 中：`[data-cogx-navbar-host]`、`[data-cogx-navbar-capsule]`、`[data-cogx-navbar-action="back" | "forward" | "reload" | "home" | "settings" | "copy-address" | "expand"]`、`[data-cogx-navbar-address-row]`、`[data-cogx-navbar-address]`、`[data-cogx-navbar-copied]`。
- `navbar.css` 中相对资源会被内联为 `data:`；导航栏颜色随 `common` 变量与主题热更新。

## 插件使用变量

插件 CSS 直接使用 `var(--background)`、`var(--foreground)`、`var(--card)`、`var(--card-foreground)`、`var(--border)`、`var(--radius-lg)`、`var(--spacing-lg)`、`var(--font-sans)`、`var(--font-size-sm)` 等；一般插件页面加载主题 `common` 与 `plugin` 样式并随主题切换热更新，Weblet 只接收导航栏与基础样式变量。
