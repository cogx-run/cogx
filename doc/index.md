## 版本

rustc 1.100

Tauri v2.12.x

Vue 3.5.x ， TypeScript, Tailwind CSS 4

- **无 Router**：Vite MPA（单窗口单 HTML），由系统 API 调度开闭。
- **无 Pinia**：所有跨窗口业务状态唯一归属 Rust 后端。
- **单窗口内存**：单窗口内局部共享统一使用平铺的 `ref()` 单例，禁止在前端自建复杂 Store。

核心哲学：**实用优先、直白平铺、一眼看懂归属、零心智负担**。严禁过度设计与无意义抽象。

## 设备兼容性

设备兼容性详见 ： <https://github.com/tauri-apps/tauri#platforms>
