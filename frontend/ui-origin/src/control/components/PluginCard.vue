<script setup lang="ts">
// 单张插件卡片：图标、标题与状态标签、简介、操作按钮与展开后的偏好/权限区。

import { useI18n } from "vue-i18n";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { pluginIconUrl } from "@src/ui/plugin-model";
import { formatBytes } from "@src/ui/format";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import PluginCardDetails from "@src/control/components/PluginCardDetails.vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";

const props = defineProps<{
  plugin: PluginViewModel;
  expanded: boolean;
  highlighted: boolean;
  workspaceId: string;
  busy?: boolean;
  pendingAction?: string;
}>();

const emit = defineEmits<{
  toggle: [];
  "toggle-added": [];
  "set-enabled": [enabled: boolean];
  open: [];
  close: [];
  restart: [];
  readme: [];
  "open-config": [];
  "auto-reload": [enabled: boolean];
  navbar: [value: boolean];
  "default-mode": [mode: string];
  "run-wallpaper": [];
  "ask-clone": [];
  "source-dir": [];
  delete: [];
  "dismiss-highlight": [];
}>();

const { t } = useI18n();

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginViewModel): boolean {
  return plugin.source === "built-in";
}

// 定位高亮在鼠标移入卡片后消失。
function onMouseEnter(): void {
  if (props.highlighted) {
    emit("dismiss-highlight");
  }
}
</script>

<template>
  <Card
    :data-plugin-id="plugin.plugin_id"
    bem="cogx-plugin-card"
    class="gap-0 border-border/70 bg-card/85 py-0 shadow-sm transition-colors hover:border-primary/30"
    :class="[highlighted ? 'cogx-highlight' : '', plugin.installed ? '' : 'opacity-70']"
    @mouseenter="onMouseEnter"
  >
    <div
      class="cogx-plugin-card__status-bar h-1 w-full rounded-t-xl"
      :class="plugin.running ? 'bg-primary' : 'bg-transparent'"
    ></div>
    <CardContent class="flex flex-col gap-3 px-4 pb-4 pt-3">
      <div class="cogx-plugin-card__header flex items-start gap-3">
        <button
          type="button"
          class="cogx-plugin-card__summary cogx-hover cogx-hover--subtle flex min-w-0 flex-1 items-start gap-3 rounded-lg p-1 text-left"
          @click="emit('toggle')"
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
              <Badge v-if="!plugin.installed" variant="secondary">
                {{ t("workspacePlugins.tagNoCode") }}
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
              {{ plugin.plugin_id }} · v{{ plugin.version }} · {{ plugin.author || plugin.source }}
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
        </button>
        <div
          class="cogx-plugin-card__actions flex shrink-0 flex-wrap items-center justify-end gap-1.5"
        >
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
            bem="cogx-plugin-card__info-button"
            @click="emit('readme')"
          >
            {{ t("workspacePlugins.infoAction") }}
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
          v-if="plugin.installed || plugin.added"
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
          v-if="plugin.installed && plugin.configurable"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__config-button"
          :disabled="busy === true"
          @click="emit('open-config')"
        >
          {{ t("workspacePlugins.configTitle") }}
        </Button>
        <Button
          v-if="plugin.installed && !isBuiltIn(plugin)"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__clone-button"
          :disabled="busy === true"
          @click="emit('ask-clone')"
        >
          {{ t("workspacePlugins.clone") }}
        </Button>
        <Button
          v-if="plugin.installed"
          variant="outline"
          size="sm"
          bem="cogx-plugin-card__expand-button"
          :disabled="busy === true"
          @click="emit('toggle')"
        >
          {{ expanded ? t("workspacePlugins.collapseAction") : t("workspacePlugins.expandAction") }}
        </Button>
      </div>

      <template v-if="plugin.installed && expanded">
        <PluginCardDetails
          :plugin="plugin"
          :workspace-id="workspaceId"
          :busy="busy"
          :pending-action="pendingAction"
          @auto-reload="emit('auto-reload', $event)"
          @navbar="emit('navbar', $event)"
          @default-mode="emit('default-mode', $event)"
          @run-wallpaper="emit('run-wallpaper')"
          @source-dir="emit('source-dir')"
          @delete="emit('delete')"
        />
      </template>
    </CardContent>
  </Card>
</template>
