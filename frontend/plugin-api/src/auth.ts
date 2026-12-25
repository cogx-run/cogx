// 插件授权状态：把引导数据/推送里的 AuthRecord 归一化为对外 camelCase 只读快照。

import type { AuthRecord } from "@cogx/shared/types/AuthRecord";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import type { CogxAuth } from "@src/public-types";

export type { CogxAuth };

// 判断值是否为普通对象。
function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// 只保留字符串数组，忽略非字符串项。
function toStringArray(value: unknown): string[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const result: string[] = [];
  for (const item of value) {
    if (typeof item === "string") {
      result.push(item);
    }
  }
  return result;
}

// 归一化任意输入为合法 AuthRecord；缺失或异常字段回落默认未授权与 1024 MB 配额。
export function normalizeAuthRecord(value: unknown): AuthRecord {
  const record = isRecord(value) ? value : {};
  const workspace = isRecord(record["workspace"]) ? record["workspace"] : {};
  const csp = isRecord(record["csp"]) ? record["csp"] : {};
  const quota = record["quota_mb"];
  return {
    network: toStringArray(record["network"]),
    workspace: {
      read: toStringArray(workspace["read"]),
      write: toStringArray(workspace["write"]),
    },
    csp: { static: csp["static"] === true },
    quota_mb: typeof quota === "number" && Number.isFinite(quota) ? quota : 1024,
  };
}

// 把规范化授权记录映射为只读公开快照。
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
      current = toCogxAuth(normalizeAuthRecord(value));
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
