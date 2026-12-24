<script setup lang="ts">
// 单张插件卡片：图标/占用/权限标签、展开后的配置表单、外观开关与授权区。
// 所有操作通过 emit 交给页面执行，卡片自身不直接调用宿主 API。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import PluginCardDetails from "@src/control/components/PluginCardDetails.vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { formatBytes } from "@src/ui/format";
import { hashPluginIconColor, textIconInitial } from "@src/ui/icon";

const props = defineProps<{
  plugin: PluginViewModel;
  expanded: boolean;
  highlighted: boolean;
  cloneWithData: boolean;
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  workspaceId: string;
}>();

const emit = defineEmits<{
  toggle: [];
  favorite: [];
  "set-enabled": [enabled: boolean];
  open: [];
  close: [];
  readme: [];
  "auto-reload": [enabled: boolean];
  navbar: [value: boolean];
  "open-with-workspace": [value: boolean];
  "default-mode": [mode: string];
  "clone-with-data": [checked: boolean];
  clone: [];
  "source-dir": [];
  delete: [];
  "save-config": [payload: { key: string; value: JsonValue }];
}>();

const { t } = useI18n();

// 图标加载失败时退回文字图标，避免展示破图。
const iconFailed = ref(false);
const iconUrl = computed(() => (iconFailed.value ? null : pluginIconUrl(props.plugin)));

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

function toggleExpand(plugin: PluginViewModel): void {
  void plugin;
  emit("toggle");
}

function setFavorite(plugin: PluginViewModel): void {
  void plugin;
  emit("favorite");
}

function setEnabled(plugin: PluginViewModel, enabled: boolean): void {
  void plugin;
  emit("set-enabled", enabled);
}

function open(plugin: PluginViewModel): void {
  void plugin;
  emit("open");
}

function close(plugin: PluginViewModel): void {
  void plugin;
  emit("close");
}

function openReadme(plugin: PluginViewModel): void {
  void plugin;
  emit("readme");
}
</script>

<template>
  <div
    :data-plugin-id="plugin.plugin_id"
    class="flex flex-col gap-2 rounded border border-slate-200 bg-slate-50/70 p-3"
    :class="[highlighted ? 'ring-2 ring-sky-400' : '', plugin.installed ? '' : 'opacity-70']"
  >
    <div class="flex flex-wrap items-start justify-between gap-2">
      <button
        type="button"
        class="flex min-w-0 flex-1 items-start gap-2 text-left"
        @click="toggleExpand(plugin)"
      >
        <span
          v-if="iconUrl !== null"
          class="flex h-9 w-9 shrink-0 items-center justify-center overflow-hidden rounded bg-white"
        >
          <img
            :src="iconUrl"
            :alt="plugin.title"
            class="h-9 w-9 object-cover"
            @error="iconFailed = true"
          />
        </span>
        <span
          v-else
          class="flex h-9 w-9 shrink-0 items-center justify-center rounded text-sm font-semibold text-white"
          :style="{ backgroundColor: hashPluginIconColor(plugin.plugin_id) }"
        >
          {{ textIconInitial(plugin.title) }}
        </span>
        <span class="min-w-0">
          <span class="block truncate text-xs font-medium text-slate-900">
            {{ plugin.title }}
          </span>
          <span class="block truncate text-[11px] text-slate-500">
            {{ plugin.plugin_id }} · v{{ plugin.version }} · {{ plugin.source }}
          </span>
          <span class="block truncate text-[11px] text-slate-500">
            {{
              t("workspacePlugins.diskUsage", {
                code: formatBytes(plugin.code_bytes),
                data: formatBytes(plugin.data_bytes),
              })
            }}
          </span>
        </span>
      </button>
      <div class="flex shrink-0 flex-wrap items-center gap-1">
        <span
          v-if="!plugin.installed"
          class="rounded bg-slate-200 px-1.5 py-0.5 text-[10px] text-slate-600"
        >
          {{ t("workspacePlugins.tagNoCode") }}
        </span>
        <span
          v-if="isBuiltIn(plugin)"
          class="rounded bg-indigo-100 px-1.5 py-0.5 text-[10px] text-indigo-700"
        >
          {{ t("workspacePlugins.tagBuiltIn") }}
        </span>
        <span
          v-if="plugin.authorized_network"
          class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
        >
          {{ t("workspacePlugins.tagNetwork") }}
        </span>
        <span
          v-if="plugin.authorized_workspace"
          class="rounded bg-purple-100 px-1.5 py-0.5 text-[10px] text-purple-700"
        >
          {{ t("workspacePlugins.tagWorkspace") }}
        </span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="plugin.favorited ? 'bg-sky-100 text-sky-700' : 'bg-slate-200 text-slate-600'"
        >
          {{
            plugin.favorited
              ? t("workspacePlugins.tagFavorited")
              : t("workspacePlugins.tagUnfavorited")
          }}
        </span>
        <span
          class="rounded px-1.5 py-0.5 text-[10px]"
          :class="
            plugin.enabled ? 'bg-emerald-100 text-emerald-700' : 'bg-slate-200 text-slate-600'
          "
        >
          {{ plugin.enabled ? t("workspacePlugins.enabled") : t("workspacePlugins.disabled") }}
        </span>
        <span
          v-if="plugin.running"
          class="rounded bg-amber-100 px-1.5 py-0.5 text-[10px] text-amber-700"
        >
          {{ t("workspacePlugins.tagRunning") }}
        </span>
      </div>
    </div>
    <p v-if="plugin.description" class="text-xs text-slate-600">{{ plugin.description }}</p>
    <div class="flex flex-wrap items-center gap-1.5">
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="setFavorite(plugin)"
      >
        {{ plugin.favorited ? t("workspacePlugins.unfavorite") : t("workspacePlugins.favorite") }}
      </button>
      <button
        v-if="plugin.favorited || isBuiltIn(plugin)"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="setEnabled(plugin, !plugin.enabled)"
      >
        {{ plugin.enabled ? t("workspacePlugins.disable") : t("workspacePlugins.enable") }}
      </button>
      <button
        v-if="plugin.installed && !plugin.running"
        type="button"
        class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
        @click="open(plugin)"
      >
        {{ plugin.enabled ? t("workspacePlugins.open") : t("workspacePlugins.enableAndOpen") }}
      </button>
      <button
        v-else-if="plugin.installed"
        type="button"
        class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
        @click="close(plugin)"
      >
        {{ t("workspacePlugins.close") }}
      </button>
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="openReadme(plugin)"
      >
        {{ t("workspacePlugins.infoAction") }}
      </button>
      <button
        v-if="plugin.installed"
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="toggleExpand(plugin)"
      >
        {{ expanded ? t("workspacePlugins.collapseAction") : t("workspacePlugins.expandAction") }}
      </button>
    </div>
    <template v-if="plugin.installed && expanded">
      <PluginCardDetails
        :plugin="plugin"
        :config="config"
        :schema="schema"
        :clone-with-data="cloneWithData"
        :workspace-id="workspaceId"
        @save-config="emit('save-config', $event)"
        @auto-reload="emit('auto-reload', $event)"
        @navbar="emit('navbar', $event)"
        @open-with-workspace="emit('open-with-workspace', $event)"
        @default-mode="emit('default-mode', $event)"
        @clone-with-data="emit('clone-with-data', $event)"
        @clone="emit('clone')"
        @source-dir="emit('source-dir')"
        @delete="emit('delete')"
      />
    </template>
  </div>
</template>
