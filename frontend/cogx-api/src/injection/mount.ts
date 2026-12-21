// 注入包挂载与卸载：管理根容器、样式作用域、模板与脚本执行顺序。

import { buildHostScriptWrapper, isThenable, waitOutcome } from "@src/injection/helpers";
import { HOST_ATTRIBUTE, ROOT_ATTRIBUTE, ROOT_SELECTOR } from "@src/injection/types";
import type {
  MountEnvironment,
  MountedPackage,
  MountedStyle,
  PreparedPackage,
  ScriptOutcome,
  StyleScope,
  UrlApi,
} from "@src/injection/types";

// 等待 document.body 可用；body 已存在时立即返回。
export function waitForBody(doc: Document | null): Promise<void> {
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
function ensureRoot(doc: Document): HTMLElement {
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
function appendInlineScript(doc: Document, host: HTMLElement, source: string): void {
  const script = doc.createElement("script");
  script.textContent = source;
  host.appendChild(script);
  script.remove();
}

// 优先构造样式表，不支持时退回 style 元素；卸载时按记录从对应作用域撤销。
function applyStyle(
  doc: Document,
  scope: StyleScope,
  elementParent: HTMLElement | ShadowRoot,
  css: string,
): MountedStyle {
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
async function runPageScript(
  env: MountEnvironment,
  host: HTMLElement,
  source: string,
): Promise<void> {
  if (env.nativeEval !== null) {
    try {
      await env.nativeEval(source);
    } catch (error) {
      console.error("[cogx] inject page script failed", error);
    }
    return;
  }
  if (env.doc === null) {
    console.error("[cogx] inject page script failed", new Error("document is unavailable"));
    return;
  }
  try {
    appendInlineScript(env.doc, host, source);
  } catch (error) {
    console.error("[cogx] inject page script failed", error);
  }
}

// 宿主脚本：包装后传入上下文，等待返回值并收集清理回调。
async function runHostScript(
  env: MountEnvironment,
  host: HTMLElement,
  mountRoot: HTMLElement | ShadowRoot,
  id: string,
  assets: Record<string, string>,
  source: string,
  cleanups: Array<() => unknown>,
): Promise<void> {
  const holderKey = env.nextHolderKey();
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
  env.globalObject[holderKey] = holder;
  const wrapped = buildHostScriptWrapper(holderKey, source);
  try {
    if (env.nativeEval !== null) {
      try {
        await env.nativeEval(wrapped);
      } catch (error) {
        console.error(`[cogx] inject script "${id}" could not run`, error);
        return;
      }
    } else {
      if (env.doc === null) {
        console.error(
          `[cogx] inject script "${id}" could not run`,
          new Error("document is unavailable"),
        );
        return;
      }
      try {
        appendInlineScript(env.doc, host, wrapped);
      } catch (error) {
        console.error(`[cogx] inject script "${id}" could not run`, error);
        return;
      }
    }
    const outcome = await waitOutcome(outcomePromise, env.scriptTimeoutMs);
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
    delete env.globalObject[holderKey];
  }
}

// 清理已挂载实例：倒序执行 JS 清理回调、撤销样式、移除宿主节点并回收 Blob URL。
export async function teardown(active: MountedPackage, urlApi: UrlApi | null): Promise<void> {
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
export async function mountPackage(
  env: MountEnvironment,
  prepared: PreparedPackage,
): Promise<MountedPackage> {
  if (env.doc === null) {
    throw new Error("document is unavailable");
  }
  const doc = env.doc;
  const root = ensureRoot(doc);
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
      active.styles.push(applyStyle(doc, styleScope, styleParent, css));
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
        await runPageScript(env, host, script.source);
      } else {
        await runHostScript(
          env,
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
    await teardown(active, env.urlApi);
    throw error;
  }
}
