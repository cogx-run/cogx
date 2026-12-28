// 标签栏布局计算：标签在最大与最小宽度之间自适应缩窄，放不下时预留末尾溢出按钮。

/// 标签最大宽度（逻辑像素）。
export const MAX_TAB_WIDTH = 152;
/// 标签最小宽度：保证标题可读且关闭按钮完整显示。
export const MIN_TAB_WIDTH = 108;
/// 溢出图标按钮宽度。
export const OVERFLOW_TAB_WIDTH = 44;
/// 标签之间的横向间距。
export const TAB_GAP = 2;
/// 标签行左右内边距之和（左右各 6px）。
export const ROW_HORIZONTAL_PADDING = 12;

/// 标签栏一轮布局结果：可见标签、统一标签宽度以及是否显示溢出按钮。
export interface TabsLayout<T extends { id: string }> {
  visibleTabs: T[];
  tabWidth: number;
  overflow: boolean;
}

// 按容器宽度计算标签布局；激活标签被折叠时替换末尾可见项，保证当前页可见。
export function computeTabsLayout<T extends { id: string }>(
  tabs: readonly T[],
  activeId: string | null,
  containerWidth: number,
): TabsLayout<T> {
  const count = tabs.length;
  if (count === 0) {
    return { visibleTabs: [], tabWidth: MAX_TAB_WIDTH, overflow: false };
  }
  const contentWidth = Math.max(0, containerWidth - ROW_HORIZONTAL_PADDING);
  const maxTotal = count * MAX_TAB_WIDTH + (count - 1) * TAB_GAP;
  if (contentWidth >= maxTotal) {
    return { visibleTabs: [...tabs], tabWidth: MAX_TAB_WIDTH, overflow: false };
  }
  const minTotal = count * MIN_TAB_WIDTH + (count - 1) * TAB_GAP;
  if (contentWidth >= minTotal) {
    const tabWidth = Math.floor((contentWidth - (count - 1) * TAB_GAP) / count);
    return { visibleTabs: [...tabs], tabWidth, overflow: false };
  }
  const visibleCount = Math.max(
    0,
    Math.min(
      count - 1,
      Math.floor((contentWidth - OVERFLOW_TAB_WIDTH) / (MIN_TAB_WIDTH + TAB_GAP)),
    ),
  );
  if (visibleCount <= 0) {
    return { visibleTabs: [], tabWidth: MIN_TAB_WIDTH, overflow: true };
  }
  let visibleTabs = tabs.slice(0, visibleCount);
  const activeIndex = tabs.findIndex((tab) => tab.id === activeId);
  const activeTab = activeIndex >= 0 ? tabs[activeIndex] : undefined;
  if (activeIndex >= visibleCount && activeTab !== undefined) {
    visibleTabs = [...tabs.slice(0, visibleCount - 1), activeTab];
  }
  const rawWidth = Math.floor(
    (contentWidth - OVERFLOW_TAB_WIDTH - visibleCount * TAB_GAP) / visibleCount,
  );
  const tabWidth = Math.max(MIN_TAB_WIDTH, Math.min(MAX_TAB_WIDTH, rawWidth));
  return { visibleTabs, tabWidth, overflow: true };
}
