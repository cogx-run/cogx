// 权限申请原因展示逻辑单元测试：原文、空白与缺失值的回落。

import { describe, expect, test } from "bun:test";
import { authorReasonText } from "@src/ui/permission-reason";

const MISSING = "作者没说明用途";

describe("authorReasonText", () => {
  test("保留作者原文并去掉首尾空白", () => {
    expect(authorReasonText("  读取笔记并生成目录 ", MISSING)).toBe("读取笔记并生成目录");
  });

  test("null、undefined、空串与纯空白回落为缺失文案", () => {
    expect(authorReasonText(null, MISSING)).toBe(MISSING);
    expect(authorReasonText(undefined, MISSING)).toBe(MISSING);
    expect(authorReasonText("", MISSING)).toBe(MISSING);
    expect(authorReasonText("   ", MISSING)).toBe(MISSING);
  });
});
