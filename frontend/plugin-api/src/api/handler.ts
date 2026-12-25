// 事件与定时器共用 handler 执行器：捕获同步异常与异步拒绝，避免单个回调拖垮运行时。

// 执行一次插件回调；同步抛错与异步拒绝都只记日志，不向外传播。
export function invokeHandler(invoke: () => void | Promise<void>, label: string): void {
  try {
    const result = invoke();
    if (result !== undefined && typeof (result as Promise<void>).then === "function") {
      (result as Promise<void>).catch((error: unknown) => {
        console.error(`[cogx] ${label} failed`, error);
      });
    }
  } catch (error) {
    console.error(`[cogx] ${label} failed`, error);
  }
}
