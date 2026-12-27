// 数据分片刷新执行器：同一分片请求进行中时只标记补拉一次，调用方等待同一轮结束。

/// 创建分片刷新函数：并发触发合并为同一轮，轮内再次触发会补拉一次。
export function createSliceRunner(fetch: () => Promise<void>): () => Promise<void> {
  let runningTask: Promise<void> | null = null;
  let rerun = false;
  return () => {
    if (runningTask !== null) {
      rerun = true;
      return runningTask;
    }
    const execute = async (): Promise<void> => {
      do {
        rerun = false;
        await fetch();
      } while (rerun);
    };
    runningTask = execute().finally(() => {
      runningTask = null;
    });
    return runningTask;
  };
}
