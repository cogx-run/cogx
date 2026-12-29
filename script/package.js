/**
 * 发布打包入口：构建发布版本，在 dist/ 同时输出可直接运行的产物与分发用 zip。
 * Windows：dist/CogX.exe + dist/CogX-<version>-windows-x64.zip（zip 内只含单个 CogX.exe）。
 * macOS：dist/CogX.app + dist/CogX-<version>-macos-arm64.zip（zip 内为 CogX.app）。
 * 打包前由 Tauri 构建钩子调用 `bun run precompile` 生成随包资源。
 *
 * 运行：bun run package
 */

import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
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

// 清掉 dist 下的同名旧产物，返回本次输出路径。
function prepareOutput(name) {
  mkdirSync(distDirectory, { recursive: true });
  const outputPath = join(distDirectory, name);
  rmSync(outputPath, { recursive: true, force: true });
  return outputPath;
}

// 转义 PowerShell 单引号字符串字面量。
function escapePowerShell(value) {
  return value.replace(/'/g, "''");
}

// Windows 绿色产物：输出单个 exe，并把它压进 zip 根目录。
function packageWindows() {
  const candidates = [`${productName}.exe`, "cogx.exe"];
  const binaryName = candidates.find((name) => existsSync(join(releaseDirectory, name)));
  if (binaryName === undefined) {
    throw new Error(`未找到 Windows 可执行文件：${candidates.join(" 或 ")}`);
  }
  const executableName = `${productName}.exe`;
  const executablePath = prepareOutput(executableName);
  copyFileSync(join(releaseDirectory, binaryName), executablePath);
  const archivePath = prepareOutput(`${productName}-${version}-windows-x64.zip`);
  const script = [
    `Compress-Archive -LiteralPath '${escapePowerShell(executablePath)}'`,
    `-DestinationPath '${escapePowerShell(archivePath)}' -Force`,
  ].join(" ");
  run("powershell", ["-NoProfile", "-NonInteractive", "-Command", script], { cwd: ROOT });
  console.info(`\nWindows 可执行文件：${executablePath}`);
  console.info(`Windows 绿色包：${archivePath}`);
  console.info(
    "提示：未签名 exe 从网络下载后首次运行可能触发 SmartScreen，需点“更多信息 → 仍要运行”。",
  );
}

// macOS 应用包：ad-hoc 签名后复制 .app 到 dist/，再用 ditto 压成 zip 保留签名与结构。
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
  const distAppPath = prepareOutput(appName);
  run("ditto", [appName, distAppPath], { cwd: bundleDirectory });
  const archivePath = prepareOutput(`${productName}-${version}-macos-arm64.zip`);
  run("ditto", ["-c", "-k", "--keepParent", appName, archivePath], { cwd: bundleDirectory });
  console.info(`\nmacOS 应用：${distAppPath}`);
  console.info(`macOS 分发包：${archivePath}`);
  console.info(
    "提示：未做 Apple 公证；其他机器解压后首次打开需到“系统设置 → 隐私与安全性”点“仍要打开”，或执行 xattr -dr com.apple.quarantine /Applications/CogX.app。",
  );
}

// 先执行 Tauri 发布构建，再按当前系统输出可运行产物与分发压缩包。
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
