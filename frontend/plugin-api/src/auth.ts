// 插件授权状态：把引导数据与推送里的 AuthRecord 映射为对外 camelCase 只读快照。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { CogxAuth } from "@src/public-types";

export type { CogxAuth };

// 判断值是否为普通对象。
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 判断值是否为字符串数组。
function isStringArray(value: unknown): value is string[] {
  if (!Array.isArray(value)) {
    return false;
  }
  for (const item of value) {
    if (typeof item !== "string") {
      return false;
    }
  }
  return true;
}

// 校验宿主推送或引导数据里的授权结构；格式不符时由调用方忽略本次更新。
export function isAuthRecord(value: unknown): value is AuthRecord {
  if (!isRecord(value)) {
    return false;
  }
  if (!isStringArray(value["network"])) {
    return false;
  }
  const workspace = value["workspace"];
  if (
    !isRecord(workspace) ||
    !isStringArray(workspace["read"]) ||
    !isStringArray(workspace["write"])
  ) {
    return false;
  }
  const csp = value["csp"];
  if (!isRecord(csp) || typeof csp["static"] !== "boolean") {
    return false;
  }
  return typeof value["quota_mb"] === "number";
}

// 把授权记录映射为只读公开快照。
export function toCogxAuth(record: AuthRecord): CogxAuth {
  return Object.freeze({
    network: Object.freeze([...record.network]),
    workspace: Object.freeze({
      read: Object.freeze([...record.workspace.read]),
      write: Object.freeze([...record.workspace.write]),
    }),
    csp: Object.freeze({ static: record.csp.static }),
    quotaMb: record.quota_mb,
  });
}

/// 授权状态容器：随 `instance-change` 推送替换最新快照。
export interface AuthState {
  get(): CogxAuth;
  applyPush(value: unknown): void;
}

// 创建授权状态；初值来自引导数据里的授权快照。
export function createAuthState(initial: AuthRecord): AuthState {
  let current = toCogxAuth(initial);
  return {
    get(): CogxAuth {
      return current;
    },
    applyPush(value: unknown): void {
      if (isAuthRecord(value)) {
        current = toCogxAuth(value);
      }
    },
  };
}

// 解析推送载荷里的 changes 数组，返回变更字段名列表。
export function parseInstanceChanges(data: JsonValue): string[] {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return [];
  }
  const raw = (data as Record<string, unknown>)["changes"];
  if (!Array.isArray(raw)) {
    return [];
  }
  const changes: string[] = [];
  for (const item of raw) {
    if (typeof item === "string") {
      changes.push(item);
    }
  }
  return changes;
}
