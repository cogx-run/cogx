// 界面格式化工具单元测试：字节体积、时间戳与路径文件名。

import { describe, expect, test } from "bun:test";
import { basename, formatBytes, formatTime } from "@src/ui/format";

describe("formatBytes", () => {
  // 覆盖：0/负数/非数字回退 0 B，常见单位换算与小数位正确。
  test("字节单位换算", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(-5)).toBe("0 B");
    expect(formatBytes(Number.NaN)).toBe("0 B");
    expect(formatBytes(512)).toBe("512 B");
    expect(formatBytes(1024)).toBe("1.00 KB");
    expect(formatBytes(1536)).toBe("1.50 KB");
    expect(formatBytes(10 * 1024 * 1024)).toBe("10.0 MB");
    expect(formatBytes(200 * 1024 * 1024)).toBe("200 MB");
  });
});

describe("formatTime", () => {
  // 覆盖：空值与非法值显示破折号，时间戳输出本地年月日时分秒。
  test("时间戳格式化", () => {
    expect(formatTime(null)).toBe("—");
    expect(formatTime(0)).toBe("—");
    expect(formatTime(Number.NaN)).toBe("—");
    const text = formatTime(1_700_000_000_000);
    expect(text).toMatch(/^\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}$/);
  });
});

describe("basename", () => {
  // 覆盖：正斜杠与反斜杠路径都只取最后一段。
  test("取路径文件名", () => {
    expect(basename("/Users/demo/export.jsonl")).toBe("export.jsonl");
    expect(basename("C:\\logs\\2026-12-19.jsonl")).toBe("2026-12-19.jsonl");
    expect(basename("plain.txt")).toBe("plain.txt");
    expect(basename("/tmp/dir/")).toBe("dir");
  });
});
