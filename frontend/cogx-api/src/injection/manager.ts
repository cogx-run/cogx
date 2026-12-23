// 注入管理器入口：串行消费 `_cogx_inject` 推送帧，维护暂存包与已挂载包的生命周期。

import { isRecord, isRole } from "@src/injection/helpers";
import { mountPackage, teardown, waitForBody } from "@src/injection/mount";
import { preparePackage } from "@src/injection/stage";
import { DEFAULT_SCRIPT_TIMEOUT_MS } from "@src/injection/types";
import type {
  InjectionManager,
  InjectionManagerOptions,
  MountEnvironment,
  MountedPackage,
  PendingPush,
  PreparedPackage,
  ScriptMode,
  StagedPackage,
} from "@src/injection/types";
import type { PushFrame } from "@cogx/shared/types/PushFrame";

/// 创建注入管理器；未传环境时使用浏览器默认全局对象。
export function createInjectionManager(options: InjectionManagerOptions): InjectionManager {
  const doc = options.document ?? (typeof document === "undefined" ? null : document);
  const urlApi = options.urlApi ?? (typeof URL === "undefined" ? null : URL);
  const globalObject = options.globalObject ?? (globalThis as unknown as Record<string, unknown>);
  const scriptTimeoutMs = options.scriptTimeoutMs ?? DEFAULT_SCRIPT_TIMEOUT_MS;
  const rawNativeEval = options.transport.nativeEval;
  const nativeEval =
    typeof rawNativeEval === "function"
      ? (source: string): Promise<void> => rawNativeEval.call(options.transport, source)
      : null;
  let holderCounter = 0;
  const env: MountEnvironment = {
    doc,
    globalObject,
    nativeEval,
    scriptTimeoutMs,
    urlApi,
    nextHolderKey: () => {
      const key = `__COGX_INJECT_CTX_${holderCounter}__`;
      holderCounter += 1;
      return key;
    },
  };
  const staging = new Map<string, StagedPackage>();
  const mounted = new Map<string, MountedPackage>();
  const queue: PendingPush[] = [];
  let processing: Promise<void> | null = null;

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
      prepared = preparePackage(id, staged.shadow, staged.files, urlApi);
    } catch (error) {
      console.error(`[cogx] inject package "${id}" prepare failed`, error);
      return;
    }
    const previous = mounted.get(id);
    if (previous !== undefined) {
      mounted.delete(id);
      await teardown(previous, urlApi);
    }
    try {
      await waitForBody(doc);
      const active = await mountPackage(env, prepared);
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
        await teardown(active, urlApi);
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
