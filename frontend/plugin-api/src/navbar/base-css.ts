// 导航栏内置最小样式：空主题时也能正常使用，主题的 navbar CSS 追加在它之后覆盖。

export const NAVBAR_BASE_CSS = `
:host { all: initial; }
.cogx-navbar {
  all: initial;
  display: block;
  position: fixed !important;
  left: 16px !important;
  bottom: 16px !important;
  z-index: 2147483647 !important;
  color: #e2e8f0;
  font: 12px/1.2 system-ui, -apple-system, "Segoe UI", sans-serif;
  text-align: left;
  box-sizing: border-box;
}
.cogx-navbar *, .cogx-navbar *::before, .cogx-navbar *::after { box-sizing: border-box; }
.cogx-navbar-capsule {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding: 6px 8px;
  border-radius: 16px;
  background: rgba(15, 23, 42, 0.92);
  color: #e2e8f0;
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 6px 24px rgba(15, 23, 42, 0.28);
  backdrop-filter: blur(8px);
}
.cogx-navbar-capsule[hidden] { display: none; }
.cogx-navbar-row { display: flex; align-items: center; gap: 4px; }
.cogx-navbar-button {
  all: unset;
  box-sizing: border-box;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border-radius: 8px;
  color: inherit;
  cursor: pointer;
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
.cogx-navbar-button:hover:not(:disabled) { background: rgba(148, 163, 184, 0.24); }
.cogx-navbar-button:disabled { opacity: 0.35; cursor: default; }
.cogx-navbar-address-row { display: flex; align-items: center; gap: 4px; }
.cogx-navbar-address-row[hidden] { display: none; }
.cogx-navbar-address {
  max-width: 280px;
  overflow: hidden;
  white-space: nowrap;
  font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  font-size: 11px;
  color: #cbd5e1;
}
.cogx-navbar-copy { border: 1px solid rgba(148, 163, 184, 0.35); }
.cogx-navbar-copy .cogx-navbar-icon-check { display: none; }
.cogx-navbar-copy.copied { color: #22c55e; border-color: rgba(34, 197, 94, 0.5); }
.cogx-navbar-copy.copied .cogx-navbar-icon-copy { display: none; }
.cogx-navbar-copy.copied .cogx-navbar-icon-check { display: block; }
.cogx-navbar-ball {
  all: unset;
  box-sizing: border-box;
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: 9999px;
  background: rgba(15, 23, 42, 0.92);
  color: #e2e8f0;
  border: 1px solid rgba(255, 255, 255, 0.14);
  box-shadow: 0 6px 24px rgba(15, 23, 42, 0.28);
  cursor: pointer;
}
.cogx-navbar-ball[hidden] { display: none; }
.cogx-navbar-ring {
  width: 14px;
  height: 14px;
  border-radius: 9999px;
  border: 2px solid currentColor;
}
`;
