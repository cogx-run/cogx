<script setup lang="ts">
// 单张插件卡片：图标、标题与状态标签、简介与快捷操作按钮；完整设置与说明书在独立详情窗口。

import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { formatBytes } from "@src/ui/format";
import { useControlStore } from "@src/control/context";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

defineProps<{
  plugin: PluginViewModel;
  busy?: boolean;
  pendingAction?: string;
  update?: { latest_version: string; installed_version: string } | null;
}>();

const emit = defineEmits<{
  install: [];
  update: [];
  uninstall: [];
  "toggle-added": [];
  "set-enabled": [enabled: boolean];
  open: [];
  close: [];
  restart: [];
  "ask-clone": [];
  delete: [];
  detail: [];
}>();

const { t } = useI18n();
const store = useControlStore();

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看代码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

// 只有工作区私有插件允许删除与克隆。
function isPrivate(plugin: PluginViewModel): boolean {
  return plugin.source === "local";
}

// GitHub 源插件允许卸载本机代码并移除工作区登记。
function isGithubSource(plugin: PluginViewModel): boolean {
  return plugin.source.startsWith("github-");
}

// 来源展示名：挂载源与 Github 源显示登记 title，不显示长 source_id。
function sourceLabel(plugin: PluginViewModel): string {
  return store.sourceLabel(plugin.source);
}
</script>

<template>
  <Card
    :data-plugin-id="plugin.plugin_id"
    bem="cogx-plugin-card"
    class="gap-0 border-border/70 bg-card/85 py-0 shadow-sm transition-colors hover:border-primary/30"
    :class="plugin.installed ? '' : 'opacity-70'"
  >
    <div
      class="cogx-plugin-card__status-bar h-1 w-full rounded-t-xl"
      :class="plugin.running ? 'bg-primary' : 'bg-transparent'"
    ></div>
    <CardContent class="flex flex-col gap-3 px-4 pb-4 pt-3">
      <div class="cogx-plugin-card__header flex items-start gap-3">
        <div
          class="cogx-plugin-card__summary flex min-w-0 flex-1 items-start gap-3 rounded-lg p-1 text-left"
        >
          <PluginAvatar
            :icon-url="pluginIconUrl(plugin)"
            :title="plugin.title"
            :seed="plugin.plugin_id"
            size="lg"
          />
          <span class="cogx-plugin-card__meta flex min-w-0 flex-1 flex-col gap-1">
            <span class="cogx-plugin-card__badges flex flex-wrap items-center gap-1.5">
              <span class="cogx-plugin-card__title truncate text-sm font-semibold text-foreground">
                {{ plugin.title }}
              </span>
              <Badge v-if="plugin.running" variant="default">
                {{ t("workspacePlugins.tagRunning") }}
              </Badge>
              <Badge v-if="plugin.installed && update != null" variant="default">
                {{
                  t("workspacePlugins.updateAvailableShort", {
                    current: update.installed_version,
                    latest: update.latest_version,
                  })
                }}
              </Badge>
              <Badge v-if="!plugin.installed && plugin.record !== null" variant="secondary">
                {{ t("workspacePlugins.tagNoCode") }}
              </Badge>
              <Badge v-else-if="!plugin.installed" variant="secondary">
                {{ t("workspacePlugins.tagNotInstalled") }}
              </Badge>
              <Badge v-if="isBuiltIn(plugin)" variant="outline">
                {{ t("workspacePlugins.tagBuiltIn") }}
              </Badge>
              <Badge v-else-if="!plugin.added" variant="secondary">
                {{ t("workspacePlugins.tagNotAdded") }}
              </Badge>
              <Badge :variant="plugin.enabled ? 'outline' : 'secondary'">
                {{
                  plugin.enabled ? t("workspacePlugins.enabled") : t("workspacePlugins.disabled")
                }}
              </Badge>
              <Badge v-if="plugin.authorized_network" variant="outline">
                {{ t("workspacePlugins.tagNetwork") }}
              </Badge>
              <Badge v-if="plugin.authorized_workspace" variant="outline">
                {{ t("workspacePlugins.tagWorkspace") }}
              </Badge>
            </span>
            <span class="cogx-plugin-card__identity truncate text-xs text-muted-foreground">
              v{{ plugin.version }} · {{ plugin.author || sourceLabel(plugin) }}
            </span>
            <span class="cogx-plugin-card__usage truncate text-xs text-muted-foreground">
              {{
                t("workspacePlugins.diskUsage", {
                  code: formatBytes(plugin.code_bytes),
                  data: formatBytes(plugin.data_bytes),
                })
              }}
            </span>
          </span>
        </div>
        <div
          class="cogx-plugin-card__actions flex shrink-0 flex-wrap items-center justify-end gap-1.5"
        >
          <Button
            v-if="plugin.installed && update != null"
            size="sm"
            bem="cogx-plugin-card__update-button"
            :loading="pendingAction === 'update'"
            :disabled="busy === true"
            @click="emit('update')"
          >
            {{ t("workspacePlugins.updateAction") }}
          </Button>
          <Button
            v-if="!plugin.installed && plugin.record === null"
            size="sm"
            bem="cogx-plugin-card__install-button"
            :loading="pendingAction === 'install'"
            :disabled="busy === true"
            @click="emit('install')"
          >
            {{ t("workspacePlugins.installAndAdd") }}
          </Button>
          <Button
            v-if="plugin.installed && !plugin.running"
            size="sm"
            bem="cogx-plugin-card__open-button"
            :loading="pendingAction === 'open'"
            :disabled="busy === true"
            @click="emit('open')"
          >
            {{ plugin.enabled ? t("workspacePlugins.open") : t("workspacePlugins.enableAndOpen") }}
          </Button>
          <Button
            v-else-if="plugin.installed"
            variant="destructive"
            size="sm"
            bem="cogx-plugin-card__close-button"
            :loading="pendingAction === 'close'"
            :disabled="busy === true"
            @click="emit('close')"
          >
            {{ t("workspacePlugins.close") }}
          </Button>
          <Button
            v-if="plugin.installed && plugin.running"
            variant="outline"
            size="sm"
            bem="cogx-plugin-card__restart-button"
            :loading="pendingAction === 'restart'"
            :disabled="busy === true"
            @click="emit('restart')"
          >
            {{ t("workspacePlugins.restart") }}
          </Button>
          <Button
            v-if="plugin.installed"
            variant="outline"
            size="sm"
            bem="cogx-plugin-card__detail-button"
            :loading="pendingAction === 'detail'"
            :disabled="busy === true"
            @click="emit('detail')"
          >
            {{ t("workspacePlugins.detailAction") }}
          </Button>
        </div>
      </div>

      <p
        v-if="plugin.description"
        class="cogx-plugin-card__description text-xs leading-relaxed text-muted-foreground"
      >
        {{ plugin.description }}
      </p>

      <div
        class="cogx-plugin-card__toolbar flex flex-wrap items-center gap-1.5 border-t border-border/50 pt-3"
      >
        <Button
          v-if="(plugin.installed || plugin.added) && !(isPrivate(plugin) && plugin.added)"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__add-button"
          :loading="pendingAction === 'toggle-added'"
          :disabled="busy === true"
          @click="emit('toggle-added')"
        >
          {{
            plugin.added
              ? t("workspacePlugins.removeFromWorkspace")
              : t("workspacePlugins.addToWorkspace")
          }}
        </Button>
        <Button
          v-if="plugin.added || isBuiltIn(plugin)"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__enable-button"
          :loading="pendingAction === 'set-enabled'"
          :disabled="busy === true"
          @click="emit('set-enabled', !plugin.enabled)"
        >
          {{ plugin.enabled ? t("workspacePlugins.disable") : t("workspacePlugins.enable") }}
        </Button>
        <Button
          v-if="plugin.installed && isPrivate(plugin)"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__clone-button"
          :disabled="busy === true"
          @click="emit('ask-clone')"
        >
          {{ t("workspacePlugins.clone") }}
        </Button>
        <Button
          v-if="plugin.installed && isPrivate(plugin)"
          variant="destructive"
          size="sm"
          bem="cogx-plugin-card__delete-button"
          :loading="pendingAction === 'delete'"
          :disabled="busy === true || plugin.running"
          @click="emit('delete')"
        >
          {{ t("workspacePlugins.delete") }}
        </Button>
        <Button
          v-if="plugin.installed && isGithubSource(plugin)"
          variant="destructive"
          size="sm"
          bem="cogx-plugin-card__uninstall-button"
          :loading="pendingAction === 'uninstall'"
          :disabled="busy === true"
          @click="emit('uninstall')"
        >
          {{ t("workspacePlugins.uninstallAction") }}
        </Button>
      </div>
    </CardContent>
  </Card>
</template>
