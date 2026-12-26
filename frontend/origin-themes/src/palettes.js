// 内置 origin 主题配方：每款主题只定义一个主色调（OKLCH 色相与彩度），
// 其余语义色、表面色、边框与图表色全部由主色在构建期推导，保证亮暗两套风格统一。

/// 主题主色定义：hue 为 OKLCH 色相，chroma 为主色彩度，lightPrimaryL / darkPrimaryL 为主色明度。
export const THEME_PALETTES = [
  {
    key: "origin",
    lightTitle: "素笺白",
    darkTitle: "玄墨夜",
    lightDescription: "带一点冷墨底色的中性亮色主题",
    darkDescription: "深墨蓝调的中性暗色主题",
    hue: 250,
    chroma: 0.01,
    lightPrimaryL: 0.22,
    darkPrimaryL: 0.92,
  },
  {
    key: "red",
    lightTitle: "朱砂",
    darkTitle: "绛夜",
    lightDescription: "朱砂红主色的克制亮色主题",
    darkDescription: "绛红微光般的深色主题",
    hue: 25,
    chroma: 0.15,
    lightPrimaryL: 0.5,
    darkPrimaryL: 0.72,
  },
  {
    key: "orange",
    lightTitle: "琥珀",
    darkTitle: "暮橙",
    lightDescription: "琥珀暖橙主色的亮色主题",
    darkDescription: "暮色琥珀般的暗色主题",
    hue: 55,
    chroma: 0.14,
    lightPrimaryL: 0.56,
    darkPrimaryL: 0.78,
  },
  {
    key: "yellow",
    lightTitle: "鎏金",
    darkTitle: "流萤",
    lightDescription: "香槟鎏金主色的亮色主题",
    darkDescription: "流萤暖光般的暗色主题",
    hue: 90,
    chroma: 0.12,
    lightPrimaryL: 0.68,
    darkPrimaryL: 0.84,
  },
  {
    key: "green",
    lightTitle: "青瓷",
    darkTitle: "松影",
    lightDescription: "青瓷松绿主色的亮色主题",
    darkDescription: "松影沉静的暗色主题",
    hue: 155,
    chroma: 0.1,
    lightPrimaryL: 0.48,
    darkPrimaryL: 0.74,
  },
  {
    key: "cyan",
    lightTitle: "湖蓝",
    darkTitle: "沧海",
    lightDescription: "湖蓝青碧主色的亮色主题",
    darkDescription: "沧海深邃的暗色主题",
    hue: 215,
    chroma: 0.1,
    lightPrimaryL: 0.54,
    darkPrimaryL: 0.78,
  },
  {
    key: "blue",
    lightTitle: "靛青",
    darkTitle: "深靛",
    lightDescription: "靛青群蓝主色的亮色主题",
    darkDescription: "深靛沉静的暗色主题",
    hue: 265,
    chroma: 0.13,
    lightPrimaryL: 0.48,
    darkPrimaryL: 0.74,
  },
  {
    key: "purple",
    lightTitle: "紫檀",
    darkTitle: "暮紫",
    lightDescription: "紫檀暮色主色的亮色主题",
    darkDescription: "暮紫幽深的暗色主题",
    hue: 315,
    chroma: 0.12,
    lightPrimaryL: 0.5,
    darkPrimaryL: 0.76,
  },
];

// OKLCH 转线性 sRGB，用于构建期生成颜色与对比度校验。
function oklchToLinearSrgb(lightness, chroma, hue) {
  const hueRadians = (hue * Math.PI) / 180;
  const a = chroma * Math.cos(hueRadians);
  const b = chroma * Math.sin(hueRadians);
  const l = lightness + 0.3963377774 * a + 0.2158037573 * b;
  const m = lightness - 0.1055613458 * a - 0.0638541728 * b;
  const s = lightness - 0.0894841775 * a - 1.291485548 * b;
  const l3 = l ** 3;
  const m3 = m ** 3;
  const s3 = s ** 3;
  return [
    4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
    -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
    -0.0041960863 * l3 - 0.7034186147 * m3 + 1.707614701 * s3,
  ];
}

function linearToSrgb(value) {
  const clamped = Math.min(1, Math.max(0, value));
  if (clamped <= 0.0031308) {
    return clamped * 12.92;
  }
  return 1.055 * clamped ** (1 / 2.4) - 0.055;
}

// 把 OKLCH 转成 sRGB 十六进制；超出色域时逐步降低彩度，尽量保留明度与色相。
export function oklchToHex(lightness, chroma, hue) {
  let currentChroma = chroma;
  let linear = oklchToLinearSrgb(lightness, currentChroma, hue);
  for (let attempt = 0; attempt < 24; attempt += 1) {
    const inGamut = linear.every((channel) => channel >= -0.0005 && channel <= 1.0005);
    if (inGamut) {
      break;
    }
    currentChroma *= 0.9;
    linear = oklchToLinearSrgb(lightness, currentChroma, hue);
  }
  const channels = linear.map((channel) => Math.round(linearToSrgb(channel) * 255));
  return `#${channels.map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
}

function relativeLuminance(hex) {
  const normalized = hex.replace("#", "");
  const channels = [0, 2, 4].map((offset) => {
    const value = Number.parseInt(normalized.slice(offset, offset + 2), 16) / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * channels[0] + 0.7152 * channels[1] + 0.0722 * channels[2];
}

function contrastRatio(foreground, background) {
  const left = relativeLuminance(foreground);
  const right = relativeLuminance(background);
  const lighter = Math.max(left, right);
  const darker = Math.min(left, right);
  return (lighter + 0.05) / (darker + 0.05);
}

// 根据背景亮度挑选白色或深墨色前景，保证主色按钮文字对比度。
function pickForeground(backgroundHex, hue, chroma) {
  const white = "#fafafa";
  const ink = oklchToHex(0.16, chroma * 0.2, hue);
  return contrastRatio(white, backgroundHex) >= contrastRatio(ink, backgroundHex) ? white : ink;
}

// 生成亮色主题：近白微染色背景 + 主色强调，表面色与边框都带主色色相。
export function buildLightColors(palette) {
  const { hue, chroma } = palette;
  const background = oklchToHex(0.985, chroma * 0.16, hue);
  const foreground = oklchToHex(0.17, chroma * 0.22, hue);
  const primary = oklchToHex(palette.lightPrimaryL, chroma, hue);
  const primaryForeground = pickForeground(primary, hue, chroma);
  const secondary = oklchToHex(0.94, chroma * 0.14, hue);
  const secondaryForeground = oklchToHex(0.29, chroma * 0.35, hue);
  const muted = oklchToHex(0.955, chroma * 0.1, hue);
  const mutedForeground = oklchToHex(0.45, chroma * 0.14, hue);
  const accent = oklchToHex(0.93, chroma * 0.2, hue);
  const accentForeground = oklchToHex(0.27, chroma * 0.38, hue);
  const destructive = oklchToHex(0.52, 0.18, 25);
  const border = oklchToHex(0.9, chroma * 0.12, hue);
  const input = oklchToHex(0.9, chroma * 0.12, hue);
  const ring = oklchToHex(0.6, chroma * 0.75, hue);
  const sidebar = oklchToHex(0.972, chroma * 0.13, hue);
  const sidebarPrimaryForeground = pickForeground(primary, hue, chroma);
  const chart1 = oklchToHex(0.62, chroma * 0.7, hue);
  const chart2 = oklchToHex(0.56, chroma * 0.9, hue + 12);
  const chart3 = oklchToHex(0.5, chroma, hue - 12);
  const chart4 = oklchToHex(0.44, chroma * 0.85, hue + 24);
  const chart5 = oklchToHex(0.38, chroma * 0.7, hue - 24);
  return {
    background,
    foreground,
    card: oklchToHex(0.995, chroma * 0.06, hue),
    "card-foreground": foreground,
    popover: oklchToHex(0.995, chroma * 0.06, hue),
    "popover-foreground": foreground,
    primary,
    "primary-foreground": primaryForeground,
    secondary,
    "secondary-foreground": secondaryForeground,
    muted,
    "muted-foreground": mutedForeground,
    accent,
    "accent-foreground": accentForeground,
    destructive,
    border,
    input,
    ring,
    "chart-1": chart1,
    "chart-2": chart2,
    "chart-3": chart3,
    "chart-4": chart4,
    "chart-5": chart5,
    sidebar,
    "sidebar-foreground": foreground,
    "sidebar-primary": primary,
    "sidebar-primary-foreground": sidebarPrimaryForeground,
    "sidebar-accent": accent,
    "sidebar-accent-foreground": accentForeground,
    "sidebar-border": border,
    "sidebar-ring": ring,
  };
}

// 生成暗色主题：深色微染色背景 + 提亮主色，保持与亮色主题同一色相气质。
export function buildDarkColors(palette) {
  const { hue, chroma } = palette;
  const background = oklchToHex(0.145, chroma * 0.22, hue);
  const foreground = oklchToHex(0.95, chroma * 0.06, hue);
  const primary = oklchToHex(palette.darkPrimaryL, chroma * 0.95, hue);
  const primaryForeground = pickForeground(primary, hue, chroma);
  const card = oklchToHex(0.19, chroma * 0.2, hue);
  const secondary = oklchToHex(0.26, chroma * 0.18, hue);
  const secondaryForeground = oklchToHex(0.93, chroma * 0.06, hue);
  const muted = oklchToHex(0.25, chroma * 0.14, hue);
  const mutedForeground = oklchToHex(0.72, chroma * 0.1, hue);
  const accent = oklchToHex(0.3, chroma * 0.28, hue);
  const accentForeground = oklchToHex(0.95, chroma * 0.05, hue);
  const destructive = oklchToHex(0.72, 0.17, 25);
  const border = oklchToHex(0.31, chroma * 0.16, hue);
  const input = oklchToHex(0.31, chroma * 0.16, hue);
  const ring = oklchToHex(0.72, chroma * 0.75, hue);
  const sidebar = oklchToHex(0.17, chroma * 0.2, hue);
  const sidebarPrimaryForeground = pickForeground(primary, hue, chroma);
  const chart1 = oklchToHex(0.78, chroma * 0.7, hue);
  const chart2 = oklchToHex(0.72, chroma * 0.9, hue + 12);
  const chart3 = oklchToHex(0.66, chroma, hue - 12);
  const chart4 = oklchToHex(0.6, chroma * 0.85, hue + 24);
  const chart5 = oklchToHex(0.54, chroma * 0.7, hue - 24);
  return {
    background,
    foreground,
    card,
    "card-foreground": foreground,
    popover: card,
    "popover-foreground": foreground,
    primary,
    "primary-foreground": primaryForeground,
    secondary,
    "secondary-foreground": secondaryForeground,
    muted,
    "muted-foreground": mutedForeground,
    accent,
    "accent-foreground": accentForeground,
    destructive,
    border,
    input,
    ring,
    "chart-1": chart1,
    "chart-2": chart2,
    "chart-3": chart3,
    "chart-4": chart4,
    "chart-5": chart5,
    sidebar,
    "sidebar-foreground": foreground,
    "sidebar-primary": primary,
    "sidebar-primary-foreground": sidebarPrimaryForeground,
    "sidebar-accent": accent,
    "sidebar-accent-foreground": accentForeground,
    "sidebar-border": border,
    "sidebar-ring": ring,
  };
}

/// 中性主题（origin-light / origin-dark）的亮暗颜色，用于基础样式默认基调。
export const NEUTRAL_PALETTE = {
  key: "origin",
  lightTitle: THEME_PALETTES[0].lightTitle,
  darkTitle: THEME_PALETTES[0].darkTitle,
  lightDescription: THEME_PALETTES[0].lightDescription,
  darkDescription: THEME_PALETTES[0].darkDescription,
  light: buildLightColors(THEME_PALETTES[0]),
  dark: buildDarkColors(THEME_PALETTES[0]),
};

/// 生成主题 CSS 时变量声明的固定顺序。
export const COLOR_VARIABLE_ORDER = [
  "background",
  "foreground",
  "card",
  "card-foreground",
  "popover",
  "popover-foreground",
  "primary",
  "primary-foreground",
  "secondary",
  "secondary-foreground",
  "muted",
  "muted-foreground",
  "accent",
  "accent-foreground",
  "destructive",
  "border",
  "input",
  "ring",
  "chart-1",
  "chart-2",
  "chart-3",
  "chart-4",
  "chart-5",
  "sidebar",
  "sidebar-foreground",
  "sidebar-primary",
  "sidebar-primary-foreground",
  "sidebar-accent",
  "sidebar-accent-foreground",
  "sidebar-border",
  "sidebar-ring",
];
