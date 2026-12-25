// 用户配置状态：初值来自引导数据，宿主推送内部快照后整体替换为新的只读对象。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 只读配置状态：属性直读返回当前冻结配置对象。
export interface ConfigState {
  get(): Record<string, JsonValue>;
  applyPush(data: JsonValue): void;
}

// 把任意值归一化为冻结的 JSON 键值对象；非对象回落空对象。
export function normalizeConfigRecord(value: unknown): Record<string, JsonValue> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return Object.freeze({});
  }
  const copy: Record<string, JsonValue> = {};
  for (const [key, item] of Object.entries(value as Record<string, JsonValue>)) {
    copy[key] = item;
  }
  return Object.freeze(copy);
}

// 创建配置状态容器：只接受宿主内部 `_cogx_config` 推送里的 config 对象。
export function createConfigState(initial: Record<string, JsonValue>): ConfigState {
  let current = normalizeConfigRecord(initial);
  return {
    get(): Record<string, JsonValue> {
      return current;
    },
    applyPush(data: JsonValue): void {
      if (typeof data !== "object" || data === null || Array.isArray(data)) {
        return;
      }
      const value = (data as Record<string, unknown>)["config"];
      if (typeof value === "object" && value !== null && !Array.isArray(value)) {
        current = normalizeConfigRecord(value);
      }
    },
  };
}
