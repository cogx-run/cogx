// 运行时胶水层入口 A：普通插件同源 fetch 通道。
// 编译产物为 plugin-runtime.min.js，由 Rust 微内核通过 include_str! 内嵌到二进制。
// 此文件负责在插件页面注入 window.cogx 并挂接内部事件分发器。

console.info("[cogx] runtime bootstrap ready");

export {};
