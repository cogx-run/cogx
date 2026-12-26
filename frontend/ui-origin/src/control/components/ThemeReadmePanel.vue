<script setup lang="ts">
// 主题 / UI 说明书面板：用 Shadow DOM 隔离渲染 Markdown 或已清洗 HTML。

import { onMounted, ref, watch } from "vue";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import { renderReadmeHtml } from "@src/control/components/plugin-readme";
import { Card, CardContent } from "@src/components/ui/card";

const props = defineProps<{ readme: PluginReadme | null }>();

const host = ref<HTMLElement | null>(null);
let shadowRoot: ShadowRoot | null = null;

const shadowStyle = `
  :host { display: block; }
  .readme { color: var(--foreground); font-size: var(--font-size-sm); line-height: 1.7; word-break: break-word; }
  .readme h1 { font-size: var(--font-size-lg); font-weight: 600; margin: 0 0 10px; }
  .readme h2 { font-size: var(--font-size-base); font-weight: 600; margin: 14px 0 6px; }
  .readme p { margin: 0 0 8px; }
  .readme ul, .readme ol { margin: 0 0 8px; padding-left: 20px; }
  .readme code { background: var(--muted); border-radius: var(--radius-sm); padding: 1px 4px; font-size: var(--font-size-xs); }
  .readme pre { background: var(--muted); color: var(--foreground); padding: 10px; border-radius: var(--radius-md); overflow: auto; }
  .readme a { color: var(--primary); text-decoration: underline; }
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
  <Card class="gap-0 bg-muted/30 py-4">
    <CardContent class="px-4">
      <div ref="host"></div>
    </CardContent>
  </Card>
</template>
