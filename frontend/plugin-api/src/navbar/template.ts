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
      <button type="button" class="cogx-navbar-button" data-cogx-navbar-action="collapse">
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <polyline points="6 9 12 15 18 9"></polyline>
        </svg>
      </button>
    </div>
    <div class="cogx-navbar-address-row" data-cogx-navbar-address-row hidden>
      <span class="cogx-navbar-address" data-cogx-navbar-address></span>
      <button type="button" class="cogx-navbar-button cogx-navbar-copy" data-cogx-navbar-action="copy">
        <svg class="cogx-navbar-icon-copy" viewBox="0 0 24 24" aria-hidden="true">
          <rect x="9" y="9" width="12" height="12" rx="2"></rect>
          <path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"></path>
        </svg>
        <svg class="cogx-navbar-icon-check" viewBox="0 0 24 24" aria-hidden="true">
          <polyline points="20 6 9 17 4 12"></polyline>
        </svg>
      </button>
    </div>
  </div>
  <button type="button" class="cogx-navbar-trigger" data-cogx-navbar-action="expand" hidden>
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <path d="M3 11l19-9-9 19-2-8-8-2z"></path>
    </svg>
  </button>
</div>
`;
