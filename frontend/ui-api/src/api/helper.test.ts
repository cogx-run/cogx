// AI 助手文档域单元测试：校验 docs 与 copy 的 wire 方法与返回值。

import { describe, expect, test } from "bun:test";
import { createHostApi } from "../host";
import { createFakeTransport } from "../test-support";

describe("helper 域", () => {
  // 覆盖：helper.docs 与 helper.copy 的 wire 方法名和返回结果。
  test("文档读取与复制提示词", async () => {
    const docs = {
      docs: [
        { file_name: "helper.md", content: "# helper.md\n" },
        { file_name: "cogx.md", content: "# cogx.md\n" },
      ],
    };
    const copyResult = { chars: 128, doc_count: 4 };
    const fake = createFakeTransport((method) => {
      if (method === "helper.docs") {
        return docs;
      }
      if (method === "helper.copy") {
        return copyResult;
      }
      return {};
    });
    const api = createHostApi(fake.transport);
    expect(await api.helper.docs()).toEqual(docs);
    expect(await api.helper.copy()).toEqual(copyResult);
    expect(fake.calls).toEqual([
      { method: "helper.docs", params: {} },
      { method: "helper.copy", params: {} },
    ]);
  });
});
