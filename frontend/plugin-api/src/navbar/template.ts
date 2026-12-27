// 导航栏 Shadow DOM 模板：结构由 plugin-api 固定，主题只改样式。

export const NAVBAR_TEMPLATE = `
<div class="cogx-navbar" data-cogx-navbar="true">
  <div class="cogx-navbar-capsule" data-cogx-navbar-capsule>
    <div class="cogx-navbar-row">
      <button type="button" class="cogx-navbar-button" data-cogx-navbar-action="back">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <polyline points="15 18 9 12 15 6"></polyline>
        </svg>
      </button>
      <button type="button" class="cogx-navbar-button" data-cogx-navbar-action="forward">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <polyline points="9 18 15 12 9 6"></polyline>
        </svg>
      </button>
      <button type="button" class="cogx-navbar-button cogx-navbar-reload" data-cogx-navbar-action="reload">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <polyline points="23 4 23 10 17 10"></polyline>
          <path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10"></path>
        </svg>
      </button>
      <button type="button" class="cogx-navbar-button" data-cogx-navbar-action="home">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d="M3 10.5 12 3l9 7.5"></path>
          <path d="M5 9.5V21h14V9.5"></path>
        </svg>
      </button>
      <button type="button" class="cogx-navbar-button" data-cogx-navbar-action="settings">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="12" cy="12" r="3"></circle>
          <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"></path>
        </svg>
      </button>
    </div>
    <div class="cogx-navbar-address-row" data-cogx-navbar-address-row hidden>
      <button type="button" class="cogx-navbar-address" data-cogx-navbar-action="copy-address">
        <span class="cogx-navbar-address-text" data-cogx-navbar-address></span>
      </button>
      <span class="cogx-navbar-copied" data-cogx-navbar-copied hidden></span>
    </div>
  </div>
  <button type="button" class="cogx-navbar-trigger" data-cogx-navbar-action="expand" hidden>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M14.7 6.3a1 1 0 0 0 0 1.4l1.6 1.6a1 1 0 0 0 1.4 0l3.77-3.77a6 6 0 0 1-7.94 7.94l-6.91 6.91a2.12 2.12 0 0 1-3-3l6.91-6.91a6 6 0 0 1 7.94-7.94l-3.76 3.76z"></path>
      <path d="M4 4l4.5 4.5"></path>
      <path d="M19.5 19.5L15 15"></path>
    </svg>
  </button>
</div>
`;
