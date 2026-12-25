// 用户配置状态：初值来自引导数据，宿主推送内部快照后整体替换为新的只读对象。

import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";

/// 只读配置状态：属性直读返回当前冻结配置对象。
export interface ConfigState {
  get(): Record<string, JsonValue>;
  applyPush(data: JsonValue): void;
}

// 把配置对象复制并冻结；非对象返回 null 由调用方忽略。
function freezeConfigRecord(value: unknown): Record<string, JsonValue> | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return null;
  }
  const copy: Record<string, JsonValue> = {};
  for (const [key, item] of Object.entries(value as Record<string, JsonValue>)) {
    copy[key] = item;
  }
  return Object.freeze(copy);
}

// 创建配置状态容器：初值来自引导数据，推送时只接受 `_cogx_config` 里的 config 对象。
export function createConfigState(initial: Record<string, JsonValue>): ConfigState {
  let current = freezeConfigRecord(initial) ?? Object.freeze({});
  return {
    get(): Record<string, JsonValue> {
      return current;
    },
    applyPush(data: JsonValue): void {
      if (typeof data !== "object" || data === null || Array.isArray(data)) {
        return;
      }
      const next = freezeConfigRecord((data as Record<string, unknown>)["config"]);
      if (next !== null) {
        current = next;
      }
    },
  };
}
