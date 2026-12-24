// 纯前端主题定时切换：按时间段检查配置并调用主题切换接口；配置只保存在前端本地存储。

/// 单条定时切换规则：start/end 为 HH:MM，区间含 start 不含 end，支持跨午夜。
export interface ThemeScheduleRule {
  start: string;
  end: string;
  theme: string;
}

/// 定时切换配置。
export interface ThemeScheduleConfig {
  enabled: boolean;
  rules: ThemeScheduleRule[];
}

const STORAGE_PREFIX = "cogx.theme-schedule:";
const CHECK_INTERVAL_MS = 30_000;

function storageKey(scope: string): string {
  return `${STORAGE_PREFIX}${scope}`;
}

/// 读取指定作用域的定时配置；无配置或损坏时返回禁用空配置。
export function loadThemeSchedule(scope: string): ThemeScheduleConfig {
  try {
    const raw = window.localStorage.getItem(storageKey(scope));
    if (raw === null) {
      return { enabled: false, rules: [] };
    }
    const parsed = JSON.parse(raw) as unknown;
    if (typeof parsed !== "object" || parsed === null) {
      return { enabled: false, rules: [] };
    }
    const record = parsed as Record<string, unknown>;
    const enabled = record["enabled"] === true;
    const rules: ThemeScheduleRule[] = [];
    if (Array.isArray(record["rules"])) {
      for (const item of record["rules"]) {
        if (typeof item !== "object" || item === null) {
          continue;
        }
        const rule = item as Record<string, unknown>;
        const start = typeof rule["start"] === "string" ? rule["start"] : "";
        const end = typeof rule["end"] === "string" ? rule["end"] : "";
        const theme = typeof rule["theme"] === "string" ? rule["theme"] : "";
        if (isTimeText(start) && isTimeText(end)) {
          rules.push({ start, end, theme });
        }
      }
    }
    return { enabled, rules };
  } catch {
    return { enabled: false, rules: [] };
  }
}

/// 保存指定作用域的定时配置。
export function saveThemeSchedule(scope: string, config: ThemeScheduleConfig): void {
  try {
    window.localStorage.setItem(storageKey(scope), JSON.stringify(config));
  } catch {
    // 本地存储不可用时只保留当前页面会话内的调度。
  }
}

/// 启动定时器：命中规则且主题变化时调用 apply；返回停止函数。
export function startThemeScheduler(
  scope: string,
  apply: (theme: string) => Promise<void>,
): () => void {
  let disposed = false;
  let lastApplied: string | null = null;
  let running = false;

  async function tick(): Promise<void> {
    if (disposed || running) {
      return;
    }
    const config = loadThemeSchedule(scope);
    if (!config.enabled) {
      lastApplied = null;
      return;
    }
    const now = new Date();
    const current = `${pad2(now.getHours())}:${pad2(now.getMinutes())}`;
    const matched = config.rules.find((rule) => inRange(current, rule.start, rule.end));
    if (matched === undefined || matched.theme === lastApplied) {
      return;
    }
    running = true;
    try {
      await apply(matched.theme);
      lastApplied = matched.theme;
    } catch (error) {
      console.error("[cogx] theme schedule apply failed", error);
    } finally {
      running = false;
    }
  }

  void tick();
  const timer = window.setInterval(() => {
    void tick();
  }, CHECK_INTERVAL_MS);
  return () => {
    disposed = true;
    window.clearInterval(timer);
  };
}

function pad2(value: number): string {
  return value.toString().padStart(2, "0");
}

function isTimeText(value: string): boolean {
  return /^\d{2}:\d{2}$/.test(value);
}

// 判断当前时间是否落在 [start, end) 区间；start > end 表示跨午夜。
function inRange(current: string, start: string, end: string): boolean {
  if (start === end) {
    return false;
  }
  if (start < end) {
    return current >= start && current < end;
  }
  return current >= start || current < end;
}
