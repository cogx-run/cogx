// AI 助手文档域宿主 API：读取四份内置文档并复制合并提示词到剪贴板。

import type { HelperCopyResult } from "@cogx/shared/types/HelperCopyResult";
import type { HelperDocsResult } from "@cogx/shared/types/HelperDocsResult";
import type { HostTransport } from "../transport";

/// AI 助手文档域 API。
export interface HelperApi {
  docs(): Promise<HelperDocsResult>;
  copy(): Promise<HelperCopyResult>;
}

// 创建 AI 助手文档域客户端：helper.docs / helper.copy。
export function createHelperApi(transport: HostTransport): HelperApi {
  return {
    docs: () => transport.request<HelperDocsResult>("helper.docs", {}),
    copy: () => transport.request<HelperCopyResult>("helper.copy", {}),
  };
}
