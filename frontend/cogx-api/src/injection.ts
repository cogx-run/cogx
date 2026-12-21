// 注入模块入口：对外只导出注入管理器与共享类型，内部实现按职责拆在 injection/ 子目录。

export { buildHostScriptWrapper } from "@src/injection/helpers";
export { createInjectionManager } from "@src/injection/manager";
export type { InjectionManager, InjectionManagerOptions } from "@src/injection/types";
