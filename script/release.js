/**
 * 发布入口：以根 package.json 的 version 推送 main、创建并推送 v<version> tag，
 * 触发 GitHub Actions 自动构建并发布 Release。
 * 要求当前在 main 分支、工作区干净、同名 tag 在本地与远端都不存在；只负责触发，不等待远端构建完成。
 *
 * 运行：bun run release
 */

import { spawnSync } from "node:child_process";
import { ROOT } from "./lib/env.js";
import { readBaseVersion } from "./lib/version.js";

// 执行只读 git 命令并返回去掉首尾空白的标准输出；失败直接抛错。
function gitOutput(args) {
  const result = spawnSync("git", args, { cwd: ROOT, encoding: "utf8" });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    const detail = (result.stderr ?? "").trim();
    throw new Error(detail.length > 0 ? detail : `git ${args.join(" ")} 失败`);
  }
  return (result.stdout ?? "").trim();
}

// 执行会改动引用的 git 命令并继承终端输出；失败直接抛错。
function gitRun(args) {
  console.info(`> git ${args.join(" ")}`);
  const result = spawnSync("git", args, { cwd: ROOT, stdio: "inherit" });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    throw new Error(`git ${args.join(" ")} 失败（退出码 ${result.status ?? "未知"}）`);
  }
}

// 从 origin 地址解析 GitHub 的 owner/repo，用于打印 Actions 与 Release 链接；无法解析时返回 null。
function githubSlug() {
  const result = spawnSync("git", ["remote", "get-url", "origin"], {
    cwd: ROOT,
    encoding: "utf8",
  });
  if (result.status !== 0) {
    return null;
  }
  const url = (result.stdout ?? "").trim();
  const match = url.match(/github\.com[:/]([^/]+\/[^/]+?)(?:\.git)?$/);
  if (match === null) {
    return null;
  }
  return match[1];
}

function main() {
  const version = readBaseVersion();
  const tag = `v${version}`;
  if (gitOutput(["status", "--porcelain"]).length > 0) {
    throw new Error("工作区有未提交改动，请先提交并推送 main 后再发布。");
  }
  const branch = gitOutput(["branch", "--show-current"]);
  if (branch !== "main") {
    throw new Error(`请在 main 分支发布，当前分支：${branch.length > 0 ? branch : "分离头指针"}`);
  }
  if (gitOutput(["tag", "--list", tag]).length > 0) {
    throw new Error(`本地已存在 tag ${tag}，不能重复发布。`);
  }
  if (gitOutput(["ls-remote", "--tags", "origin", `refs/tags/${tag}`]).length > 0) {
    throw new Error(`远端已存在 tag ${tag}，不能重复发布。`);
  }
  gitRun(["push", "origin", "main"]);
  gitRun(["tag", tag]);
  gitRun(["push", "origin", tag]);
  const slug = githubSlug();
  if (slug === null) {
    console.info(`\n已推送 tag ${tag}，GitHub Actions 将自动构建并发布 Release。`);
    return;
  }
  console.info(`\nRelease 工作流：https://github.com/${slug}/actions/workflows/release.yml`);
  console.info(`发布页面：https://github.com/${slug}/releases/tag/${tag}`);
}

try {
  main();
} catch (error) {
  console.error(`发布失败：${error instanceof Error ? error.message : String(error)}`);
  process.exitCode = 1;
}
