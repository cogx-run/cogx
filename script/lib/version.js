/**
 * 版本同步步骤：以根 package.json 的 version 为唯一基准，校验格式后同步到
 * src-tauri/tauri.conf.json、Cargo.toml 的 [workspace.package] 版本、Cargo.lock 里的
 * 工作区成员版本与 frontend 各子包 package.json。
 *
 * 由预编译第一步调用（dev / check / build / package / f-update 共用）：
 * 先完成全部校验再写文件，任何一项不合规都在写入前直接抛出错误中断，不留半同步状态。
 */

import { existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { ROOT } from "./env.js";

/// 版本号格式：必须为 x.y.z 三段数字。
const VERSION_PATTERN = /^\d+\.\d+\.\d+$/;
/// 版本号目标文件路径。
const VERSION_FILES = {
  package: join(ROOT, "package.json"),
  tauri: join(ROOT, "src-tauri", "tauri.conf.json"),
  cargo: join(ROOT, "Cargo.toml"),
  lock: join(ROOT, "Cargo.lock"),
};
/// Cargo.lock 里参与版本同步的工作区成员包名。
const WORKSPACE_CRATES = ["cogx", "cogx-core", "cogx-fs"];
/// Cargo.toml 里 [workspace.package] 段的 version 行匹配规则。
const CARGO_VERSION_PATTERN = /(\[workspace\.package\][\s\S]*?^\s*version\s*=\s*")[^"]+(")/m;
/// Cargo.lock 里三个工作区成员包的 version 行匹配规则。
const LOCK_VERSION_PATTERN = /(name = "cogx(?:-core|-fs)?"\nversion = ")[^"]+(")/g;

// 读取根 package.json 的 version 作为唯一基准；缺失或格式非法直接报错。
export function readBaseVersion() {
  const parsed = JSON.parse(readFileSync(VERSION_FILES.package, "utf8"));
  const version = parsed.version;
  if (typeof version !== "string" || !VERSION_PATTERN.test(version)) {
    throw new Error(`根 package.json 的 version 必须是 x.y.z 形式：${String(version)}`);
  }
  return version;
}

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

// 写入前校验：确认 Cargo.toml 有 [workspace.package] 版本段、Cargo.lock 含全部工作区成员、前端子包可解析。
function validateVersionTargets() {
  const cargo = readFileSync(VERSION_FILES.cargo, "utf8");
  const section = cargo.match(/\[workspace\.package\]([\s\S]*?)(?:\n\[|$)/);
  if (!section) {
    throw new Error("Cargo.toml 缺少 [workspace.package] 段，无法同步版本");
  }
  if (!/^\s*version\s*=\s*"[^"]+"/m.test(section[1])) {
    throw new Error("Cargo.toml 的 [workspace.package] 缺少 version 字段，无法同步版本");
  }
  if (!CARGO_VERSION_PATTERN.test(cargo)) {
    throw new Error("未能匹配 Cargo.toml 的 [workspace.package] version，无法同步版本");
  }
  const lock = readFileSync(VERSION_FILES.lock, "utf8");
  for (const crate of WORKSPACE_CRATES) {
    const pattern = new RegExp(`name = "${crate}"\\nversion = "[^"]+"`);
    if (!pattern.test(lock)) {
      throw new Error(`Cargo.lock 缺少工作区成员 ${crate}，无法同步版本`);
    }
  }
  // JSON 解析本身也是校验：损坏时直接抛错，避免部分文件被改写。
  JSON.parse(readFileSync(VERSION_FILES.tauri, "utf8"));
  frontendPackageFiles();
}

// 仅在内容变化时写文件，返回相对路径供汇总输出。
function writeIfChanged(path, next, changed) {
  const current = readFileSync(path, "utf8");
  if (current === next) {
    return;
  }
  writeFileSync(path, next);
  changed.push(path.slice(ROOT.length + 1));
}

// 校验根 package.json 版本号并同步到全部版本清单；校验失败时不改任何文件。
export function syncVersions() {
  const version = readBaseVersion();
  validateVersionTargets();
  const changed = [];

  const packageText = readFileSync(VERSION_FILES.package, "utf8");
  const packageJson = JSON.parse(packageText);
  if (packageJson.version !== version) {
    packageJson.version = version;
    writeIfChanged(VERSION_FILES.package, `${JSON.stringify(packageJson, null, 2)}\n`, changed);
  }

  const tauriText = readFileSync(VERSION_FILES.tauri, "utf8");
  const tauriConfig = JSON.parse(tauriText);
  if (tauriConfig.version !== version) {
    tauriConfig.version = version;
    writeIfChanged(VERSION_FILES.tauri, `${JSON.stringify(tauriConfig, null, 2)}\n`, changed);
  }

  const cargo = readFileSync(VERSION_FILES.cargo, "utf8");
  writeIfChanged(
    VERSION_FILES.cargo,
    cargo.replace(
      CARGO_VERSION_PATTERN,
      (_match, prefix, suffix) => `${prefix}${version}${suffix}`,
    ),
    changed,
  );

  // Cargo.lock 记录工作区成员自身版本，一并更新避免构建后产生脏文件。
  const lock = readFileSync(VERSION_FILES.lock, "utf8");
  writeIfChanged(
    VERSION_FILES.lock,
    lock.replace(LOCK_VERSION_PATTERN, (_match, prefix, suffix) => `${prefix}${version}${suffix}`),
    changed,
  );

  for (const path of frontendPackageFiles()) {
    const parsed = JSON.parse(readFileSync(path, "utf8"));
    if (parsed.version !== version) {
      parsed.version = version;
      writeIfChanged(path, `${JSON.stringify(parsed, null, 2)}\n`, changed);
    }
  }

  if (changed.length === 0) {
    console.info(`版本一致：${version}`);
  } else {
    console.info(`版本已同步为 ${version}：${changed.join("、")}`);
  }
}
