/**
 * 版本同步入口：以 src-tauri/tauri.conf.json 为主，同步 package.json、Cargo.toml 工作区版本与 Cargo.lock 里的工作区成员版本。
 * 用法：
 *   bun run version <x.y.z>       写入新版本号
 *   bun run version --check [tag] 只校验三处版本一致；带 tag 时同时校验 tag（可带 v 前缀）与版本一致
 *
 * 运行：bun run version 0.2.0 / bun run version --check v0.2.0
 */

import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT } from "./lib/env.js";

const VERSION_PATTERN = /^\d+\.\d+\.\d+$/;
const VERSION_FILES = {
  tauri: join(ROOT, "src-tauri", "tauri.conf.json"),
  package: join(ROOT, "package.json"),
  cargo: join(ROOT, "Cargo.toml"),
  lock: join(ROOT, "Cargo.lock"),
};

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

// 收集当前四处版本号，供检查与更新前比对。
function readVersions() {
  const tauri = JSON.parse(readFileSync(VERSION_FILES.tauri, "utf8")).version;
  const pkg = JSON.parse(readFileSync(VERSION_FILES.package, "utf8")).version;
  const cargo = readCargoWorkspaceVersion(readFileSync(VERSION_FILES.cargo, "utf8"));
  return { tauri, package: pkg, cargo };
}

// 校验版本号格式并归一化 tag（允许 v 前缀）。
function normalizeVersion(raw) {
  const value = raw.startsWith("v") ? raw.slice(1) : raw;
  if (!VERSION_PATTERN.test(value)) {
    throw new Error(`版本号必须是 x.y.z 形式：${raw}`);
  }
  return value;
}

// 只校验版本一致性；不一致时打印差异并以非零码退出。
function checkVersion(tag) {
  const versions = readVersions();
  const expected = normalizeVersion(tag ?? versions.tauri);
  const mismatches = Object.entries(versions).filter(([, value]) => value !== expected);
  if (mismatches.length > 0) {
    const detail = mismatches.map(([name, value]) => `${name}=${value}`).join(", ");
    throw new Error(`版本不一致：期望 ${expected}，实际 ${detail}`);
  }
  console.info(`版本检查通过：${expected}`);
}

// 把新版本号写入 JSON 与 TOML 文件；JSON 保持两空格缩进与结尾换行。
function writeVersion(version) {
  const tauriConfig = JSON.parse(readFileSync(VERSION_FILES.tauri, "utf8"));
  tauriConfig.version = version;
  writeFileSync(VERSION_FILES.tauri, `${JSON.stringify(tauriConfig, null, 2)}\n`);

  const packageJson = JSON.parse(readFileSync(VERSION_FILES.package, "utf8"));
  packageJson.version = version;
  writeFileSync(VERSION_FILES.package, `${JSON.stringify(packageJson, null, 2)}\n`);

  const cargo = readFileSync(VERSION_FILES.cargo, "utf8");
  const cargoVersionPattern = /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")[^"]+(")/m;
  if (!cargoVersionPattern.test(cargo)) {
    throw new Error("未能更新 Cargo.toml 的 [workspace.package] version");
  }
  const updatedCargo = cargo.replace(
    cargoVersionPattern,
    (_match, prefix, suffix) => `${prefix}${version}${suffix}`,
  );
  writeFileSync(VERSION_FILES.cargo, updatedCargo);

  // Cargo.lock 记录工作区成员自身版本，一并更新避免构建后产生脏文件。
  const lock = readFileSync(VERSION_FILES.lock, "utf8");
  const updatedLock = lock.replace(
    /(name = "cogx(?:-core|-fs)?"\nversion = ")[^"]+(")/g,
    (_match, prefix, suffix) => `${prefix}${version}${suffix}`,
  );
  writeFileSync(VERSION_FILES.lock, updatedLock);
  console.info(`版本已更新为 ${version}`);
}

const args = process.argv.slice(2);
try {
  if (args[0] === "--check") {
    checkVersion(args[1]);
  } else if (args.length === 1 && !args[0].startsWith("--")) {
    writeVersion(normalizeVersion(args[0]));
  } else {
    console.error("用法：bun run version <x.y.z> | bun run version --check [tag]");
    process.exit(1);
  }
} catch (error) {
  console.error(error instanceof Error ? error.message : String(error));
  process.exit(1);
}
