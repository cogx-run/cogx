<script setup lang="ts">
// 工作区 → 壁纸镜像：列出全部显示器，选择显示器后配置镜像插件、缩放比例与独立启停。

import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginView } from "@cogx/shared/types/PluginView";
import type { WallpaperDisplayView } from "@cogx/shared/types/WallpaperDisplayView";
import type { WallpaperListResult } from "@cogx/shared/types/WallpaperListResult";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import EmptyState from "@src/components/common/EmptyState.vue";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import SettingRow from "@src/components/common/SettingRow.vue";

/// SelectItem 不接受空字符串；未选择插件用哨兵值，提交前映射回空字符串。
const NO_PLUGIN_VALUE = "__none__";
/// 可选缩放比例（百分比）。
const SCALE_OPTIONS: number[] = [50, 75, 100, 125, 150, 200];

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId } = store;
const notice = useToastNotice();

const displays = ref<WallpaperDisplayView[]>([]);
const pluginList = ref<PluginView[]>([]);
const selectedDisplayId = ref<string | null>(null);
const loading = ref(false);
const busyKey = ref<string | null>(null);
let unsubscribeWorkspaces: (() => void) | null = null;

const selectedDisplay = computed<WallpaperDisplayView | null>(() => {
  const id = selectedDisplayId.value;
  if (id === null) {
    return null;
  }
  return displays.value.find((item) => item.display_id === id) ?? null;
});

// 可选插件：当前工作区已安装、已启用且非 Weblet 的一般插件。
const pluginOptions = computed<Array<{ id: string; label: string }>>(() => {
  const result: Array<{ id: string; label: string }> = [];
  for (const plugin of pluginList.value) {
    if (!plugin.installed || plugin.meta === null || plugin.meta.weblet !== null) {
      continue;
    }
    const isBuiltIn = plugin.source === "built-in";
    const enabled = plugin.record !== null ? plugin.record.enabled : isBuiltIn;
    if (!enabled) {
      continue;
    }
    if (!isBuiltIn && !(plugin.record?.favorited ?? false)) {
      continue;
    }
    result.push({ id: plugin.plugin_id, label: plugin.meta.title || plugin.plugin_name });
  }
  return result;
});

// 当前显示器实际使用的缩放选项：基础选项并在缺失时补上当前值。
const scaleOptions = computed<number[]>(() => {
  const current = selectedDisplay.value?.scale_percent ?? 100;
  const values = [...SCALE_OPTIONS];
  if (!values.includes(current)) {
    values.push(current);
    values.sort((left, right) => left - right);
  }
  return values;
});

const selectedPluginValue = computed<string>(() => {
  const pluginId = selectedDisplay.value?.plugin_id ?? "";
  return pluginId.length > 0 ? pluginId : NO_PLUGIN_VALUE;
});

const selectedScaleValue = computed<string>(() => {
  const scale = selectedDisplay.value?.scale_percent ?? 100;
  return String(scale);
});

// 其他工作区占用该显示器时的提示文案；当前工作区自有配置时不提示。
const otherOwnerName = computed<string>(() => {
  const display = selectedDisplay.value;
  if (display === null) {
    return "";
  }
  if (display.plugin_id !== null && display.plugin_id.length > 0) {
    return "";
  }
  const ownerId = display.owner_workspace_id;
  if (ownerId === null || ownerId === selectedWorkspaceId.value) {
    return "";
  }
  return display.owner_workspace_name ?? ownerId;
});

function pluginTitle(pluginId: string): string {
  for (const option of pluginOptions.value) {
    if (option.id === pluginId) {
      return option.label;
    }
  }
  return pluginId;
}

function displaySummary(display: WallpaperDisplayView): string {
  const base = `${display.width}×${display.height}`;
  if (display.running && display.running_plugin_id !== null) {
    return `${base} · ${t("wallpaperMirror.running")}：${pluginTitle(display.running_plugin_id)}`;
  }
  if (display.plugin_id !== null && display.plugin_id.length > 0) {
    return `${base} · ${pluginTitle(display.plugin_id)}`;
  }
  return base;
}

function applyResult(result: WallpaperListResult): void {
  displays.value = result.displays;
  const currentId = selectedDisplayId.value;
  const exists =
    currentId !== null && result.displays.some((item) => item.display_id === currentId);
  if (exists) {
    return;
  }
  const primary = result.displays.find((item) => item.primary);
  selectedDisplayId.value = primary?.display_id ?? result.displays[0]?.display_id ?? null;
}

async function loadPlugins(workspaceId: string): Promise<void> {
  try {
    const result = await api.plugin.list({ workspace_id: workspaceId, page_size: 200 });
    pluginList.value = result.plugins;
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function loadDisplays(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    displays.value = [];
    pluginList.value = [];
    selectedDisplayId.value = null;
    return;
  }
  loading.value = true;
  try {
    const result = await api.wallpaper.list({ workspace_id: workspaceId });
    if (selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    applyResult(result);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function loadAll(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  await Promise.all([loadPlugins(workspaceId), loadDisplays()]);
}

// 统一执行壁纸操作：同一时间只允许一个请求，保留列表直到返回新结果。
async function runWallpaperAction(
  key: string,
  operation: () => Promise<WallpaperListResult>,
): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || busyKey.value !== null) {
    return;
  }
  busyKey.value = key;
  notice.value = null;
  try {
    const result = await operation();
    applyResult(result);
    await store.refreshWorkspaces(workspaceId);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    busyKey.value = null;
  }
}

function selectDisplay(displayId: string): void {
  selectedDisplayId.value = displayId;
}

function changePlugin(value: string): void {
  const display = selectedDisplay.value;
  const workspaceId = selectedWorkspaceId.value;
  if (display === null || workspaceId === null) {
    return;
  }
  const pluginId = value === NO_PLUGIN_VALUE ? "" : value;
  void runWallpaperAction("plugin", () =>
    api.wallpaper.set({
      workspace_id: workspaceId,
      display_id: display.display_id,
      plugin_id: pluginId,
    }),
  );
}

function changeScale(value: string): void {
  const display = selectedDisplay.value;
  const workspaceId = selectedWorkspaceId.value;
  if (display === null || workspaceId === null) {
    return;
  }
  const scale = Number.parseInt(value, 10);
  if (!Number.isFinite(scale)) {
    return;
  }
  void runWallpaperAction("scale", () =>
    api.wallpaper.set({
      workspace_id: workspaceId,
      display_id: display.display_id,
      scale_percent: scale,
    }),
  );
}

function startDisplay(): void {
  const display = selectedDisplay.value;
  const workspaceId = selectedWorkspaceId.value;
  if (display === null || workspaceId === null) {
    return;
  }
  void runWallpaperAction("start", () =>
    api.wallpaper.start({ workspace_id: workspaceId, display_id: display.display_id }),
  );
}

function stopDisplay(): void {
  const display = selectedDisplay.value;
  const workspaceId = selectedWorkspaceId.value;
  if (display === null || workspaceId === null) {
    return;
  }
  void runWallpaperAction("stop", () =>
    api.wallpaper.stop({ workspace_id: workspaceId, display_id: display.display_id }),
  );
}

watch(selectedWorkspaceId, () => {
  selectedDisplayId.value = null;
  void loadAll();
});

onMounted(() => {
  void loadAll();
  unsubscribeWorkspaces = store.events.subscribe("workspaces-changed", () => {
    void loadDisplays();
  });
});

onBeforeUnmount(() => {
  if (unsubscribeWorkspaces !== null) {
    unsubscribeWorkspaces();
    unsubscribeWorkspaces = null;
  }
});
</script>

<template>
  <PageShell
    block="cogx-page-wallpaper-mirror"
    :title="t('wallpaperMirror.title')"
    :description="t('wallpaperMirror.desc')"
  >
    <SectionCard
      block="cogx-page-wallpaper-mirror__displays-card"
      :title="t('wallpaperMirror.displaysTitle')"
      :description="t('wallpaperMirror.displaysDesc')"
    >
      <EmptyState v-if="displays.length === 0 && !loading" :title="t('wallpaperMirror.empty')" />
      <div
        v-else-if="displays.length > 0"
        class="cogx-page-wallpaper-mirror__display-list flex flex-col gap-2"
      >
        <Button
          v-for="display in displays"
          :key="display.display_id"
          bem="cogx-page-wallpaper-mirror__display-item"
          :variant="display.display_id === selectedDisplayId ? 'secondary' : 'ghost'"
          class="cogx-page-wallpaper-mirror__display-item--row h-auto w-full justify-between gap-3 py-2.5"
          @click="selectDisplay(display.display_id)"
        >
          <span
            class="cogx-page-wallpaper-mirror__display-main flex min-w-0 flex-col items-start gap-0.5"
          >
            <span class="cogx-page-wallpaper-mirror__display-name truncate text-sm font-medium">
              {{ display.name }}
            </span>
            <span
              class="cogx-page-wallpaper-mirror__display-summary truncate text-xs text-muted-foreground"
            >
              {{ displaySummary(display) }}
            </span>
          </span>
          <span class="cogx-page-wallpaper-mirror__display-tags flex shrink-0 items-center gap-1.5">
            <Badge v-if="display.primary" variant="outline">{{
              t("wallpaperMirror.primary")
            }}</Badge>
            <Badge :variant="display.running ? 'default' : 'secondary'">
              {{ display.running ? t("wallpaperMirror.running") : t("wallpaperMirror.stopped") }}
            </Badge>
          </span>
        </Button>
      </div>
    </SectionCard>

    <SectionCard
      v-if="selectedDisplay !== null"
      block="cogx-page-wallpaper-mirror__config-card"
      :title="selectedDisplay.name"
      :description="displaySummary(selectedDisplay)"
    >
      <p
        v-if="otherOwnerName.length > 0"
        class="cogx-page-wallpaper-mirror__owner-hint rounded-md border border-border bg-muted/40 px-3 py-2 text-xs text-muted-foreground"
      >
        {{ t("wallpaperMirror.ownerHint", { name: otherOwnerName }) }}
      </p>
      <SettingRow
        :title="t('wallpaperMirror.pluginLabel')"
        :description="t('wallpaperMirror.pluginDesc')"
      >
        <Select
          :model-value="selectedPluginValue"
          :disabled="busyKey !== null"
          @update:model-value="changePlugin(String($event))"
        >
          <SelectTrigger bem="cogx-page-wallpaper-mirror__plugin-select" class="w-64">
            <SelectValue :placeholder="t('wallpaperMirror.pluginPlaceholder')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem :value="NO_PLUGIN_VALUE">{{ t("wallpaperMirror.noPlugin") }}</SelectItem>
            <SelectItem v-for="option in pluginOptions" :key="option.id" :value="option.id">
              {{ option.label }}
            </SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <SettingRow
        :title="t('wallpaperMirror.scaleLabel')"
        :description="t('wallpaperMirror.scaleDesc')"
      >
        <Select
          :model-value="selectedScaleValue"
          :disabled="busyKey !== null"
          @update:model-value="changeScale(String($event))"
        >
          <SelectTrigger bem="cogx-page-wallpaper-mirror__scale-select" class="w-36">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="value in scaleOptions" :key="value" :value="String(value)">
              {{ value }}%
            </SelectItem>
          </SelectContent>
        </Select>
      </SettingRow>
      <div class="cogx-page-wallpaper-mirror__actions flex flex-wrap items-center gap-2">
        <Button
          bem="cogx-page-wallpaper-mirror__start-button"
          :loading="busyKey === 'start'"
          :disabled="
            busyKey !== null ||
            selectedDisplay.running ||
            selectedDisplay.plugin_id === null ||
            selectedDisplay.plugin_id.length === 0
          "
          @click="startDisplay"
        >
          {{ t("wallpaperMirror.startAction") }}
        </Button>
        <Button
          bem="cogx-page-wallpaper-mirror__stop-button"
          variant="outline"
          :loading="busyKey === 'stop'"
          :disabled="busyKey !== null || !selectedDisplay.running"
          @click="stopDisplay"
        >
          {{ t("wallpaperMirror.stopAction") }}
        </Button>
        <Badge :variant="selectedDisplay.running ? 'default' : 'secondary'">
          {{
            selectedDisplay.running ? t("wallpaperMirror.running") : t("wallpaperMirror.stopped")
          }}
        </Badge>
      </div>
      <p class="cogx-page-wallpaper-mirror__hint text-xs text-muted-foreground">
        {{ t("wallpaperMirror.hint") }}
      </p>
    </SectionCard>
  </PageShell>
</template>
