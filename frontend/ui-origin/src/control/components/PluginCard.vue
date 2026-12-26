<script setup lang="ts">
// 单张作品卡片：图标/占用/权限标签、展开后的配置表单、外观开关与授权区。
// 所有操作通过 emit 交给页面执行，卡片自身不直接调用宿主 API。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import PluginCardDetails from "@src/control/components/PluginCardDetails.vue";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { formatBytes } from "@src/ui/format";
import { textIconInitial } from "@src/ui/icon";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

const props = defineProps<{
  plugin: PluginViewModel;
  expanded: boolean;
  highlighted: boolean;
  cloneWithData: boolean;
  config: PluginConfig | undefined;
  schema: JsonValue | undefined;
  workspaceId: string;
  busy?: boolean;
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

// 图标加载失败时退回中性文字图标，避免展示破图。
const iconFailed = ref(false);
const iconUrl = computed(() => (iconFailed.value ? null : pluginIconUrl(props.plugin)));

// 内置作品来源固定在安装包只读目录，不可删除、卸载或查看源码。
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
  <Card
    :data-plugin-id="plugin.plugin_id"
    class="gap-0 py-4 transition-colors"
    :class="[
      highlighted ? 'border-ring ring-2 ring-ring/30' : '',
      plugin.installed ? '' : 'opacity-70',
    ]"
  >
    <CardContent class="flex flex-col gap-3 px-4">
      <div class="flex flex-wrap items-start justify-between gap-3">
        <button
          type="button"
          class="flex min-w-0 flex-1 items-start gap-3 text-left"
          @click="toggleExpand(plugin)"
        >
          <span
            v-if="iconUrl !== null"
            class="flex size-10 shrink-0 items-center justify-center overflow-hidden rounded-lg bg-muted"
          >
            <img
              :src="iconUrl"
              :alt="plugin.title"
              class="size-10 object-cover"
              @error="iconFailed = true"
            />
          </span>
          <span
            v-else
            class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-muted text-sm font-medium text-muted-foreground"
          >
            {{ textIconInitial(plugin.title) }}
          </span>
          <span class="min-w-0">
            <span class="block truncate text-sm font-medium text-foreground">
              {{ plugin.title }}
            </span>
            <span class="block truncate text-xs text-muted-foreground">
              {{ plugin.plugin_id }} · v{{ plugin.version }} · {{ plugin.source }}
            </span>
            <span class="block truncate text-xs text-muted-foreground">
              {{
                t("workspacePlugins.diskUsage", {
                  code: formatBytes(plugin.code_bytes),
                  data: formatBytes(plugin.data_bytes),
                })
              }}
            </span>
          </span>
        </button>
        <div class="flex shrink-0 flex-wrap items-center gap-1.5">
          <Badge v-if="!plugin.installed" variant="secondary">
            {{ t("workspacePlugins.tagNoCode") }}
          </Badge>
          <Badge v-if="isBuiltIn(plugin)" variant="outline">
            {{ t("workspacePlugins.tagBuiltIn") }}
          </Badge>
          <Badge v-if="plugin.authorized_network" variant="destructive">
            {{ t("workspacePlugins.tagNetwork") }}
          </Badge>
          <Badge v-if="plugin.authorized_workspace" variant="outline">
            {{ t("workspacePlugins.tagWorkspace") }}
          </Badge>
          <Badge :variant="plugin.favorited ? 'default' : 'secondary'">
            {{
              plugin.favorited
                ? t("workspacePlugins.tagFavorited")
                : t("workspacePlugins.tagUnfavorited")
            }}
          </Badge>
          <Badge :variant="plugin.enabled ? 'outline' : 'secondary'">
            {{ plugin.enabled ? t("workspacePlugins.enabled") : t("workspacePlugins.disabled") }}
          </Badge>
          <Badge v-if="plugin.running" variant="default">
            {{ t("workspacePlugins.tagRunning") }}
          </Badge>
        </div>
      </div>
      <p v-if="plugin.description" class="text-sm text-muted-foreground">
        {{ plugin.description }}
      </p>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="plugin.installed"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="setFavorite(plugin)"
        >
          {{ plugin.favorited ? t("workspacePlugins.unfavorite") : t("workspacePlugins.favorite") }}
        </Button>
        <Button
          v-if="plugin.favorited || isBuiltIn(plugin)"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="setEnabled(plugin, !plugin.enabled)"
        >
          {{ plugin.enabled ? t("workspacePlugins.disable") : t("workspacePlugins.enable") }}
        </Button>
        <Button
          v-if="plugin.installed && !plugin.running"
          size="sm"
          :disabled="busy"
          @click="open(plugin)"
        >
          {{ plugin.enabled ? t("workspacePlugins.open") : t("workspacePlugins.enableAndOpen") }}
        </Button>
        <Button
          v-else-if="plugin.installed"
          variant="destructive"
          size="sm"
          :disabled="busy"
          @click="close(plugin)"
        >
          {{ t("workspacePlugins.close") }}
        </Button>
        <Button
          v-if="plugin.installed"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="openReadme(plugin)"
        >
          {{ t("workspacePlugins.infoAction") }}
        </Button>
        <Button
          v-if="plugin.installed"
          variant="outline"
          size="sm"
          :disabled="busy"
          @click="toggleExpand(plugin)"
        >
          {{ expanded ? t("workspacePlugins.collapseAction") : t("workspacePlugins.expandAction") }}
        </Button>
      </div>
      <template v-if="plugin.installed && expanded">
        <PluginCardDetails
          :plugin="plugin"
          :config="config"
          :schema="schema"
          :clone-with-data="cloneWithData"
          :workspace-id="workspaceId"
          :busy="busy"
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
    </CardContent>
  </Card>
</template>
