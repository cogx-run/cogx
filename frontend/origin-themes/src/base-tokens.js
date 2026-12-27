// 默认基调里的非颜色视觉变量：与《3.主题规范》保持逐项一致，主题只覆盖颜色与 color-scheme。

/// 跨平台基础 reset：统一各平台（macOS / Windows / Linux / Android / iOS）的盒模型、表单、边框、选区与滚动条；
/// 只抹平系统默认差异，具体视觉交给 UI / 插件 / 主题样式覆盖。
export const BASE_RESET_CSS = [
  "*,*::before,*::after{box-sizing:border-box}",
  "html{-webkit-text-size-adjust:100%;text-size-adjust:100%;-webkit-tap-highlight-color:transparent;text-rendering:optimizeLegibility;-webkit-font-smoothing:antialiased;-moz-osx-font-smoothing:grayscale}",
  "body{margin:0}",
  // 表单控件跨平台归一：清掉系统默认边距、边框、圆角与外观，由组件/插件样式接管。
  "button,input,select,textarea{font:inherit;color:inherit;margin:0;padding:0;border:0;border-radius:0;background:transparent;appearance:none;-webkit-appearance:none}",
  "button{cursor:pointer}",
  "button:disabled{cursor:not-allowed}",
  "input::placeholder,textarea::placeholder{color:inherit;opacity:.55}",
  "select{background-image:none}",
  "textarea{resize:vertical}",
  "fieldset{margin:0;padding:0;border:0}",
  "legend{padding:0}",
  "table{border-collapse:collapse;border-spacing:0}",
  "[hidden]{display:none!important}",
  // 桌面应用默认文字与图片不可选中；需要复制的内容显式加 .cogx-selectable，输入与可编辑区域保持可选。
  "html,body{user-select:none;-webkit-user-select:none}",
  "img{-webkit-user-drag:none;user-select:none;-webkit-user-select:none}",
  '.cogx-selectable,input,textarea,[contenteditable="true"],[contenteditable=""]{user-select:text;-webkit-user-select:text}',
  "::selection{background:var(--primary);color:var(--primary-foreground)}",
  // 统一 macOS 风格滚动条：轨道不可见，滑块是一块半透明小玻璃；四周留 3px 透明边，
  // hover 只在固定轨道内变宽（10px 占位不变），不改变颜色、不挤压内容。
  "::-webkit-scrollbar{width:10px;height:10px;background:transparent}",
  "::-webkit-scrollbar-track{background:transparent}",
  "::-webkit-scrollbar-thumb{min-width:32px;min-height:32px;background-color:color-mix(in srgb,var(--foreground) 28%,transparent);background-image:linear-gradient(180deg,rgba(255,255,255,.32),rgba(255,255,255,0) 58%);border-radius:9999px;border:3px solid transparent;background-clip:content-box;cursor:pointer;-webkit-backdrop-filter:blur(10px) saturate(1.25);backdrop-filter:blur(10px) saturate(1.25);transition:border-width 140ms ease,opacity 140ms ease}",
  "::-webkit-scrollbar-thumb:hover{border-width:2px}",
  "::-webkit-scrollbar-thumb:active{border-width:2px;opacity:.9}",
  "::-webkit-scrollbar-corner{background:transparent}",
  "::-webkit-scrollbar-button{display:none;width:0;height:0}",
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
