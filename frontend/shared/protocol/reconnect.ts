// 传输层断线重连退避：200ms 起步逐次翻倍、封顶 5 秒，叠加 ±20% 抖动。

const RECONNECT_BASE_MS = 200;
const RECONNECT_MAX_MS = 5000;

// 计算第 attempt 次重连的延迟毫秒数；randomValue 取 0–1，便于测试注入。
export function computeReconnectDelay(
  attempt: number,
  randomValue: number = Math.random(),
): number {
  const safeAttempt = attempt > 0 ? attempt : 0;
  const base = Math.min(RECONNECT_BASE_MS * Math.pow(2, safeAttempt), RECONNECT_MAX_MS);
  const finiteRandom = Number.isFinite(randomValue) ? randomValue : 0.5;
  const clampedRandom = Math.min(Math.max(finiteRandom, 0), 1);
  const jitter = 0.8 + clampedRandom * 0.4;
  const delay = Math.round(base * jitter);
  return Math.min(delay, RECONNECT_MAX_MS);
}
