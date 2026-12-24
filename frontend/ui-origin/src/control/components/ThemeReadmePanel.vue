<script setup lang="ts">
// 主题 / UI 说明书面板：用 Shadow DOM 隔离渲染 Markdown 或已清洗 HTML。

import { onMounted, ref, watch } from "vue";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";

const props = defineProps<{ readme: PluginReadme | null }>();

const host = ref<HTMLElement | null>(null);
let shadowRoot: ShadowRoot | null = null;

const shadowStyle = `
  :host { display: block; }
  .readme { color: #1e293b; font-size: 13px; line-height: 1.7; word-break: break-word; }
  .readme h1 { font-size: 16px; font-weight: 600; margin: 0 0 10px; }
  .readme h2 { font-size: 14px; font-weight: 600; margin: 14px 0 6px; }
  .readme p { margin: 0 0 8px; }
  .readme ul, .readme ol { margin: 0 0 8px; padding-left: 20px; }
  .readme code { background: #f1f5f9; border-radius: 4px; padding: 1px 4px; font-size: 12px; }
  .readme pre { background: #0f172a; color: #e2e8f0; padding: 10px; border-radius: 8px; overflow: auto; }
  .readme a { color: #0284c7; text-decoration: underline; }
`;

function ensureShadow(): ShadowRoot | null {
  if (shadowRoot !== null) {
    return shadowRoot;
  }
  if (host.value === null) {
    return null;
  }
  shadowRoot = host.value.attachShadow({ mode: "open" });
  return shadowRoot;
}

function paint(): void {
  const shadow = ensureShadow();
  if (shadow === null) {
    return;
  }
  if (props.readme === null) {
    shadow.innerHTML = "";
    return;
  }
  shadow.innerHTML = `<style>${shadowStyle}</style><div class="readme">${renderReadmeHtml(props.readme)}</div>`;
}

watch(() => props.readme, paint);
onMounted(paint);
</script>

<template>
  <div ref="host" class="rounded border border-slate-200 bg-slate-50 p-3"></div>
</template>
