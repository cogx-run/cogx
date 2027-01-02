// 来源展示名解析：优先展示已登记源的 title，保留来源走字典，其余再按类型名兜底。

import type { MountSourceView } from "@cogx/shared/types/MountSourceView";
import type { WorkshopGithubSourceView } from "@cogx/shared/types/WorkshopGithubSourceView";
import { sourceDisplayName } from "@src/ui/display-name";

/// 解析来源展示名：挂载源与 Github 源取登记 title，未登记或空标题回退类型名，不展示长 source_id。
export function resolveSourceLabel(
  mountSources: MountSourceView[],
  githubSources: WorkshopGithubSourceView[],
  sourceId: string,
): string {
  if (sourceId.startsWith("mount-")) {
    const found = mountSources.find((item) => item.source_id === sourceId);
    const title = found?.title.trim() ?? "";
    if (title.length > 0) {
      return title;
    }
    return sourceDisplayName(sourceId);
  }
  if (sourceId.startsWith("github-")) {
    const found = githubSources.find((item) => item.source_id === sourceId);
    const title = found?.title.trim() ?? "";
    if (title.length > 0) {
      return title;
    }
    const repo = found?.repo.trim() ?? "";
    if (repo.length > 0) {
      return repo;
    }
    return sourceDisplayName(sourceId);
  }
  return sourceDisplayName(sourceId);
}
