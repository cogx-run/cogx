<script setup lang="ts">
// 独立插件详情面板：运行/停止/重启与形态、启用添加、偏好与 Solo 外观、配置、授权、数据管理与说明书。

import { pluginSourceDisplayName } from "@src/ui/display-name";
import { computed, onBeforeUnmount, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import type { RunningPluginView } from "@cogx/shared/types/RunningPluginView";
import type { SoloWindowState } from "@cogx/shared/types/SoloWindowState";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { buildPluginModel, pluginIconUrl } from "@src/ui/plugin-model";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { formatBytes } from "@src/ui/format";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import { Label } from "@src/components/ui/label";
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@src/components/ui/select";
import { Spinner } from "@src/components/ui/spinner";
import PermissionEditor from "@src/control/components/PermissionEditor.vue";
import PluginAvatar from "@src/components/PluginAvatar.vue";
import PluginConfigForm from "@src/control/components/PluginConfigForm.vue";
import ReadmePanel from "@src/components/common/ReadmePanel.vue";

type DataAction = "storage" | "config" | "auth" | "site";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  pluginId: string;
}>();

const emit = defineEmits<{ title: [title: string] }>();

const { t } = useI18n();
const api = props.client.api;

const model = ref<PluginViewModel | null>(null);
const readme = ref<PluginReadme | null>(null);
const config = ref<PluginConfig | undefined>(undefined);
const runtime = ref<RunningPluginView | null>(null);
const soloState = ref<SoloWindowState | null>(null);
const loading = ref(true);
const error = ref<string | null>(null);
const notice = ref<string | null>(null);
const pendingAction = ref<string | null>(null);
const savingConfig = ref(false);
const appearanceBusy = ref(false);
const confirming = ref<DataAction | null>(null);

const idPrefix = computed(
  () => `cogx-plugin-detail-${props.pluginId.replace(/[^a-zA-Z0-9]/g, "-")}`,
);
const schema = computed<JsonValue>(() => (model.value?.meta?.config ?? {}) as JsonValue);
const isBuiltIn = computed(() => model.value?.source === "built-in");
const canAdd = computed(() => model.value !== null && (model.value.installed || model.value.added));
const canEnable = computed(
  () => model.value !== null && (model.value.added || model.value.source === "built-in"),
);
const appearanceVisible = computed(
  () =>
    model.value !== null &&
    model.value.installed &&
    (model.value.default_mode === "solo" ||
      model.value.is_weblet ||
      model.value.running_mode === "solo"),
);

async function loadWindowState(): Promise<void> {
  if (model.value === null || !model.value.installed) {
    soloState.value = null;
    return;
  }
  try {
    const result = await api.instance.get_window({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
    });
    soloState.value = result.state;
  } catch {
    soloState.value = null;
  }
}

async function loadConfig(): Promise<void> {
  if (model.value === null || !model.value.configurable) {
    config.value = undefined;
    return;
  }
  try {
    const result = await api.plugin.get_config({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
    });
    config.value = result;
  } catch (cause) {
    notice.value = errorMessage(cause);
  }
}

// 拉取插件全部信息；silent 为 true 时保留旧内容避免刷新闪烁。
async function load(silent = false): Promise<void> {
  if (!silent) {
    loading.value = true;
  }
  error.value = null;
  try {
    const [detail, instances, permission, report] = await Promise.all([
      api.plugin.get({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
      api.instance
        .list({ workspace_id: props.workspaceId, page_size: 200 })
        .catch(() => ({ items: [] })),
      api.permission
        .get({ workspace_id: props.workspaceId, plugin_id: props.pluginId })
        .catch(() => null),
      api.data
        .report({ workspace_id: props.workspaceId, plugin_id: props.pluginId })
        .catch(() => null),
    ]);
    const runtimeItem = instances.items.find((item) => item.plugin_id === props.pluginId) ?? null;
    const usage =
      report !== null
        ? (report.plugins.find((item) => item.plugin_id === props.pluginId) ?? null)
        : null;
    const permissionRecord = permission;
    const next = buildPluginModel(detail.plugin, {
      runtime: runtimeItem,
      permission: permissionRecord,
      usage,
    });
    runtime.value = runtimeItem;
    model.value = next;
    readme.value = detail.readme;
    emit("title", next.title);
    await Promise.all([loadConfig(), loadWindowState()]);
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    loading.value = false;
  }
}

// 统一执行插件写操作：忙碌期间拒绝重复触发，完成后静默刷新。
async function runAction(action: string, operation: () => Promise<unknown>): Promise<void> {
  if (pendingAction.value !== null) {
    return;
  }
  pendingAction.value = action;
  notice.value = null;
  try {
    await operation();
    await load(true);
  } catch (cause) {
    notice.value = errorMessage(cause);
  } finally {
    pendingAction.value = null;
  }
}

// 启动前确保插件已添加并启用，与插件管理卡片行为保持一致。
async function ensureReady(): Promise<void> {
  const current = model.value;
  if (current === null) {
    return;
  }
  if (!current.added) {
    await api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      added: true,
    });
  }
  if (!current.enabled) {
    await api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      enabled: true,
    });
  }
}

function toggleAdded(next: boolean): void {
  void runAction("added", () =>
    api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      added: next,
    }),
  );
}

function toggleEnabled(next: boolean): void {
  void runAction("enabled", () =>
    api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      enabled: next,
    }),
  );
}

function setAutoReload(next: boolean): void {
  void runAction("auto-reload", () =>
    api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      auto_reload: next,
    }),
  );
}

function setNavbar(next: boolean): void {
  void runAction("navbar", () =>
    api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      navbar: next,
    }),
  );
}

function setDefaultMode(next: string): void {
  void runAction("default-mode", () =>
    api.plugin.update({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      default_mode: next as PluginMode,
    }),
  );
}

function runDefault(): void {
  void runAction("run", async () => {
    await ensureReady();
    await api.plugin.run({ workspace_id: props.workspaceId, plugin_id: props.pluginId });
  });
}

function runMode(mode: PluginMode): void {
  void runAction(`run-${mode}`, async () => {
    await ensureReady();
    if (model.value?.running === true) {
      await api.plugin.restart({
        workspace_id: props.workspaceId,
        plugin_id: props.pluginId,
        mode,
      });
      return;
    }
    await api.plugin.run({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      mode,
    });
  });
}

// 形态按钮文案：已运行时显示“重启”，未运行时显示“启动”。
function modeActionLabel(mode: PluginMode): string {
  if (model.value?.running === true) {
    if (mode === "dock") {
      return t("pluginDetail.runDockRestart");
    }
    if (mode === "solo") {
      return t("pluginDetail.runSoloRestart");
    }
    return t("pluginDetail.runWallpaperRestart");
  }
  if (mode === "dock") {
    return t("pluginDetail.runDock");
  }
  if (mode === "solo") {
    return t("pluginDetail.runSolo");
  }
  return t("pluginDetail.runWallpaper");
}

function stop(): void {
  void runAction("stop", () =>
    api.plugin.close({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
  );
}

function restart(): void {
  void runAction("restart", () =>
    api.plugin.restart({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
  );
}

function openSourceDir(): void {
  void runAction("source", () =>
    api.plugin.reveal({ workspace_id: props.workspaceId, plugin_id: props.pluginId }),
  );
}

// 更新 Solo/Weblet 外观设置并写回最新状态。
async function updateAppearance(
  field: "always_on_top" | "click_through" | "titlebar" | "transparent" | "show_in_taskbar",
  value: boolean,
): Promise<void> {
  if (appearanceBusy.value || model.value === null) {
    return;
  }
  if (
    (field === "titlebar" || field === "transparent" || field === "click_through") &&
    model.value.is_weblet
  ) {
    return;
  }
  appearanceBusy.value = true;
  notice.value = null;
  try {
    const result = await api.instance.set_window({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      [field]: value,
    });
    soloState.value = result.state;
    await load(true);
  } catch (cause) {
    notice.value = errorMessage(cause);
  } finally {
    appearanceBusy.value = false;
  }
}

// 切换运行中实例的开发者工具；未运行时复选框禁用。
async function toggleDevtools(checked: boolean): Promise<void> {
  if (appearanceBusy.value || runtime.value === null) {
    return;
  }
  appearanceBusy.value = true;
  notice.value = null;
  try {
    runtime.value = await api.instance.devtools({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      open: checked,
    });
  } catch (cause) {
    notice.value = errorMessage(cause);
  } finally {
    appearanceBusy.value = false;
  }
}

async function saveConfigValue(key: string, value: JsonValue): Promise<void> {
  if (savingConfig.value) {
    return;
  }
  savingConfig.value = true;
  notice.value = null;
  const current = config.value ?? {};
  const next: PluginConfig = { ...current, [key]: value };
  try {
    const result = await api.plugin.save_config({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      config: next,
    });
    config.value = result;
  } catch (cause) {
    notice.value = errorMessage(cause);
  } finally {
    savingConfig.value = false;
  }
}

function askDataAction(action: DataAction): void {
  confirming.value = action;
}

function cancelDataAction(): void {
  confirming.value = null;
}

function dataActionLabel(action: DataAction): string {
  if (action === "storage") {
    return t("pluginDetail.clearData");
  }
  if (action === "config") {
    return t("pluginDetail.resetConfig");
  }
  if (action === "auth") {
    return t("pluginDetail.clearAuth");
  }
  return t("pluginDetail.clearSiteData");
}

function dataConfirmText(action: DataAction): string {
  if (action === "storage") {
    return t("pluginDetail.confirmClearData");
  }
  if (action === "config") {
    return t("pluginDetail.confirmResetConfig");
  }
  if (action === "auth") {
    return t("pluginDetail.confirmClearAuth");
  }
  return t("pluginDetail.confirmClearSiteData");
}

// 内嵌二次确认后执行数据清理：站点数据走独立接口，其余走 data.cleanup。
function confirmDataAction(): void {
  const action = confirming.value;
  confirming.value = null;
  if (action === null) {
    return;
  }
  if (action === "site") {
    void runAction("data-site", () =>
      api.data.clear_site_data({
        workspace_id: props.workspaceId,
        plugin_id: props.pluginId,
      }),
    );
    return;
  }
  void runAction(`data-${action}`, () =>
    api.data.cleanup({
      workspace_id: props.workspaceId,
      plugin_id: props.pluginId,
      target: action,
    }),
  );
}

const eventDisposers = [
  props.client.onPush("plugin.changed", () => {
    void load(true);
  }),
  props.client.onPush("permission.changed", () => {
    void load(true);
  }),
];

onMounted(() => {
  void load();
});

onBeforeUnmount(() => {
  for (const dispose of eventDisposers) {
    dispose();
  }
});
</script>

<template>
  <div class="cogx-plugin-detail flex flex-col gap-4 p-4">
    <div
      v-if="loading && model === null"
      class="cogx-plugin-detail__loading flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground"
    >
      <Spinner class="size-4" />
      <span>{{ t("pluginDetail.loading") }}</span>
    </div>
    <div
      v-else-if="error !== null && model === null"
      class="cogx-plugin-detail__error cogx-selectable p-6 text-sm text-destructive"
    >
      {{ error }}
    </div>
    <template v-else-if="model !== null">
      <div
        v-if="notice !== null"
        class="cogx-plugin-detail__notice rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2 text-xs text-destructive"
      >
        {{ notice }}
      </div>

      <section
        class="cogx-plugin-detail__hero flex flex-col gap-3 rounded-lg border border-border/70 bg-card p-4"
      >
        <div class="cogx-plugin-detail__identity flex items-start gap-3">
          <PluginAvatar
            :icon-url="pluginIconUrl(model)"
            :title="model.title"
            :seed="model.plugin_id"
            size="lg"
          />
          <div class="cogx-plugin-detail__identity-body flex min-w-0 flex-1 flex-col gap-1">
            <div class="cogx-plugin-detail__badges flex flex-wrap items-center gap-1.5">
              <span
                class="cogx-plugin-detail__title truncate text-base font-semibold text-foreground"
                >{{ model.title }}</span
              >
              <Badge v-if="model.running" variant="default">{{
                t("workspacePlugins.tagRunning")
              }}</Badge>
              <Badge v-if="!model.installed" variant="secondary">{{
                t("workspacePlugins.tagNoCode")
              }}</Badge>
              <Badge v-if="isBuiltIn" variant="outline">{{
                t("workspacePlugins.tagBuiltIn")
              }}</Badge>
              <Badge v-else-if="!model.added" variant="secondary">{{
                t("workspacePlugins.tagNotAdded")
              }}</Badge>
              <Badge :variant="model.enabled ? 'outline' : 'secondary'">
                {{ model.enabled ? t("workspacePlugins.enabled") : t("workspacePlugins.disabled") }}
              </Badge>
              <Badge v-if="model.is_weblet" variant="outline">{{
                t("workspaceRunning.modeWeblet")
              }}</Badge>
            </div>
            <span
              class="cogx-plugin-detail__meta cogx-selectable truncate text-xs text-muted-foreground"
            >
              v{{ model.version }} · {{ model.author || pluginSourceDisplayName(model) }}
            </span>
            <p
              class="cogx-plugin-detail__plugin-id cogx-selectable truncate text-2xs text-muted-foreground"
              :title="model.plugin_id"
            >
              {{ model.plugin_id }}
            </p>
            <p
              v-if="model.description"
              class="cogx-plugin-detail__description text-xs leading-relaxed text-muted-foreground"
            >
              {{ model.description }}
            </p>
          </div>
        </div>
        <div class="cogx-plugin-detail__actions flex flex-wrap items-center gap-2">
          <Button
            v-if="model.installed && !model.running"
            size="sm"
            bem="cogx-plugin-detail__run-button"
            :loading="pendingAction === 'run'"
            :disabled="pendingAction !== null"
            @click="runDefault"
          >
            {{ t("pluginDetail.run") }}
          </Button>
          <template v-if="model.running">
            <Button
              variant="destructive"
              size="sm"
              bem="cogx-plugin-detail__stop-button"
              :loading="pendingAction === 'stop'"
              :disabled="pendingAction !== null"
              @click="stop"
            >
              {{ t("pluginDetail.stop") }}
            </Button>
            <Button
              variant="outline"
              size="sm"
              bem="cogx-plugin-detail__restart-button"
              :loading="pendingAction === 'restart'"
              :disabled="pendingAction !== null"
              @click="restart"
            >
              {{ t("pluginDetail.restart") }}
            </Button>
          </template>
          <Button
            v-if="canAdd"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__add-button"
            :loading="pendingAction === 'added'"
            :disabled="pendingAction !== null"
            @click="toggleAdded(!model.added)"
          >
            {{
              model.added
                ? t("workspacePlugins.removeFromWorkspace")
                : t("workspacePlugins.addToWorkspace")
            }}
          </Button>
          <Button
            v-if="canEnable"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__enable-button"
            :loading="pendingAction === 'enabled'"
            :disabled="pendingAction !== null"
            @click="toggleEnabled(!model.enabled)"
          >
            {{ model.enabled ? t("workspacePlugins.disable") : t("workspacePlugins.enable") }}
          </Button>
          <Button
            v-if="model.source === 'local'"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__source-button"
            :loading="pendingAction === 'source'"
            :disabled="pendingAction !== null"
            @click="openSourceDir"
          >
            {{ t("pluginDetail.openSourceDir") }}
          </Button>
        </div>
        <div
          v-if="model.installed"
          class="cogx-plugin-detail__modes flex flex-wrap items-center gap-2 border-t border-border/50 pt-3"
        >
          <span class="cogx-plugin-detail__section-label text-xs text-muted-foreground">{{
            t("pluginDetail.runModeTitle")
          }}</span>
          <Button
            v-if="!model.is_weblet"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__run-dock-button"
            :loading="pendingAction === 'run-dock'"
            :disabled="pendingAction !== null"
            @click="runMode('dock')"
          >
            {{ modeActionLabel("dock") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__run-solo-button"
            :loading="pendingAction === 'run-solo'"
            :disabled="pendingAction !== null"
            @click="runMode('solo')"
          >
            {{ modeActionLabel("solo") }}
          </Button>
          <Button
            v-if="!model.is_weblet"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__run-wallpaper-button"
            :loading="pendingAction === 'run-wallpaper'"
            :disabled="pendingAction !== null"
            @click="runMode('wallpaper')"
          >
            {{ modeActionLabel("wallpaper") }}
          </Button>
          <span v-if="model.running_mode === 'wallpaper'" class="text-xs text-muted-foreground">
            {{ t("workspacePlugins.runningWallpaper") }}
          </span>
        </div>
      </section>

      <section
        v-if="model.installed"
        class="cogx-plugin-detail__preferences flex flex-col gap-3 rounded-lg border border-border/70 bg-card p-4"
      >
        <h3 class="cogx-plugin-detail__section-title text-sm font-medium text-foreground">
          {{ t("pluginDetail.preferencesTitle") }}
        </h3>
        <div class="cogx-plugin-detail__checkbox-grid flex flex-wrap items-center gap-x-8 gap-y-3">
          <div class="flex items-center gap-2">
            <Checkbox
              :id="`${idPrefix}-auto-reload`"
              :model-value="model.auto_reload"
              :disabled="pendingAction !== null || !model.added || isBuiltIn"
              @update:model-value="setAutoReload($event === true)"
            />
            <Label :for="`${idPrefix}-auto-reload`" class="text-xs font-normal text-foreground">{{
              t("workspacePlugins.autoReload")
            }}</Label>
          </div>
          <div class="flex items-center gap-2">
            <Checkbox
              :id="`${idPrefix}-navbar`"
              :model-value="model.navbar"
              :disabled="pendingAction !== null"
              @update:model-value="setNavbar($event === true)"
            />
            <Label :for="`${idPrefix}-navbar`" class="text-xs font-normal text-foreground">{{
              t("workspacePlugins.navbar")
            }}</Label>
          </div>
          <div class="flex items-center gap-2">
            <span class="text-xs text-muted-foreground">{{
              t("workspacePlugins.defaultMode")
            }}</span>
            <Select
              :model-value="model.default_mode === 'solo' ? 'solo' : 'dock'"
              :disabled="pendingAction !== null || model.is_weblet"
              @update:model-value="(value) => setDefaultMode(String(value))"
            >
              <SelectTrigger class="w-32">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="dock">{{ t("workspacePlugins.modeDock") }}</SelectItem>
                <SelectItem value="solo">{{ t("workspacePlugins.modeSolo") }}</SelectItem>
              </SelectContent>
            </Select>
          </div>
        </div>
        <div
          v-if="appearanceVisible"
          class="cogx-plugin-detail__appearance flex flex-col gap-2 border-t border-border/50 pt-3"
        >
          <div class="flex flex-wrap items-center gap-x-8 gap-y-3">
            <div class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-always-on-top`"
                :model-value="soloState?.always_on_top ?? false"
                :disabled="appearanceBusy"
                @update:model-value="updateAppearance('always_on_top', $event === true)"
              />
              <Label
                :for="`${idPrefix}-always-on-top`"
                class="text-xs font-normal text-foreground"
                >{{ t("workspaceRunning.alwaysOnTop") }}</Label
              >
            </div>
            <div v-if="!model.is_weblet" class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-click-through`"
                :model-value="soloState?.click_through ?? false"
                :disabled="appearanceBusy"
                @update:model-value="updateAppearance('click_through', $event === true)"
              />
              <Label
                :for="`${idPrefix}-click-through`"
                class="text-xs font-normal text-foreground"
                >{{ t("workspaceRunning.clickThrough") }}</Label
              >
            </div>
            <div class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-titlebar`"
                :model-value="model.is_weblet ? true : (soloState?.titlebar ?? true)"
                :disabled="appearanceBusy || model.is_weblet"
                @update:model-value="updateAppearance('titlebar', $event === true)"
              />
              <Label :for="`${idPrefix}-titlebar`" class="text-xs font-normal text-foreground">{{
                t("workspaceRunning.titlebar")
              }}</Label>
            </div>
            <div class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-transparent`"
                :model-value="model.is_weblet ? false : (soloState?.transparent ?? false)"
                :disabled="appearanceBusy || model.is_weblet"
                @update:model-value="updateAppearance('transparent', $event === true)"
              />
              <Label :for="`${idPrefix}-transparent`" class="text-xs font-normal text-foreground">{{
                t("workspaceRunning.transparent")
              }}</Label>
            </div>
            <div class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-taskbar`"
                :model-value="soloState?.show_in_taskbar ?? false"
                :disabled="appearanceBusy"
                @update:model-value="updateAppearance('show_in_taskbar', $event === true)"
              />
              <Label :for="`${idPrefix}-taskbar`" class="text-xs font-normal text-foreground">{{
                t("workspaceRunning.showInTaskbar")
              }}</Label>
            </div>
            <div class="flex items-center gap-2">
              <Checkbox
                :id="`${idPrefix}-devtools`"
                :model-value="runtime?.devtools_open ?? false"
                :disabled="appearanceBusy || runtime === null"
                @update:model-value="toggleDevtools($event === true)"
              />
              <Label :for="`${idPrefix}-devtools`" class="text-xs font-normal text-foreground">{{
                t("workspaceRunning.devtools")
              }}</Label>
            </div>
          </div>
          <p class="text-xs text-muted-foreground">
            {{
              model.is_weblet
                ? t("pluginDetail.webletFixedHint")
                : t("pluginDetail.showInTaskbarHint")
            }}
          </p>
        </div>
      </section>

      <section
        v-if="model.installed && model.configurable"
        class="cogx-plugin-detail__config flex flex-col gap-2"
      >
        <h3 class="cogx-plugin-detail__section-title text-sm font-medium text-foreground">
          {{ t("workspacePlugins.configTitle") }}
        </h3>
        <PluginConfigForm
          :config="config"
          :schema="schema"
          :configurable="model.configurable"
          :busy="savingConfig"
          @save="saveConfigValue"
        />
      </section>

      <section class="cogx-plugin-detail__permissions flex flex-col gap-2">
        <h3 class="cogx-plugin-detail__section-title text-sm font-medium text-foreground">
          {{ t("pluginDetail.permissionsTitle") }}
        </h3>
        <PermissionEditor :workspace-id="workspaceId" :plugin="model" :client="client" />
      </section>

      <section
        class="cogx-plugin-detail__data flex flex-col gap-3 rounded-lg border border-border/70 bg-card p-4"
      >
        <div
          class="cogx-plugin-detail__data-head flex flex-wrap items-center justify-between gap-2"
        >
          <h3 class="cogx-plugin-detail__section-title text-sm font-medium text-foreground">
            {{ t("pluginDetail.dataTitle") }}
          </h3>
          <span class="text-xs text-muted-foreground">
            {{
              t("pluginDetail.dataUsage", {
                code: formatBytes(model.code_bytes),
                data: formatBytes(model.data_bytes),
              })
            }}
          </span>
        </div>
        <div class="cogx-plugin-detail__data-actions flex flex-wrap items-center gap-2">
          <Button
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__clear-data-button"
            :disabled="pendingAction !== null"
            @click="askDataAction('storage')"
          >
            {{ t("pluginDetail.clearData") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__reset-config-button"
            :disabled="pendingAction !== null"
            @click="askDataAction('config')"
          >
            {{ t("pluginDetail.resetConfig") }}
          </Button>
          <Button
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__clear-auth-button"
            :disabled="pendingAction !== null"
            @click="askDataAction('auth')"
          >
            {{ t("pluginDetail.clearAuth") }}
          </Button>
          <Button
            v-if="model.is_weblet"
            variant="outline"
            size="sm"
            bem="cogx-plugin-detail__clear-site-data-button"
            :disabled="pendingAction !== null"
            @click="askDataAction('site')"
          >
            {{ t("pluginDetail.clearSiteData") }}
          </Button>
        </div>
        <div
          v-if="confirming !== null"
          class="cogx-plugin-detail__confirm flex flex-wrap items-center justify-between gap-2 rounded-lg border border-destructive/40 bg-destructive/10 px-3 py-2"
        >
          <span class="text-xs text-destructive">{{ dataConfirmText(confirming) }}</span>
          <div class="flex items-center gap-2">
            <Button
              variant="outline"
              size="xs"
              bem="cogx-plugin-detail__confirm-cancel-button"
              :disabled="pendingAction !== null"
              @click="cancelDataAction"
            >
              {{ t("common.cancel") }}
            </Button>
            <Button
              variant="destructive"
              size="xs"
              bem="cogx-plugin-detail__confirm-button"
              :loading="pendingAction !== null"
              @click="confirmDataAction"
            >
              {{ t("pluginDetail.confirmAction", { action: dataActionLabel(confirming) }) }}
            </Button>
          </div>
        </div>
      </section>

      <section
        class="cogx-plugin-detail__readme flex flex-col gap-2 rounded-lg border border-border/70 bg-card p-4"
      >
        <h3 class="cogx-plugin-detail__section-title text-sm font-medium text-foreground">
          {{ t("pluginDetail.readmeTitle") }}
        </h3>
        <ReadmePanel v-if="readme !== null" :readme="readme" />
        <p v-else class="text-xs text-muted-foreground">{{ t("pluginDetail.readmeEmpty") }}</p>
      </section>
    </template>
  </div>
</template>
