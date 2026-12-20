// 页面注入管理器：消费宿主经双向通信线路推送的 `_cogx_inject` 帧，暂存、组装、挂载、替换与撤销注入项。
// 注入帧不逐帧携带令牌，信任来自已认证的页面连接；仅内部使用，不向插件暴露，由 app.ts 挂到推送分发链上。

import type { PushFrame } from "@shared/types/PushFrame";
import type { PluginTransport } from "@src/transport/types";

const ASSET_PLACEHOLDER_PATTERN = /cogx-asset:\/\/([^\s"'<>)]+)/g;
const ROOT_ATTRIBUTE = "data-cogx-inject-root";
const HOST_ATTRIBUTE = "data-cogx-inject";
const ROOT_SELECTOR = `[${ROOT_ATTRIBUTE}]`;
const DEFAULT_SCRIPT_TIMEOUT_MS = 5000;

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

type InjectRole = "template" | "style" | "script" | "asset";
type ScriptMode = "host" | "page";

/// 暂存中的单个注入文件：保留原始字节与帧头排序信息。
interface IncomingFile {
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
interface StagedPackage {
  /// 已收到的文件列表。
  files: IncomingFile[];
  /// 是否声明启用 Shadow DOM。
  shadow: boolean;
}

/// 可执行的注入脚本：源码与执行模式。
interface PreparedScript {
  /// 脚本源码。
  source: string;
  /// 执行模式。
  mode: ScriptMode;
}

/// 组装完成、等待挂载的注入包；静态资源已转换为 Blob URL。
interface PreparedPackage {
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
type StyleScope = Document | ShadowRoot;

/// 已挂载的样式记录：用于卸载时移除构造样式表或 `<style>` 元素。
interface MountedStyle {
  /// 通过 adoptedStyleSheets 挂载的样式表，未使用构造样式表时为 null。
  sheet: CSSStyleSheet | null;
  /// 回退 `<style>` 元素，未回退时为 null。
  element: HTMLStyleElement | null;
  /// 样式所在作用域。
  scope: StyleScope;
}

/// 已挂载的注入包：保存宿主节点、清理函数与资源句柄。
interface MountedPackage {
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
interface ScriptOutcome {
  /// 脚本返回的函数或 Promise 结果。
  result: unknown;
  /// 执行失败时的错误。
  error: unknown;
}

/// 尚未处理的推送帧。
interface PendingPush {
  /// 推送帧头。
  frame: PushFrame;
  /// 推送载荷。
  payload: ArrayBuffer | null;
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function isRole(value: unknown): value is InjectRole {
  return value === "template" || value === "style" || value === "script" || value === "asset";
}

function isThenable(value: unknown): value is PromiseLike<unknown> {
  if (typeof value !== "object" && typeof value !== "function") {
    return false;
  }
  if (value === null) {
    return false;
  }
  return typeof (value as { then?: unknown }).then === "function";
}

// 解码 UTF-8 文本；Style、模板与脚本的字节统一按 UTF-8 读取。
function decodeText(bytes: Uint8Array): string {
  return new TextDecoder().decode(bytes);
}

// 复制成独立 ArrayBuffer，避免 Blob 持有外部可变视图。
function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer as ArrayBuffer;
}

/// 把临时 holder 与源码包装成宿主脚本：调用后把返回值或异常回报给注入管理器。
export function buildHostScriptWrapper(holderKey: string, source: string): string {
  const key = JSON.stringify(holderKey);
  return `(function(){var h=globalThis[${key}];if(!h){return;}try{var r=(function(ctx){${source}\n})(h.ctx);h.done(r,null);}catch(e){h.done(null,e);}})();`;
}

// 等待 Promise 或超时；超时返回 null，由调用方记录警告并继续。
function waitOutcome(
  promise: Promise<ScriptOutcome>,
  timeoutMs: number,
): Promise<ScriptOutcome | null> {
  if (timeoutMs <= 0) {
    return promise;
  }
  return new Promise<ScriptOutcome | null>((resolve) => {
    let settled = false;
    const timer = setTimeout(() => {
      if (settled) {
        return;
      }
      settled = true;
      resolve(null);
    }, timeoutMs);
    promise.then((value) => {
      if (settled) {
        return;
      }
      settled = true;
      clearTimeout(timer);
      resolve(value);
    });
  });
}

// 把 CSS 文本与模板里的 `cogx-asset://<path>` 占位替换为 Blob URL。
function replacePlaceholders(text: string, assets: Record<string, string>): string {
  return text.replace(ASSET_PLACEHOLDER_PATTERN, (match: string, rawPath: string) => {
    const url = assets[rawPath];
    if (url === undefined) {
      return match;
    }
    return url;
  });
}

/// 创建注入管理器；未传环境时使用浏览器默认全局对象。
export function createInjectionManager(options: InjectionManagerOptions): InjectionManager {
  const doc = options.document ?? (typeof document === "undefined" ? null : document);
  const urlApi = options.urlApi ?? (typeof URL === "undefined" ? null : URL);
  const globalObject = options.globalObject ?? (globalThis as unknown as Record<string, unknown>);
  const scriptTimeoutMs = options.scriptTimeoutMs ?? DEFAULT_SCRIPT_TIMEOUT_MS;
  const staging = new Map<string, StagedPackage>();
  const mounted = new Map<string, MountedPackage>();
  const queue: PendingPush[] = [];
  let processing: Promise<void> | null = null;
  let holderCounter = 0;

  // 等待 document.body 可用；body 已存在时立即返回。
  function waitForBody(): Promise<void> {
    if (doc === null) {
      return Promise.reject(new Error("document is unavailable"));
    }
    if (doc.body !== null) {
      return Promise.resolve();
    }
    return new Promise<void>((resolve, reject) => {
      let settled = false;
      const listener = (): void => {
        if (settled) {
          return;
        }
        settled = true;
        doc.removeEventListener("DOMContentLoaded", listener);
        if (doc.body === null) {
          reject(new Error("document body is unavailable"));
          return;
        }
        resolve();
      };
      doc.addEventListener("DOMContentLoaded", listener, { once: true });
      if (doc.readyState !== "loading" && doc.body !== null) {
        listener();
      }
    });
  }

  // 取或创建统一根容器，所有注入项宿主节点都挂在它下面。
  function ensureRoot(): HTMLElement {
    if (doc === null) {
      throw new Error("document is unavailable");
    }
    const existing = doc.querySelector(ROOT_SELECTOR);
    if (existing !== null) {
      return existing as HTMLElement;
    }
    const body = doc.body;
    if (body === null) {
      throw new Error("document body is unavailable");
    }
    const root = doc.createElement("div");
    root.setAttribute(ROOT_ATTRIBUTE, "");
    body.appendChild(root);
    return root;
  }

  // 用动态内联 script 执行源码；插入即同步执行，随后移除节点。
  function appendInlineScript(host: HTMLElement, source: string): void {
    if (doc === null) {
      throw new Error("document is unavailable");
    }
    const script = doc.createElement("script");
    script.textContent = source;
    host.appendChild(script);
    script.remove();
  }

  // 优先构造样式表，不支持时退回 style 元素；卸载时按记录从对应作用域撤销。
  function applyStyle(
    scope: StyleScope,
    elementParent: HTMLElement | ShadowRoot,
    css: string,
  ): MountedStyle {
    if (doc === null) {
      throw new Error("document is unavailable");
    }
    if (typeof CSSStyleSheet === "function" && "adoptedStyleSheets" in scope) {
      try {
        const sheet = new CSSStyleSheet();
        sheet.replaceSync(css);
        const current = Array.isArray(scope.adoptedStyleSheets) ? scope.adoptedStyleSheets : [];
        scope.adoptedStyleSheets = [...current, sheet];
        return { sheet, element: null, scope };
      } catch {
        // 构造样式表不可用时走 style 元素回退。
      }
    }
    const element = doc.createElement("style");
    element.textContent = css;
    elementParent.appendChild(element);
    return { sheet: null, element, scope };
  }

  // 页面脚本：Weblet 走 WebView 原生求值，一般插件走内联 script。
  async function runPageScript(host: HTMLElement, source: string): Promise<void> {
    const nativeEval = options.transport.nativeEval;
    if (typeof nativeEval === "function") {
      try {
        await nativeEval.call(options.transport, source);
      } catch (error) {
        console.error("[cogx] inject page script failed", error);
      }
      return;
    }
    try {
      appendInlineScript(host, source);
    } catch (error) {
      console.error("[cogx] inject page script failed", error);
    }
  }

  // 宿主脚本：包装后传入上下文，等待返回值并收集清理回调。
  async function runHostScript(
    host: HTMLElement,
    mountRoot: HTMLElement | ShadowRoot,
    id: string,
    assets: Record<string, string>,
    source: string,
    cleanups: Array<() => unknown>,
  ): Promise<void> {
    const holderKey = `__COGX_INJECT_CTX_${holderCounter}__`;
    holderCounter += 1;
    let resolveOutcome: ((outcome: ScriptOutcome) => void) | null = null;
    const outcomePromise = new Promise<ScriptOutcome>((resolve) => {
      resolveOutcome = resolve;
    });
    const context = {
      id,
      host,
      root: mountRoot,
      assets: Object.freeze({ ...assets }),
      onCleanup(callback: unknown): void {
        if (typeof callback === "function") {
          cleanups.push(callback as () => unknown);
        }
      },
    };
    const holder = {
      ctx: context,
      done: (result: unknown, error: unknown): void => {
        if (resolveOutcome !== null) {
          const resolve = resolveOutcome;
          resolveOutcome = null;
          resolve({ result, error });
        }
      },
    };
    globalObject[holderKey] = holder;
    const wrapped = buildHostScriptWrapper(holderKey, source);
    try {
      const nativeEval = options.transport.nativeEval;
      if (typeof nativeEval === "function") {
        try {
          await nativeEval.call(options.transport, wrapped);
        } catch (error) {
          console.error(`[cogx] inject script "${id}" could not run`, error);
          return;
        }
      } else {
        try {
          appendInlineScript(host, wrapped);
        } catch (error) {
          console.error(`[cogx] inject script "${id}" could not run`, error);
          return;
        }
      }
      const outcome = await waitOutcome(outcomePromise, scriptTimeoutMs);
      if (outcome === null) {
        console.warn(`[cogx] inject script "${id}" did not report completion`);
        return;
      }
      if (outcome.error !== null && outcome.error !== undefined) {
        console.error(`[cogx] inject script "${id}" failed`, outcome.error);
        return;
      }
      let result: unknown = outcome.result;
      if (isThenable(result)) {
        try {
          result = await result;
        } catch (error) {
          console.error(`[cogx] inject script "${id}" rejected`, error);
          return;
        }
      }
      if (typeof result === "function") {
        cleanups.push(() => (result as () => unknown)());
      }
    } finally {
      delete globalObject[holderKey];
    }
  }

  // 把文件列表准备成可挂载的包：建 Blob URL、改写占位、整理样式/模板/脚本。
  function preparePackage(id: string, shadow: boolean, files: IncomingFile[]): PreparedPackage {
    const assets: Record<string, string> = {};
    const blobUrls: string[] = [];
    try {
      for (const file of files) {
        if (file.role !== "asset") {
          continue;
        }
        if (urlApi === null) {
          throw new Error("URL.createObjectURL is unavailable");
        }
        const blob = new Blob([toArrayBuffer(file.bytes)], {
          type: file.mediaType === "" ? "application/octet-stream" : file.mediaType,
        });
        const url = urlApi.createObjectURL(blob);
        blobUrls.push(url);
        assets[file.path] = url;
      }
      const sorted = [...files].sort((left, right) => left.order - right.order);
      const styleTexts: string[] = [];
      let templateText = "";
      const scripts: PreparedScript[] = [];
      for (const file of sorted) {
        if (file.role === "style") {
          styleTexts.push(replacePlaceholders(decodeText(file.bytes), assets));
          continue;
        }
        if (file.role === "template") {
          templateText += replacePlaceholders(decodeText(file.bytes), assets);
          continue;
        }
        if (file.role === "script") {
          scripts.push({ source: decodeText(file.bytes), mode: file.scriptMode });
        }
      }
      return { id, shadow, assets, styleTexts, templateText, scripts, blobUrls };
    } catch (error) {
      if (urlApi !== null) {
        for (const url of blobUrls) {
          try {
            urlApi.revokeObjectURL(url);
          } catch {
            // 撤销失败不影响错误上抛。
          }
        }
      }
      throw error;
    }
  }

  // 清理已挂载实例：倒序执行 JS 清理回调、撤销样式、移除宿主节点并回收 Blob URL。
  async function teardown(active: MountedPackage): Promise<void> {
    for (let index = active.cleanups.length - 1; index >= 0; index -= 1) {
      try {
        await active.cleanups[index]();
      } catch (error) {
        console.error(`[cogx] inject cleanup "${active.id}" failed`, error);
      }
    }
    for (const style of active.styles) {
      if (style.sheet !== null && Array.isArray(style.scope.adoptedStyleSheets)) {
        try {
          style.scope.adoptedStyleSheets = style.scope.adoptedStyleSheets.filter(
            (item) => item !== style.sheet,
          );
        } catch {
          // 浏览器拒绝改写 adoptedStyleSheets 时忽略，宿主节点仍会移除。
        }
      }
      if (style.element !== null) {
        try {
          style.element.remove();
        } catch {
          // 节点已被移除时忽略。
        }
      }
    }
    try {
      active.host.remove();
    } catch {
      // 宿主节点已被移除时忽略。
    }
    if (urlApi !== null) {
      for (const url of active.blobUrls) {
        try {
          urlApi.revokeObjectURL(url);
        } catch {
          // 回收失败不影响卸载完成。
        }
      }
    }
  }

  // 挂载准备好的包：先样式、再模板、最后按顺序执行脚本；声明 shadow 时挂到 open ShadowRoot。
  async function mountPackage(prepared: PreparedPackage): Promise<MountedPackage> {
    if (doc === null) {
      throw new Error("document is unavailable");
    }
    const root = ensureRoot();
    const host = doc.createElement("div");
    host.setAttribute(HOST_ATTRIBUTE, prepared.id);
    root.appendChild(host);
    let shadowRoot: ShadowRoot | null = null;
    let mountRoot: HTMLElement | ShadowRoot = host;
    if (prepared.shadow) {
      shadowRoot = host.attachShadow({ mode: "open" });
      mountRoot = shadowRoot;
    }
    const active: MountedPackage = {
      id: prepared.id,
      host,
      cleanups: [],
      styles: [],
      blobUrls: prepared.blobUrls,
    };
    try {
      // 普通注入的样式挂在文档级；Shadow 注入挂在宿主节点的 ShadowRoot 上。
      const styleScope: StyleScope = shadowRoot ?? doc;
      const styleParent: HTMLElement | ShadowRoot = shadowRoot ?? host;
      for (const css of prepared.styleTexts) {
        active.styles.push(applyStyle(styleScope, styleParent, css));
      }
      if (prepared.templateText !== "") {
        if (shadowRoot !== null) {
          shadowRoot.innerHTML = prepared.templateText;
        } else {
          host.innerHTML = prepared.templateText;
        }
      }
      for (const script of prepared.scripts) {
        if (script.mode === "page") {
          await runPageScript(host, script.source);
        } else {
          await runHostScript(
            host,
            mountRoot,
            prepared.id,
            prepared.assets,
            script.source,
            active.cleanups,
          );
        }
      }
      return active;
    } catch (error) {
      await teardown(active);
      throw error;
    }
  }

  // 提交暂存包：先完成新包准备，再清理旧实例并挂载；准备失败保留旧实例。
  async function commitPackage(id: string): Promise<void> {
    const staged = staging.get(id);
    if (staged === undefined) {
      console.warn(`[cogx] inject commit without staged package: ${id}`);
      return;
    }
    staging.delete(id);
    let prepared: PreparedPackage;
    try {
      prepared = preparePackage(id, staged.shadow, staged.files);
    } catch (error) {
      console.error(`[cogx] inject package "${id}" prepare failed`, error);
      return;
    }
    const previous = mounted.get(id);
    if (previous !== undefined) {
      mounted.delete(id);
      await teardown(previous);
    }
    try {
      await waitForBody();
      const active = await mountPackage(prepared);
      mounted.set(id, active);
    } catch (error) {
      console.error(`[cogx] inject package "${id}" mount failed`, error);
      if (urlApi !== null) {
        for (const url of prepared.blobUrls) {
          try {
            urlApi.revokeObjectURL(url);
          } catch {
            // 回收失败不影响后续注入。
          }
        }
      }
    }
  }

  // 处理单条推送帧：begin/file/commit/unmount。
  async function processPush(frame: PushFrame, payload: ArrayBuffer | null): Promise<void> {
    if (!isRecord(frame.data)) {
      console.warn("[cogx] dropped inject frame with invalid data");
      return;
    }
    const data = frame.data;
    const action = data["action"];
    const id = data["id"];
    if (typeof action !== "string" || typeof id !== "string" || id === "") {
      console.warn("[cogx] dropped inject frame with invalid header");
      return;
    }
    if (action === "begin") {
      staging.set(id, { files: [], shadow: data["shadow"] === true });
      return;
    }
    if (action === "unmount") {
      staging.delete(id);
      const active = mounted.get(id);
      if (active !== undefined) {
        mounted.delete(id);
        await teardown(active);
      }
      return;
    }
    if (action === "file") {
      const stage = staging.get(id);
      if (stage === undefined) {
        console.warn(`[cogx] dropped inject file without begin: ${id}`);
        return;
      }
      const path = data["path"];
      const mediaType = data["media_type"];
      const role = data["role"];
      const rawOrder = data["order"];
      const rawMode = data["script_mode"];
      if (typeof path !== "string" || path === "" || !isRole(role)) {
        console.warn(`[cogx] dropped invalid inject file for ${id}`);
        return;
      }
      let scriptMode: ScriptMode = "host";
      if (rawMode === "host" || rawMode === "page") {
        scriptMode = rawMode;
      }
      const order = typeof rawOrder === "number" && Number.isFinite(rawOrder) ? rawOrder : 0;
      const bytes = payload === null ? new Uint8Array(0) : new Uint8Array(payload.slice(0));
      stage.files.push({
        path,
        mediaType: typeof mediaType === "string" ? mediaType : "",
        role,
        scriptMode,
        order,
        bytes,
      });
      return;
    }
    if (action === "commit") {
      await commitPackage(id);
      return;
    }
    console.warn(`[cogx] dropped unknown inject action: ${action}`);
  }

  async function drainQueue(): Promise<void> {
    while (queue.length > 0) {
      const next = queue.shift();
      if (next === undefined) {
        break;
      }
      try {
        await processPush(next.frame, next.payload);
      } catch (error) {
        console.error("[cogx] inject frame processing failed", error);
      }
    }
    processing = null;
  }

  function handlePush(frame: PushFrame, payload: ArrayBuffer | null): void {
    queue.push({ frame, payload });
    if (processing === null) {
      processing = drainQueue();
    }
  }

  function flush(): Promise<void> {
    if (processing === null) {
      return Promise.resolve();
    }
    return processing;
  }

  return { handlePush, flush };
}
