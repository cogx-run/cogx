// 注入管理器测试辅助：假 DOM、Blob URL 模拟、推送帧构造与样式表回退开关。

import type { PushFrame } from "@cogx/shared/types/PushFrame";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

export interface FakeParentNode {
  children: FakeElement[];
}

export class FakeShadowRoot implements FakeParentNode {
  children: FakeElement[] = [];
  adoptedStyleSheets: unknown[] = [];
  innerHTML = "";

  appendChild(child: FakeElement): FakeElement {
    if (child.parent !== null) {
      child.remove();
    }
    child.parent = this;
    this.children.push(child);
    return child;
  }
}

export class FakeElement implements FakeParentNode {
  tagName: string;
  attributes = new Map<string, string>();
  children: FakeElement[] = [];
  parent: FakeParentNode | null = null;
  textContent = "";
  innerHTML = "";
  shadowRoot: FakeShadowRoot | null = null;
  owner: FakeDocument;

  constructor(tagName: string, owner: FakeDocument) {
    this.tagName = tagName;
    this.owner = owner;
  }

  setAttribute(name: string, value: string): void {
    this.attributes.set(name, value);
  }

  getAttribute(name: string): string | null {
    return this.attributes.get(name) ?? null;
  }

  hasAttribute(name: string): boolean {
    return this.attributes.has(name);
  }

  attachShadow(options: { mode: string }): FakeShadowRoot {
    if (this.shadowRoot !== null) {
      throw new Error("shadow root already attached");
    }
    if (options.mode !== "open" && options.mode !== "closed") {
      throw new Error("invalid shadow mode");
    }
    this.shadowRoot = new FakeShadowRoot();
    return this.shadowRoot;
  }

  appendChild(child: FakeElement): FakeElement {
    if (child.parent !== null) {
      child.remove();
    }
    child.parent = this;
    this.children.push(child);
    if (child.tagName === "script") {
      this.owner.recordScript(child.textContent);
    }
    return child;
  }

  remove(): void {
    if (this.parent === null) {
      return;
    }
    const index = this.parent.children.indexOf(this);
    if (index !== -1) {
      this.parent.children.splice(index, 1);
    }
    this.parent = null;
  }

  find(predicate: (element: FakeElement) => boolean): FakeElement | null {
    if (predicate(this)) {
      return this;
    }
    for (const child of this.children) {
      const found = child.find(predicate);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }
}

export class FakeDocument {
  body: FakeElement | null;
  readyState = "complete";
  adoptedStyleSheets: unknown[] | undefined = [];
  scripts: string[] = [];
  scriptExecutor: ((source: string) => void) | null = null;
  private listeners = new Map<string, Array<() => void>>();

  constructor(withBody: boolean) {
    this.body = withBody ? new FakeElement("body", this) : null;
  }

  createElement(tagName: string): FakeElement {
    return new FakeElement(tagName, this);
  }

  querySelector(selector: string): FakeElement | null {
    if (selector !== "[data-cogx-inject-root]") {
      return null;
    }
    if (this.body === null) {
      return null;
    }
    return this.body.find((element) => element.hasAttribute("data-cogx-inject-root"));
  }

  addEventListener(type: string, listener: () => void): void {
    const list = this.listeners.get(type) ?? [];
    list.push(listener);
    this.listeners.set(type, list);
  }

  removeEventListener(type: string, listener: () => void): void {
    const list = this.listeners.get(type);
    if (list === undefined) {
      return;
    }
    const index = list.indexOf(listener);
    if (index !== -1) {
      list.splice(index, 1);
    }
  }

  dispatch(type: string): void {
    const list = this.listeners.get(type) ?? [];
    this.listeners.set(type, []);
    for (const listener of list) {
      listener();
    }
  }

  recordScript(source: string): void {
    this.scripts.push(source);
    if (this.scriptExecutor !== null) {
      this.scriptExecutor(source);
    }
  }

  rootHost(id: string): FakeElement | null {
    const root = this.querySelector("[data-cogx-inject-root]");
    if (root === null) {
      return null;
    }
    return root.find((element) => element.getAttribute("data-cogx-inject") === id);
  }
}

export interface FakeUrlApi {
  createObjectURL(blob: Blob): string;
  revokeObjectURL(url: string): void;
}

export function createFakeUrlApi(): { urlApi: FakeUrlApi; created: string[]; revoked: string[] } {
  const created: string[] = [];
  const revoked: string[] = [];
  let counter = 0;
  const urlApi: FakeUrlApi = {
    createObjectURL: () => {
      counter += 1;
      const url = `blob:mock/${counter}`;
      created.push(url);
      return url;
    },
    revokeObjectURL: (url: string) => {
      revoked.push(url);
    },
  };
  return { urlApi, created, revoked };
}

// 构造 UTF-8 文件载荷，供推送帧使用。
export function bytesOf(text: string): ArrayBuffer {
  return new TextEncoder().encode(text).buffer as ArrayBuffer;
}

// 构造注入推送帧与载荷。
export function injectPush(
  data: Record<string, JsonValue>,
  payload: ArrayBuffer | null,
): {
  frame: PushFrame;
  payload: ArrayBuffer | null;
} {
  const frame = {
    event: "_cogx_inject",
    sender: "CogX",
    data,
    binary: payload !== null,
  } as unknown as PushFrame;
  return { frame, payload };
}

// 推送 begin、文件列表与 commit。
export function pushPackage(
  manager: { handlePush(frame: PushFrame, payload: ArrayBuffer | null): void },
  id: string,
  files: Array<{ data: Record<string, JsonValue>; payload: ArrayBuffer | null }>,
  shadow = false,
): void {
  const beginData: Record<string, JsonValue> = shadow
    ? { action: "begin", id, shadow: true }
    : { action: "begin", id };
  const begin = injectPush(beginData, null);
  manager.handlePush(begin.frame, begin.payload);
  for (const file of files) {
    const push = injectPush(file.data, file.payload);
    manager.handlePush(push.frame, push.payload);
  }
  const commit = injectPush({ action: "commit", id }, null);
  manager.handlePush(commit.frame, commit.payload);
}

export class FakeStyleSheet {
  cssText = "";

  replaceSync(css: string): void {
    this.cssText = css;
  }
}

const originalStyleSheet = Object.getOwnPropertyDescriptor(globalThis, "CSSStyleSheet");

// 在当前测试中启用假 CSSStyleSheet 构造器，验证 adoptedStyleSheets 路径。
export function installFakeStyleSheet(): void {
  Object.defineProperty(globalThis, "CSSStyleSheet", {
    value: FakeStyleSheet,
    configurable: true,
    writable: true,
  });
}

// 每个用例结束后恢复原生 CSSStyleSheet 状态。
export function restoreStyleSheet(): void {
  if (originalStyleSheet === undefined) {
    Reflect.deleteProperty(globalThis, "CSSStyleSheet");
  } else {
    Object.defineProperty(globalThis, "CSSStyleSheet", originalStyleSheet);
  }
}
