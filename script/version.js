/**
 * 版本同步入口：以根 package.json 的 version 为唯一基准，同步到 src-tauri/tauri.conf.json、
 * Cargo.toml 的 [workspace.package] 版本、Cargo.lock 里的工作区成员版本与 frontend 各子包 package.json。
 * 发布流程：手动修改根 package.json 的 version；预编译（bun run precompile / dev / build / package / f-update）
 * 的第一步会自动调用本脚本同步全部目标；`bun run check` 与发布流水线用 --check 校验一致性。
 * 用法（通常由预编译自动调用，无需手动执行）：
 *   bun script/version.js              按根 package.json 的 version 同步全部文件
 *   bun script/version.js <x.y.z>      先把根 package.json 写成该版本，再同步全部文件
 *   bun script/version.js --check [tag] 校验全部版本一致；带 tag 时同时校验 tag（可带 v 前缀）与版本一致
 */

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT } from "./lib/env.js";

const VERSION_PATTERN = /^\d+\.\d+\.\d+$/;
const VERSION_FILES = {
  package: join(ROOT, "package.json"),
  tauri: join(ROOT, "src-tauri", "tauri.conf.json"),
  cargo: join(ROOT, "Cargo.toml"),
  lock: join(ROOT, "Cargo.lock"),
};
/// Cargo.lock 里参与版本同步的工作区成员包名。
const WORKSPACE_CRATES = ["cogx", "cogx-core", "cogx-fs"];

// 列出 frontend 目录下各子包的 package.json 路径（存在 version 字段的才同步）。
function frontendPackageFiles() {
  const directory = join(ROOT, "frontend");
  const files = [];
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (!entry.isDirectory()) {
      continue;
    }
    const path = join(directory, entry.name, "package.json");
    if (!existsSync(path)) {
      continue;
    }
    const parsed = JSON.parse(readFileSync(path, "utf8"));
    if (typeof parsed.version === "string") {
      files.push(path);
    }
  }
  return files.sort();
}

// 读取根 package.json 的 version 作为唯一基准；缺失或格式非法直接报错。
function readBaseVersion() {
  const pkg = JSON.parse(readFileSync(VERSION_FILES.package, "utf8"));
  const version = pkg.version;
  if (typeof version !== "string" || !VERSION_PATTERN.test(version)) {
    throw new Error(`根 package.json 的 version 必须是 x.y.z 形式：${String(version)}`);
  }
  return version;
}

// 读取 Cargo.toml 里 [workspace.package] 段的版本号；段缺失直接报错。
function readCargoWorkspaceVersion(text) {
  const section = text.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/);
  if (!section) {
    throw new Error("Cargo.toml 缺少 [workspace.package] 段");
  }
  const version = section[1].match(/^\s*version\s*=\s*"([^"]+)"/m);
  if (!version) {
    throw new Error("Cargo.toml 的 [workspace.package] 缺少 version 字段");
  }
  return version[1];
}

// 从 Cargo.lock 提取工作区成员的版本号，返回 [名称, 版本] 列表。
function readLockVersions(text) {
  const entries = [];
  for (const crate of WORKSPACE_CRATES) {
    const pattern = new RegExp(`name = "${crate}"\\nversion = "([^"]+)"`);
    const match = text.match(pattern);
    if (!match) {
      throw new Error(`Cargo.lock 缺少工作区成员 ${crate}`);
    }
    entries.push([`lock:${crate}`, match[1]]);
  }
  return entries;
}

// 收集全部目标文件的当前版本号，供检查与更新前比对。
function readVersions() {
  const tauri = JSON.parse(readFileSync(VERSION_FILES.tauri, "utf8")).version;
  const cargo = readCargoWorkspaceVersion(readFileSync(VERSION_FILES.cargo, "utf8"));
  const lock = readLockVersions(readFileSync(VERSION_FILES.lock, "utf8"));
  const frontend = frontendPackageFiles().map((path) => {
    const relative = path.slice(ROOT.length + 1);
    return [relative, JSON.parse(readFileSync(path, "utf8")).version];
  });
  return [["tauri", tauri], ["cargo", cargo], ...lock, ...frontend];
}

// 校验版本号格式并归一化 tag（允许 v 前缀）。
function normalizeVersion(raw) {
  const value = raw.startsWith("v") ? raw.slice(1) : raw;
  if (!VERSION_PATTERN.test(value)) {
    throw new Error(`版本号必须是 x.y.z 形式：${raw}`);
  }
  return value;
}

// 只校验版本一致性；期望值默认取根 package.json，带 tag 时以 tag 为准。
function checkVersion(tag) {
  const base = readBaseVersion();
  const expected = normalizeVersion(tag ?? base);
  const versions = readVersions();
  const mismatches = versions.filter(([, value]) => value !== expected);
  if (mismatches.length > 0) {
    const detail = mismatches.map(([name, value]) => `${name}=${value}`).join(", ");
    throw new Error(`版本不一致：期望 ${expected}，实际 ${detail}`);
  }
  console.info(`版本检查通过：${expected}（${versions.length} 处一致）`);
}

// 把基准版本写入全部目标文件；JSON 保持两空格缩进与结尾换行。
function writeAll(version) {
  const packagePath = VERSION_FILES.package;
  const packageJson = JSON.parse(readFileSync(packagePath, "utf8"));
  if (packageJson.version !== version) {
    packageJson.version = version;
    writeFileSync(packagePath, `${JSON.stringify(packageJson, null, 2)}\n`);
  }

  const tauriConfig = JSON.parse(readFileSync(VERSION_FILES.tauri, "utf8"));
  if (tauriConfig.version !== version) {
    tauriConfig.version = version;
    writeFileSync(VERSION_FILES.tauri, `${JSON.stringify(tauriConfig, null, 2)}\n`);
  }

  const cargo = readFileSync(VERSION_FILES.cargo, "utf8");
  const cargoVersionPattern = /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")[^"]+(")/m;
  if (!cargoVersionPattern.test(cargo)) {
    throw new Error("未能更新 Cargo.toml 的 [workspace.package] version");
  }
  writeFileSync(
    VERSION_FILES.cargo,
    cargo.replace(cargoVersionPattern, (_match, prefix, suffix) => `${prefix}${version}${suffix}`),
  );

  // Cargo.lock 记录工作区成员自身版本，一并更新避免构建后产生脏文件。
  const lock = readFileSync(VERSION_FILES.lock, "utf8");
  const updatedLock = lock.replace(
    /(name = "cogx(?:-core|-fs)?"\nversion = ")[^"]+(")/g,
    (_match, prefix, suffix) => `${prefix}${version}${suffix}`,
  );
  writeFileSync(VERSION_FILES.lock, updatedLock);

  for (const path of frontendPackageFiles()) {
    const parsed = JSON.parse(readFileSync(path, "utf8"));
    if (parsed.version !== version) {
      parsed.version = version;
      writeFileSync(path, `${JSON.stringify(parsed, null, 2)}\n`);
    }
  }
  console.info(
    `版本已同步为 ${version}（package.json / tauri.conf.json / Cargo.toml / Cargo.lock / frontend 子包）`,
  );
}

const args = process.argv.slice(2);
try {
  if (args[0] === "--check") {
    checkVersion(args[1]);
  } else if (args.length === 1 && !args[0].startsWith("--")) {
    writeAll(normalizeVersion(args[0]));
  } else if (args.length === 0) {
    writeAll(readBaseVersion());
  } else {
    console.error(
      "用法：bun script/version.js | bun script/version.js <x.y.z> | bun script/version.js --check [tag]",
    );
    process.exit(1);
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
