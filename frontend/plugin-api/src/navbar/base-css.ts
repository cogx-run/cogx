// 导航栏内置最小样式：中性亮色自包含默认外观，主题的导航栏 CSS 追加在它之后覆盖。

export const NAVBAR_BASE_CSS = `
:host { all: initial; }
.cogx-navbar {
  all: initial;
  display: block;
  position: fixed !important;
  left: 6px !important;
  bottom: 6px !important;
  z-index: 2147483647 !important;
  color: var(--foreground, #0a0a0a);
  font: var(--font-size-xs, 12px)/var(--line-height-xs, 16px) var(--font-sans, system-ui, -apple-system, "Segoe UI", sans-serif);
  text-align: left;
  box-sizing: border-box;
}
.cogx-navbar *, .cogx-navbar *::before, .cogx-navbar *::after { box-sizing: border-box; }
.cogx-navbar-capsule {
  display: flex;
  flex-direction: column;
  gap: var(--spacing-xs, 4px);
  padding: var(--spacing-xs, 4px) var(--spacing-sm, 8px);
  border-radius: var(--radius-xl, 14px);
  background: var(--popover, #ffffff);
  color: var(--popover-foreground, #0a0a0a);
  border: 1px solid var(--border, #e5e5e5);
  box-shadow: 0 6px 24px color-mix(in srgb, var(--foreground, #0a0a0a) 12%, transparent);
  transform-origin: left bottom;
  animation: cogx-navbar-expand 170ms cubic-bezier(0.2, 0.8, 0.2, 1);
}
.cogx-navbar-capsule[hidden] { display: none; }
@keyframes cogx-navbar-expand {
  from { opacity: 0; transform: translateY(6px) scale(0.94); }
  to { opacity: 1; transform: translateY(0) scale(1); }
}
.cogx-navbar-row { display: flex; align-items: center; gap: var(--spacing-xs, 4px); }
.cogx-navbar-button {
  all: unset;
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm, 6px);
  color: inherit;
  cursor: pointer;
  transition: transform 160ms ease, opacity 160ms ease, filter 160ms ease;
}
.cogx-navbar-button svg {
  display: block;
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.cogx-navbar-button:hover:not(:disabled) { transform: scale(1.08); opacity: 0.88; filter: drop-shadow(0 3px 8px color-mix(in srgb, var(--foreground, #0a0a0a) 22%, transparent)); }
.cogx-navbar-button:disabled { opacity: 0.35; cursor: default; }
.cogx-navbar-address-row { display: flex; align-items: center; gap: var(--spacing-xs, 4px); }
.cogx-navbar-address-row[hidden] { display: none; }
.cogx-navbar-address {
  max-width: 280px;
  overflow: hidden;
  white-space: nowrap;
  font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
  font-size: 11px;
  color: var(--muted-foreground, #737373);
}
.cogx-navbar-copy { border: 1px solid var(--border, #e5e5e5); }
.cogx-navbar-copy .cogx-navbar-icon-check { display: none; }
.cogx-navbar-copy.copied { color: var(--primary, #171717); border-color: var(--ring, #a1a1a1); }
.cogx-navbar-copy.copied .cogx-navbar-icon-copy { display: none; }
.cogx-navbar-copy.copied .cogx-navbar-icon-check { display: block; }
.cogx-navbar-trigger {
  all: unset;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--popover, #ffffff);
  color: var(--popover-foreground, #0a0a0a);
  border: 1px solid var(--border, #e5e5e5);
  box-shadow: 0 4px 16px color-mix(in srgb, var(--foreground, #0a0a0a) 14%, transparent);
  cursor: pointer;
  transform-origin: left bottom;
  animation: cogx-navbar-trigger-in 150ms ease-out;
}
.cogx-navbar-trigger[hidden] { display: none; }
@keyframes cogx-navbar-trigger-in {
  from { opacity: 0; transform: scale(0.88); }
  to { opacity: 1; transform: scale(1); }
}
.cogx-navbar-trigger svg {
  display: block;
  width: 14px;
  height: 14px;
  fill: none;
  stroke: currentColor;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
`;
