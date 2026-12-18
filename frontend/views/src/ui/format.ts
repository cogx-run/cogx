// 界面文本格式化工具：字节体积、时间戳与路径文件名。

// 把字节数格式化成易读单位；非法或非正数按 0 B 处理。
export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let index = 0;
  while (value >= 1024 && index < units.length - 1) {
    value /= 1024;
    index += 1;
  }
  if (index === 0) {
    return `${Math.round(value)} B`;
  }
  let digits = 2;
  if (value >= 100) {
    digits = 0;
  } else if (value >= 10) {
    digits = 1;
  }
  return `${value.toFixed(digits)} ${units[index]}`;
}

// 两位补零。
function pad2(value: number): string {
  return value < 10 ? `0${value}` : String(value);
}

// 把 Unix 毫秒时间戳格式化成本地时间；空值显示破折号。
export function formatTime(ms: number | null | undefined): string {
  if (ms === null || ms === undefined || !Number.isFinite(ms) || ms <= 0) {
    return "—";
  }
  const date = new Date(ms);
  const year = date.getFullYear();
  const month = pad2(date.getMonth() + 1);
  const day = pad2(date.getDate());
  const hour = pad2(date.getHours());
  const minute = pad2(date.getMinutes());
  const second = pad2(date.getSeconds());
  return `${year}-${month}-${day} ${hour}:${minute}:${second}`;
}

// 取路径最后一段文件名，兼容 / 与 \ 分隔符。
export function basename(path: string): string {
  const normalized = path.replace(/\\/g, "/");
  const trimmed = normalized.replace(/\/+$/, "");
  const index = trimmed.lastIndexOf("/");
  if (index === -1) {
    return trimmed;
  }
  return trimmed.slice(index + 1);
}
