// 上传辅助纯函数单元测试：覆盖类型识别、路径规整、文件夹归一化与失败文案映射。

import { describe, expect, test } from "bun:test";

import {
  describeImportFailure,
  detectSingleUploadKind,
  filterRelativeUploadPath,
  normalizeFolderEntries,
} from "@src/upload";

// 覆盖：按扩展名大小写不敏感识别 zip 与 html，其余返回 null。
describe("detectSingleUploadKind", () => {
  // 覆盖：扩展名大小写不敏感识别与非法类型返回 null。
  test("识别 zip、html 与 htm 扩展名", () => {
    expect(detectSingleUploadKind("bundle.zip")).toBe("zip");
    expect(detectSingleUploadKind("BUNDLE.ZIP")).toBe("zip");
    expect(detectSingleUploadKind("page.html")).toBe("html");
    expect(detectSingleUploadKind("page.HTM")).toBe("html");
  });

  // 覆盖：只接受 zip/html/htm，其它扩展名一律拒绝。
  test("拒绝其它扩展名", () => {
    expect(detectSingleUploadKind("notes.txt")).toBeNull();
    expect(detectSingleUploadKind("zip")).toBeNull();
    expect(detectSingleUploadKind("archive.tar.gz")).toBeNull();
  });
});

// 覆盖：上传相对路径统一斜杠、过滤隐藏与 __MACOSX、拒绝越界。
describe("filterRelativeUploadPath", () => {
  // 覆盖：普通路径与空段的规范化结果。
  test("规整普通路径与空段", () => {
    expect(filterRelativeUploadPath("plugin/assets/app.js")).toBe("plugin/assets/app.js");
    expect(filterRelativeUploadPath("./plugin//index.html")).toBe("plugin/index.html");
    expect(filterRelativeUploadPath("plugin\\sub\\a.css")).toBe("plugin/sub/a.css");
  });

  // 覆盖：文件夹上传跳过隐藏条目与 __MACOSX 元数据目录。
  test("跳过隐藏条目与 __MACOSX", () => {
    expect(filterRelativeUploadPath("plugin/.DS_Store")).toBeNull();
    expect(filterRelativeUploadPath(".git/config")).toBeNull();
    expect(filterRelativeUploadPath("__MACOSX/._index.html")).toBeNull();
  });

  // 覆盖：越界路径、绝对路径与空路径全部拒绝。
  test("拒绝越界与空路径", () => {
    expect(filterRelativeUploadPath("../evil.txt")).toBeNull();
    expect(filterRelativeUploadPath("plugin/../../evil.txt")).toBeNull();
    expect(filterRelativeUploadPath("")).toBeNull();
    expect(filterRelativeUploadPath("./")).toBeNull();
  });
});

// 覆盖：文件夹条目去掉顶层文件夹名并过滤隐藏文件。
describe("normalizeFolderEntries", () => {
  // 覆盖：从上传文件列表提取顶层文件夹名与相对路径。
  test("提取文件夹名并生成相对文件列表", () => {
    const fileA = new File(["a"], "index.html");
    const fileB = new File(["b"], "app.js");
    const plan = normalizeFolderEntries([
      { relativePath: "我的插件/index.html", file: fileA },
      { relativePath: "我的插件/assets/app.js", file: fileB },
      { relativePath: "我的插件/.DS_Store", file: new File([], ".DS_Store") },
      { relativePath: "readme.txt", file: new File([], "readme.txt") },
    ]);
    expect(plan.folderName).toBe("我的插件");
    expect(plan.files.length).toBe(2);
    expect(plan.files[0]?.path).toBe("index.html");
    expect(plan.files[1]?.path).toBe("assets/app.js");
  });

  // 覆盖：所有拖入条目都无效时返回空上传计划。
  test("全部条目无效时返回空计划", () => {
    const plan = normalizeFolderEntries([
      { relativePath: "../evil.txt", file: new File(["x"], "evil.txt") },
      { relativePath: "__MACOSX/._a", file: new File(["x"], "._a") },
    ]);
    expect(plan.folderName).toBe("");
    expect(plan.files.length).toBe(0);
  });
});

// 覆盖：导入失败文案区分缺少 index.html、保留项与通用错误。
describe("describeImportFailure", () => {
  // 覆盖：缺少 index.html 或含保留项时返回明确的中文错误。
  test("缺少入口与保留项给出明确中文提示", () => {
    expect(describeImportFailure("INVALID_ARGUMENT", "no index.html detected")).toBe(
      "插件导入失败，没有检测到 index.html",
    );
    expect(
      describeImportFailure("INVALID_ARGUMENT", "plugin directory contains reserved __plugin_api"),
    ).toBe("插件导入失败，目录包含保留项 __plugin_api");
  });

  // 覆盖：未知错误码回退为附上原始说明或错误码的提示。
  test("其它错误附上原始说明或错误码", () => {
    expect(describeImportFailure("INTERNAL", "disk full")).toBe("插件导入失败：disk full");
    expect(describeImportFailure("INTERNAL", null)).toBe("插件导入失败（INTERNAL）");
    expect(describeImportFailure(null, null)).toBe("插件导入失败");
  });
});
