/**
 * 发布打包入口：构建发布版本，仅输出可直接分发的 zip 到 dist/。
 * Windows：dist/CogX-<version>-windows-x64.zip，内含单个 CogX.exe（绿色免安装）。
 * macOS：dist/CogX-<version>-macos-arm64.zip，内含 CogX.app（解压后拖入应用程序）。
 * 打包前由 Tauri 构建钩子调用 `bun run precompile` 生成随包资源。
 *
 * 运行：bun run package
 */

import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BUN, ROOT } from "./lib/env.js";
import { run } from "./lib/run.js";

const tauriConfig = JSON.parse(readFileSync(join(ROOT, "src-tauri", "tauri.conf.json"), "utf8"));
const productName = tauriConfig.productName;
const version = tauriConfig.version;
const releaseDirectory = join(ROOT, "target", "release");
const distDirectory = join(ROOT, "dist");

// 确认发布产物存在，缺失时抛出带操作提示的错误。
function requireArtifact(path, hint) {
  if (!existsSync(path)) {
    throw new Error(`未找到发布产物：${path}（${hint}）`);
  }
  return path;
}

// 清理整个 dist 目录，避免残留旧的平台产物。
function resetDist() {
  rmSync(distDirectory, { recursive: true, force: true });
  mkdirSync(distDirectory, { recursive: true });
}

// 返回本次分发的 zip 路径。
function archivePath(name) {
  return join(distDirectory, name);
}

// 转义 PowerShell 单引号字符串字面量。
function escapePowerShell(value) {
  return value.replace(/'/g, "''");
}

// Windows 绿色包：把发布 exe 复制成产品名后压进 zip 根目录。
function packageWindows() {
  const candidates = [`${productName}.exe`, "cogx.exe"];
  const binaryName = candidates.find((name) => existsSync(join(releaseDirectory, name)));
  if (binaryName === undefined) {
    throw new Error(`未找到 Windows 可执行文件：${candidates.join(" 或 ")}`);
  }
  const zipPath = archivePath(`${productName}-${version}-windows-x64.zip`);
  const stagingDirectory = mkdtempSync(join(tmpdir(), "cogx-package-"));
  try {
    const stagedExecutable = join(stagingDirectory, `${productName}.exe`);
    copyFileSync(join(releaseDirectory, binaryName), stagedExecutable);
    const script = [
      `Compress-Archive -LiteralPath '${escapePowerShell(stagedExecutable)}'`,
      `-DestinationPath '${escapePowerShell(zipPath)}' -Force`,
    ].join(" ");
    run("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { cwd: ROOT });
  } finally {
    rmSync(stagingDirectory, { recursive: true, force: true });
  }
  console.info(`\nWindows 绿色包：${zipPath}`);
  console.info(
    "提示：未签名 exe 从网络下载后首次运行可能触发 SmartScreen，需点“更多信息 → 仍要运行”。",
  );
}

// macOS 分发包：ad-hoc 签名后用 ditto 压成 zip，保留 .app 结构与签名。
function packageMacos() {
  if (process.arch !== "arm64") {
    throw new Error("macOS 仅支持 Apple Silicon（arm64）打包");
  }
  const appName = `${productName}.app`;
  const bundleDirectory = join(releaseDirectory, "bundle", "macos");
  requireArtifact(join(bundleDirectory, appName), "请确认 macOS 发布构建已生成 .app");
  // 没有 Apple Developer 证书时使用 ad-hoc 签名，保证 Apple Silicon 本机可启动。
  run("codesign", ["--force", "--deep", "--sign", "-", appName], {
    cwd: bundleDirectory,
  });
  const zipPath = archivePath(`${productName}-${version}-macos-arm64.zip`);
  run("ditto", ["-c", "-k", "--keepParent", appName, zipPath], { cwd: bundleDirectory });
  console.info(`\nmacOS 分发包：${zipPath}`);
  console.info(
    "提示：未做 Apple 公证；其他机器解压后首次打开需到“系统设置 → 隐私与安全性”点“仍要打开”，或执行 xattr -dr com.apple.quarantine /Applications/CogX.app。",
  );
}

// 先执行 Tauri 发布构建，再按当前系统输出分发 zip。
function main() {
  run(BUN, ["run", "tauri", "build"]);
  resetDist();
  if (process.platform === "darwin") {
    packageMacos();
    return;
  }
  if (process.platform === "win32") {
    packageWindows();
    return;
  }
  throw new Error(`不支持的打包平台：${process.platform}`);
}

main();
