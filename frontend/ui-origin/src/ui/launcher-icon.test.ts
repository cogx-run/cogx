// 程序启动器图标地址解析单元测试。

import { describe, expect, test } from "bun:test";
import { launcherIconUrl } from "@src/ui/launcher-icon";

describe("launcher-icon", () => {
  // 覆盖：外部地址原样返回，宿主缓存路由补全宿主源，本地路径与空值返回 null。
  test("resolves icon urls", () => {
    expect(launcherIconUrl("https://example.com/a.png")).toBe("https://example.com/a.png");
    expect(launcherIconUrl("data:image/png;base64,AAAA")).toBe("data:image/png;base64,AAAA");
    const route = launcherIconUrl("/__cogx_launcher_icon/scan.abc.png");
    expect(route).not.toBeNull();
    expect(route?.startsWith("http")).toBe(true);
    expect(route?.endsWith("/__cogx_launcher_icon/scan.abc.png")).toBe(true);
    expect(launcherIconUrl("C:\\Program Files\\App\\app.exe")).toBeNull();
    expect(launcherIconUrl("")).toBeNull();
    expect(launcherIconUrl(null)).toBeNull();
    expect(launcherIconUrl(undefined)).toBeNull();
  });
});
