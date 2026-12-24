// 启动阶段名映射：把阶段标识转成当前语言文案，未知阶段原样返回。

/// 组件传入的翻译函数签名：只需要按 key 与命名参数取文案。
export type PhaseTranslate = (key: string, named?: Record<string, unknown>) => string;

// 启动阶段文案：已知阶段查字典，未知阶段保留原始标识。
export function phaseText(phase: string, t: PhaseTranslate): string {
  if (phase === "token_ready") {
    return t("phase.token_ready");
  }
  if (phase === "plugin_api_ready") {
    return t("phase.plugin_api_ready");
  }
  if (phase === "page_ready") {
    return t("phase.page_ready");
  }
  return phase;
}
