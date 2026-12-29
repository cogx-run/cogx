/**
 * 发布打包入口：构建发布版本并按平台压缩成可直接分发的 zip。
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

// 清理旧压缩包并返回本次打包的 zip 路径。
function prepareArchive(name) {
  mkdirSync(distDirectory, { recursive: true });
  const archivePath = join(distDirectory, name);
  rmSync(archivePath, { force: true });
  return archivePath;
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
  const archivePath = prepareArchive(`${productName}-${version}-windows-x64.zip`);
  const stagingDirectory = mkdtempSync(join(tmpdir(), "cogx-package-"));
  try {
    const stagedExecutable = join(stagingDirectory, `${productName}.exe`);
    copyFileSync(join(releaseDirectory, binaryName), stagedExecutable);
    const script = [
      `Compress-Archive -LiteralPath '${escapePowerShell(stagedExecutable)}'`,
      `-DestinationPath '${escapePowerShell(archivePath)}' -Force`,
    ].join(" ");
    run("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { cwd: ROOT });
  } finally {
    rmSync(stagingDirectory, { recursive: true, force: true });
  }
  console.info(`\nWindows 绿色包：${archivePath}`);
  console.info(
    "提示：未签名 exe 从网络下载后首次运行可能触发 SmartScreen，需点“更多信息 → 仍要运行”。",
  );
}

// macOS 应用包：ad-hoc 签名后用 ditto 压成 zip，保留 .app 结构与签名。
function packageMacos() {
  if (process.arch !== "arm64") {
    throw new Error("macOS 仅支持 Apple Silicon（arm64）打包");
  }
  const appName = `${productName}.app`;
  const bundleDirectory = join(releaseDirectory, "bundle", "macos");
  const appPath = requireArtifact(
    join(bundleDirectory, appName),
    "请确认 macOS 发布构建已生成 .app",
  );
  const archivePath = prepareArchive(`${productName}-${version}-macos-arm64.zip`);
  // 没有 Apple Developer 证书时使用 ad-hoc 签名，保证 Apple Silicon 本机可启动。
  run("codesign", ["--force", "--deep", "--sign", "-", appName], {
    cwd: bundleDirectory,
  });
  run("ditto", ["-c", "-k", "--keepParent", appName, archivePath], { cwd: bundleDirectory });
  console.info(`\nmacOS 应用包：${archivePath}`);
  console.info(`应用本体：${appPath}`);
  console.info(
    "提示：未做 Apple 公证；其他机器解压后首次打开需到“系统设置 → 隐私与安全性”点“仍要打开”，或执行 xattr -dr com.apple.quarantine /Applications/CogX.app。",
  );
}

// 先执行 Tauri 发布构建，再按当前系统压缩产物。
function main() {
  run(BUN, ["run", "tauri", "build"]);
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
