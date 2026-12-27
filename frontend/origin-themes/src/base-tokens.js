// 默认基调里的非颜色视觉变量：与《3.主题规范》保持逐项一致，主题只覆盖颜色与 color-scheme。

/// 跨平台基础 reset 与公开工具类：只统一各平台（macOS / Windows / Linux / Android / iOS）最容易分叉、且不影响原生控件与第三方框架的默认差异；
/// 不重置表单外观、边框与排版细节，主题变量负责配色与字体，具体视觉交给 UI / 插件 / 主题样式。
/// 以 `cogx-` 开头的公开类（`cogx-selectable`、`cogx-hover`、`cogx-highlight`、`cogx-scroll-area`）宿主 UI、主题与插件都可直接复用。
export const BASE_RESET_CSS = [
  "*,*::before,*::after{box-sizing:border-box}",
  "html{-webkit-text-size-adjust:100%;text-size-adjust:100%;-webkit-tap-highlight-color:transparent;-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale}",
  "body{margin:0}",
  "button,input,select,textarea{font:inherit;color:inherit}",
  // 桌面应用默认文字与图片不可选中；需要复制的内容显式加 .cogx-selectable，输入与可编辑区域保持可选。
  "html,body{user-select:none;-webkit-user-select:none;scrollbar-gutter:stable}",
  "img{-webkit-user-drag:none;user-select:none;-webkit-user-select:none}",
  '.cogx-selectable,input,textarea,[contenteditable="true"],[contenteditable=""]{user-select:text;-webkit-user-select:text}',
  "::selection{background:var(--primary);color:var(--primary-foreground)}",
  // 统一 macOS 风格滚动条：轨道不可见，滑块是一块圆角半透明玻璃；纵向上下与横向左右内缩避开窗口圆角，
  // hover 只在固定轨道内变宽（10px 占位不变），不改变颜色、不挤压内容；background-clip 用 padding-box 保证圆角不被内缩边框吃掉。
  "::-webkit-scrollbar{width:10px;height:10px;background:transparent}",
  "::-webkit-scrollbar-track{background:transparent}",
  "::-webkit-scrollbar-thumb{min-width:32px;min-height:32px;background-color:color-mix(in srgb,var(--foreground) 28%,transparent);background-image:linear-gradient(180deg,rgba(255,255,255,.32),rgba(255,255,255,0) 58%);border-radius:9999px;border:3px solid transparent;background-clip:padding-box;cursor:pointer;-webkit-backdrop-filter:blur(10px) saturate(1.25);backdrop-filter:blur(10px) saturate(1.25);transition:border-width 140ms ease,opacity 140ms ease}",
  // 纵向滑块顶部留 10px、底部留 18px，横向滑块左右各留 10px，避免滑到端点时被窗口圆角裁切。
  "::-webkit-scrollbar-thumb:vertical{border-top-width:10px;border-bottom-width:18px}",
  "::-webkit-scrollbar-thumb:horizontal{border-left-width:10px;border-right-width:10px}",
  "::-webkit-scrollbar-thumb:hover{border-width:2px}",
  "::-webkit-scrollbar-thumb:vertical:hover{border-top-width:10px;border-bottom-width:18px}",
  "::-webkit-scrollbar-thumb:horizontal:hover{border-left-width:10px;border-right-width:10px}",
  "::-webkit-scrollbar-thumb:active{border-width:2px;opacity:.9}",
  "::-webkit-scrollbar-thumb:vertical:active{border-top-width:10px;border-bottom-width:18px}",
  "::-webkit-scrollbar-thumb:horizontal:active{border-left-width:10px;border-right-width:10px}",
  "::-webkit-scrollbar-corner{background:transparent}",
  "::-webkit-scrollbar-button{display:none;width:0;height:0}",
  // 可滚动区域统一预留两侧滚动条槽位：滚动条出现或消失时内容宽度不变，左右视觉对称。
  ".cogx-scroll-area{scrollbar-gutter:stable both-edges}",
  // 统一玻璃 hover：轻微放大并向左上偏移，阴影窄而靠右下，左上角斜向高光形成悬浮玻璃质感；不改文字与背景颜色。
  // 宿主与插件共用；密集区域加 --subtle 收敛幅度，区域可覆盖 --cogx-hover-* 变量微调。
  ".cogx-hover{position:relative;z-index:0;cursor:pointer;--cogx-hover-scale:1.03;--cogx-hover-opacity:.9;--cogx-hover-shift-x:-1px;--cogx-hover-shift-y:-1px;--cogx-hover-shadow:0 2px 4px rgba(0,0,0,.16);--cogx-hover-sheen:1;transition:transform 160ms cubic-bezier(.2,.8,.2,1),opacity 160ms ease,filter 160ms ease;transform-origin:center}",
  '.cogx-hover::before{content:"";position:absolute;inset:0;z-index:-1;border-radius:inherit;pointer-events:none;background:linear-gradient(135deg,rgba(255,255,255,.36),rgba(255,255,255,0) 56%),color-mix(in srgb,var(--foreground) 6%,transparent);box-shadow:inset 0 0 0 1px color-mix(in srgb,var(--foreground) 9%,transparent);opacity:0;transition:opacity 160ms ease}',
  '.cogx-hover:hover:not(:disabled):not([aria-disabled="true"]),.cogx-hover[data-highlighted]{z-index:1;transform:translate(var(--cogx-hover-shift-x),var(--cogx-hover-shift-y)) scale(var(--cogx-hover-scale));opacity:var(--cogx-hover-opacity);filter:drop-shadow(var(--cogx-hover-shadow));-webkit-backdrop-filter:blur(12px) saturate(1.2);backdrop-filter:blur(12px) saturate(1.2)}',
  '.cogx-hover:hover:not(:disabled):not([aria-disabled="true"])::before,.cogx-hover[data-highlighted]::before{opacity:var(--cogx-hover-sheen)}',
  '.cogx-hover:disabled,.cogx-hover[aria-disabled="true"]{cursor:not-allowed}',
  '.cogx-hover:active:not(:disabled):not([aria-disabled="true"]){transform:translate(0,0) scale(calc(var(--cogx-hover-scale) - .02));opacity:.84}',
  ".cogx-hover--subtle{--cogx-hover-scale:1.015;--cogx-hover-opacity:.92;--cogx-hover-shadow:0 1px 3px rgba(0,0,0,.14)}",
  // 统一定位高亮圈：Rust 定位目标后由 JS 挂到目标元素，悬停即消失；用 outline 画圈，避免被卡片的阴影工具类覆盖。
  ".cogx-highlight{--cogx-highlight-color:var(--ring,#7d8185);outline:2px solid var(--cogx-highlight-color);outline-offset:2px;transition:outline-color 160ms ease}",
  ".cogx-highlight:hover{outline-color:transparent}",
].join("");

/// 非颜色变量声明，顺序与主题规范一致。
export const BASE_NON_COLOR_TOKENS = [
  ["radius", "0.625rem"],
  ["radius-sm", "calc(var(--radius) * 0.6)"],
  ["radius-md", "calc(var(--radius) * 0.8)"],
  ["radius-lg", "var(--radius)"],
  ["radius-xl", "calc(var(--radius) * 1.4)"],
  ["radius-2xl", "calc(var(--radius) * 1.8)"],
  ["radius-3xl", "calc(var(--radius) * 2.2)"],
  ["radius-4xl", "calc(var(--radius) * 2.6)"],
  [
    "font-sans",
    '"Inter Variable", "Inter", "Microsoft YaHei", "PingFang SC", system-ui, sans-serif',
  ],
  ["font-mono", '"JetBrains Mono", "Cascadia Code", "Consolas", monospace'],
  ["font-weight-normal", "400"],
  ["font-weight-medium", "500"],
  ["font-weight-semibold", "600"],
  ["font-size-xs", "0.75rem"],
  ["line-height-xs", "1rem"],
  ["font-size-sm", "0.875rem"],
  ["line-height-sm", "1.25rem"],
  ["font-size-base", "1rem"],
  ["line-height-base", "1.5rem"],
  ["font-size-lg", "1.125rem"],
  ["line-height-lg", "1.75rem"],
  ["font-size-xl", "1.25rem"],
  ["line-height-xl", "1.75rem"],
  ["font-size-2xl", "1.5rem"],
  ["line-height-2xl", "2rem"],
  ["spacing-2xs", "0.125rem"],
  ["spacing-xs", "0.25rem"],
  ["spacing-sm", "0.5rem"],
  ["spacing-md", "0.75rem"],
  ["spacing-lg", "1rem"],
  ["spacing-xl", "1.5rem"],
  ["spacing-2xl", "2rem"],
  ["spacing-3xl", "3rem"],
  ["spacing-4xl", "4rem"],
  // 宿主窗口外壳与自绘标题栏令牌：默认跟随主题颜色变量，后续毛玻璃主题可单独覆盖。
  ["cogx-window-background", "var(--background)"],
  ["cogx-window-border", "color-mix(in srgb, var(--foreground) 20%, var(--background))"],
  [
    "cogx-window-gradient",
    "linear-gradient(180deg, color-mix(in srgb, var(--primary) 6%, transparent), transparent 42%)",
  ],
  [
    "cogx-titlebar-gradient",
    "linear-gradient(180deg, color-mix(in srgb, var(--primary) 7%, transparent), transparent)",
  ],
  [
    "cogx-surface-texture",
    "radial-gradient(circle at 1px 1px, color-mix(in srgb, var(--foreground) 5%, transparent) 1px, transparent 0)",
  ],
  ["cogx-titlebar-background", "var(--background)"],
  ["cogx-titlebar-foreground", "var(--foreground)"],
  ["cogx-titlebar-border", "var(--border)"],
  ["cogx-titlebar-height", "2.25rem"],
];
