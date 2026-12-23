// 注入管理器共享类型与常量：注入包暂存、组装、挂载与清理所需的数据形状。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { PluginTransport } from "@src/transport/types";

export const ASSET_PLACEHOLDER_PATTERN = /cogx-asset:\/\/([^\s"'<>)]+)/g;
export const ROOT_ATTRIBUTE = "data-cogx-inject-root";
export const HOST_ATTRIBUTE = "data-cogx-inject";
export const ROOT_SELECTOR = `[${ROOT_ATTRIBUTE}]`;
export const DEFAULT_SCRIPT_TIMEOUT_MS = 5000;

/// 注入管理器：按推送到达顺序串行处理，并提供刷新等待入口。
export interface InjectionManager {
  /// 接收一帧 `_cogx_inject` 推送并入队串行处理。
  handlePush(frame: PushFrame, payload: ArrayBuffer | null): void;
  /// 等待当前队列中的推送全部处理完成。
  flush(): Promise<void>;
}

/// 注入管理器选项；DOM、window、全局对象与 URL API 均可注入，便于单测。
export interface InjectionManagerOptions {
  /// 传输层能力集合；Weblet 提供原生求值，用于执行页面脚本。
  transport: Pick<PluginTransport, "nativeEval">;
  /// 文档对象；缺省使用全局 document。
  document?: Document;
  /// 脚本执行时访问的全局对象；缺省使用 globalThis。
  globalObject?: Record<string, unknown>;
  /// Blob URL 创建与回收 API；缺省使用全局 URL。
  urlApi?: Pick<typeof URL, "createObjectURL" | "revokeObjectURL">;
  /// 等待脚本执行完成的最长时间；缺省 5 秒。
  scriptTimeoutMs?: number;
}

export type InjectRole = "template" | "style" | "script" | "asset";
export type ScriptMode = "host" | "page";

/// Blob URL 能力集合。
export type UrlApi = Pick<typeof URL, "createObjectURL" | "revokeObjectURL">;

/// 暂存中的单个注入文件：保留原始字节与帧头排序信息。
export interface IncomingFile {
  /// 包内相对路径。
  path: string;
  /// 文件 MIME 类型。
  mediaType: string;
  /// 文件角色。
  role: InjectRole;
  /// 脚本执行模式。
  scriptMode: ScriptMode;
  /// 包内顺序。
  order: number;
  /// 原始文件字节。
  bytes: Uint8Array;
}

/// 正在接收的注入包：commit 前所有文件暂存在这里。
export interface StagedPackage {
  /// 已收到的文件列表。
  files: IncomingFile[];
  /// 是否声明启用 Shadow DOM。
  shadow: boolean;
}

/// 可执行的注入脚本：源码与执行模式。
export interface PreparedScript {
  /// 脚本源码。
  source: string;
  /// 执行模式。
  mode: ScriptMode;
}

/// 组装完成、等待挂载的注入包；静态资源已转换为 Blob URL。
export interface PreparedPackage {
  /// 注入项标识。
  id: string;
  /// 是否挂载到 ShadowRoot。
  shadow: boolean;
  /// 资源路径到 Blob URL 的映射。
  assets: Record<string, string>;
  /// 按顺序排列的样式文本。
  styleTexts: string[];
  /// 模板 HTML 文本。
  templateText: string;
  /// 按顺序排列的脚本。
  scripts: PreparedScript[];
  /// 需要回收的 Blob URL 列表。
  blobUrls: string[];
}

/// 样式作用域：普通注入在文档级，Shadow 注入在对应 ShadowRoot 内。
export type StyleScope = Document | ShadowRoot;

/// 已挂载的样式记录：用于卸载时移除构造样式表或 `<style>` 元素。
export interface MountedStyle {
  /// 通过 adoptedStyleSheets 挂载的样式表，未使用构造样式表时为 null。
  sheet: CSSStyleSheet | null;
  /// 回退 `<style>` 元素，未回退时为 null。
  element: HTMLStyleElement | null;
  /// 样式所在作用域。
  scope: StyleScope;
}

/// 已挂载的注入包：保存宿主节点、清理函数与资源句柄。
export interface MountedPackage {
  /// 注入项标识。
  id: string;
  /// 注入项宿主节点。
  host: HTMLElement;
  /// 脚本注册的清理函数，卸载时倒序执行。
  cleanups: Array<() => unknown>;
  /// 已挂载样式列表。
  styles: MountedStyle[];
  /// 已创建的 Blob URL 列表。
  blobUrls: string[];
}

/// 脚本执行结果：返回函数、Promise 或抛出的错误。
export interface ScriptOutcome {
  /// 脚本返回的函数或 Promise 结果。
  result: unknown;
  /// 执行失败时的错误。
  error: unknown;
}

/// 尚未处理的推送帧。
export interface PendingPush {
  /// 推送帧头。
  frame: PushFrame;
  /// 推送载荷。
  payload: ArrayBuffer | null;
}

/// 挂载期环境：DOM、脚本求值、全局对象与超时配置。
export interface MountEnvironment {
  /// 文档对象；不可用时为 null。
  doc: Document | null;
  /// 宿主脚本共享的全局对象。
  globalObject: Record<string, unknown>;
  /// Weblet 原生脚本求值；一般插件为 null，改用内联 script。
  nativeEval: ((source: string) => Promise<void>) | null;
  /// 等待宿主脚本回报的最长时间（毫秒）。
  scriptTimeoutMs: number;
  /// Blob URL 能力；不可用时为 null。
  urlApi: UrlApi | null;
  /// 生成宿主脚本临时全局键，保证同页多次注入互不覆盖。
  nextHolderKey: () => string;
}
