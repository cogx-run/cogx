/**
 * 脚本公共执行器：打印命令、在仓库根目录同步执行，失败时抛出可读错误。
 * 供 builds / checks / typegen / plugin-api 等步骤函数共用，避免各自重复实现。
 */

import { spawnSync } from "node:child_process";
import { ROOT } from "./env.js";

// 同步执行一条命令；非零退出码或启动失败直接抛错，由调用方终止后续步骤。
export function run(command, args, options = {}) {
  const display = [command, ...args].join(" ");
  console.info(`> ${display}`);
  const result = spawnSync(command, args, { cwd: ROOT, stdio: "inherit", ...options });
  if (result.error) {
    throw result.error;
  }
  if (result.status !== 0) {
    const signal = result.signal ? `，信号 ${result.signal}` : "";
    throw new Error(`命令失败（退出码 ${result.status ?? "未知"}${signal}）：${display}`);
  }
}
