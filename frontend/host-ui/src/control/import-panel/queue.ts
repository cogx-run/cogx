// 上传并发调度：限制同时在传的任务数，其余排队等待空位。

/// 上传调度器：按最大并发顺序消费任务，不关心任务内部实现。
export interface UploadScheduler {
  schedule(task: () => Promise<void>): void;
}

export function createUploadScheduler(maxConcurrent: number): UploadScheduler {
  let activeUploads = 0;
  const uploadQueue: Array<() => Promise<void>> = [];

  function pumpUploads(): void {
    while (activeUploads < maxConcurrent && uploadQueue.length > 0) {
      const task = uploadQueue.shift();
      if (task === undefined) {
        break;
      }
      activeUploads += 1;
      void task().finally(() => {
        activeUploads -= 1;
        pumpUploads();
      });
    }
  }

  return {
    schedule(task: () => Promise<void>): void {
      uploadQueue.push(task);
      pumpUploads();
    },
  };
}
