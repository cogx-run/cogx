/**
 * 本地发布打包入口：构建发布版本，按当前系统输出可直接分发的 zip 与配套 .sha256 到 dist/。
 * Windows：dist/CogX-<version>-windows-x64.zip，内含单个 CogX.exe（绿色免安装）。
 * macOS：dist/CogX-<version>-macos-arm64.zip，内含 CogX.app（解压后拖入应用程序）。
 * 打包完成后由人工在 GitHub 创建 tag 并手动上传产物到 Release，仓库不配置自动发布流水线。
 * 版本号取根 package.json（唯一基准）；打包前由 Tauri 构建钩子调用 `bun run precompile` 同步版本并生成随包资源。
 *
 * 运行：bun run package
 */

import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { basename, join } from "node:path";
import { BUN, ROOT } from "./lib/env.js";
import { run } from "./lib/run.js";

const tauriConfig = JSON.parse(readFileSync(join(ROOT, "src-tauri", "tauri.conf.json"), "utf8"));
const packageJson = JSON.parse(readFileSync(join(ROOT, "package.json"), "utf8"));
const productName = tauriConfig.productName;
// 版本号以根 package.json 为唯一基准：precompile 在 tauri build 钩子里才同步 tauri.conf.json，
// 这里若读 tauri.conf.json 会拿到同步前的旧值。
const version = packageJson.version;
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

// 写入 sha256sum 兼容格式的校验文件（`<hex>  <文件名>`），并打印手动上传提示。
function writeChecksum(zipPath) {
  const digest = createHash("sha256").update(readFileSync(zipPath)).digest("hex");
  const name = basename(zipPath);
  const checksumPath = `${zipPath}.sha256`;
  writeFileSync(checksumPath, `${digest}  ${name}\n`, "utf8");
  console.info(`SHA-256：${digest}  ${name}`);
  console.info(`校验文件：${checksumPath}`);
}

// 打印 GitHub 手动发布提示：创建 Release 与上传当前平台产物。
function printReleaseHint(zipPath) {
  const versionTag = `v${version}`;
  const name = basename(zipPath);
  console.info(
    `\nGitHub 手动发布：在 GitHub 网页新建 Release（tag ${versionTag}）并上传 ${name} 与 ${name}.sha256；`,
  );
  console.info(
    `或执行：gh release create ${versionTag} --title "CogX ${versionTag}" --generate-notes\n` +
      `（随后在本机执行：gh release upload ${versionTag} dist/${name} dist/${name}.sha256）`,
  );
}

// Windows 绿色包：用 Bun 内置归档把发布 exe 按产品名压进 zip 根目录，不依赖系统命令。
async function packageWindows() {
  const candidates = [`${productName}.exe`, "cogx.exe"];
  const binaryName = candidates.find((name) => existsSync(join(releaseDirectory, name)));
  if (binaryName === undefined) {
    throw new Error(`未找到 Windows 可执行文件：${candidates.join(" 或 ")}`);
  }
  const sourcePath = join(releaseDirectory, binaryName);
  const zipPath = archivePath(`${productName}-${version}-windows-x64.zip`);
  await Bun.Archive.write(zipPath, { [`${productName}.exe`]: Bun.file(sourcePath) });
  writeChecksum(zipPath);
  printReleaseHint(zipPath);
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
  writeChecksum(zipPath);
  printReleaseHint(zipPath);
  console.info(`\nmacOS 分发包：${zipPath}`);
  console.info(
    "提示：未做 Apple 公证；其他机器解压后首次打开需到“系统设置 → 隐私与安全性”点“仍要打开”，或执行 xattr -dr com.apple.quarantine /Applications/CogX.app。",
  );
}

// 先执行 Tauri 发布构建，再按当前系统输出分发 zip。
async function main() {
  run(BUN, ["run", "tauri", "build"]);
  resetDist();
  if (process.platform === "darwin") {
    packageMacos();
    return;
  }
  if (process.platform === "win32") {
    await packageWindows();
    return;
  }
  throw new Error(`不支持的打包平台：${process.platform}`);
}

await main();
