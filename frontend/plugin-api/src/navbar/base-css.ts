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
  box-shadow: 0 8px 28px color-mix(in srgb, var(--foreground, #0a0a0a) 16%, transparent);
  transform-origin: left bottom;
  animation: cogx-navbar-expand 170ms cubic-bezier(0.2, 0.8, 0.2, 1);
}
.cogx-navbar-capsule[hidden], .cogx-navbar-trigger[hidden], .cogx-navbar-address-row[hidden] { display: none; }
@keyframes cogx-navbar-expand {
  from { opacity: 0; transform: translateY(6px) scale(0.94); }
  to { opacity: 1; transform: translateY(0) scale(1); }
}
.cogx-navbar-row { display: flex; align-items: center; gap: var(--spacing-xs, 4px); }
.cogx-navbar-button, .cogx-navbar-trigger {
  all: unset;
  box-sizing: border-box;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}
.cogx-navbar-button {
  position: relative;
  z-index: 0;
  display: inline-flex;
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm, 6px);
  color: inherit;
  transition: transform 160ms ease, opacity 160ms ease, filter 160ms ease;
}
.cogx-navbar-button::before, .cogx-navbar-address::before {
  content: "";
  position: absolute;
  inset: 0;
  z-index: -1;
  border-radius: inherit;
  pointer-events: none;
  background:
    linear-gradient(135deg, rgba(255, 255, 255, 0.36), rgba(255, 255, 255, 0) 56%),
    color-mix(in srgb, var(--foreground, #0a0a0a) 6%, transparent);
  box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--foreground, #0a0a0a) 9%, transparent);
  opacity: 0;
  transition: opacity 160ms ease;
}
.cogx-navbar-button svg, .cogx-navbar-trigger svg {
  display: block;
  fill: none;
  stroke: currentColor;
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.cogx-navbar-button svg { width: 15px; height: 15px; }
.cogx-navbar-button:hover:not(:disabled), .cogx-navbar-address:hover {
  z-index: 1;
  transform: translate(-1px, -1px) scale(1.05);
  opacity: 0.9;
  filter: drop-shadow(0 2px 4px color-mix(in srgb, var(--foreground, #0a0a0a) 22%, transparent));
  -webkit-backdrop-filter: blur(12px) saturate(1.2);
  backdrop-filter: blur(12px) saturate(1.2);
}
.cogx-navbar-button:hover:not(:disabled)::before, .cogx-navbar-address:hover::before { opacity: 1; }
.cogx-navbar-button:disabled { opacity: 0.35; cursor: default; }
.cogx-navbar-address-row { position: relative; display: flex; align-items: center; gap: var(--spacing-xs, 4px); }
.cogx-navbar-address {
  all: unset;
  position: relative;
  z-index: 0;
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  max-width: 280px;
  padding: 2px 6px;
  border-radius: var(--radius-sm, 6px);
  cursor: pointer;
  user-select: none;
  -webkit-user-select: none;
  font-family: var(--font-mono, ui-monospace, SFMono-Regular, Menlo, monospace);
  font-size: var(--font-size-2xs, 11px);
  color: var(--muted-foreground, #737373);
  transition: transform 160ms ease, opacity 160ms ease, filter 160ms ease;
}
.cogx-navbar-address-text { overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
.cogx-navbar-copied {
  position: absolute;
  right: 0;
  bottom: calc(100% + 4px);
  padding: 2px 8px;
  border-radius: 999px;
  background: var(--popover, #ffffff);
  color: var(--popover-foreground, #0a0a0a);
  border: 1px solid var(--border, #e5e5e5);
  box-shadow: 0 2px 8px color-mix(in srgb, var(--foreground, #0a0a0a) 18%, transparent);
  font-size: var(--font-size-2xs, 11px);
  line-height: var(--line-height-2xs, 16px);
  white-space: nowrap;
  pointer-events: none;
  animation: cogx-navbar-copied-in 140ms ease-out;
}
.cogx-navbar-copied[hidden] { display: none; }
@keyframes cogx-navbar-copied-in {
  from { opacity: 0; transform: translateY(3px); }
  to { opacity: 1; transform: translateY(0); }
}
.cogx-navbar-trigger {
  display: flex;
  width: 28px;
  height: 28px;
  border-radius: 8px;
  background: var(--popover, #ffffff);
  color: var(--popover-foreground, #0a0a0a);
  border: 1px solid var(--border, #e5e5e5);
  box-shadow: 0 4px 16px color-mix(in srgb, var(--foreground, #0a0a0a) 14%, transparent);
  transform-origin: left bottom;
  animation: cogx-navbar-trigger-in 150ms ease-out;
}
@keyframes cogx-navbar-trigger-in {
  from { opacity: 0; transform: scale(0.88); }
  to { opacity: 1; transform: scale(1); }
}
.cogx-navbar-trigger svg { width: 14px; height: 14px; }
`;
