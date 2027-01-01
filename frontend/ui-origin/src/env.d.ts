// 宿主界面环境声明：vite.config.ts 通过 define 注入的构建期常量。

/// <reference types="vite/client" />

// 应用版本号：由根 package.json 同步并在 Vite 构建时注入。
declare const __COGX_VERSION__: string;
