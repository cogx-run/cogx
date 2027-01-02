// 工坊发布候选的稳定键：工作区私有插件按工作区区分，挂载源插件按来源标识区分。

import type { WorkshopPublishCandidate } from "@cogx/shared/types/WorkshopPublishCandidate";

// 生成插件候选唯一键；名称相同但来自不同工作区的本地插件不会互相覆盖。
export function candidateKeyOf(candidate: WorkshopPublishCandidate): string {
  return `${candidate.workspace_id ?? ""}|${candidate.plugin_id}`;
}

// 生成本地插件分类键：工作区私有插件按工作区，挂载源插件按来源标识。
export function categoryKeyOf(candidate: WorkshopPublishCandidate): string {
  if (candidate.workspace_id !== null && candidate.workspace_id !== undefined) {
    return `workspace:${candidate.workspace_id}`;
  }
  return `source:${candidate.source_id}`;
}
