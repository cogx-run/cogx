<script setup lang="ts">
// 工作区 → 插件管理：卡片图标/占用/权限标签、原地展开配置表单与授权、说明书单屏、
// 添加到工作区/启停/打开/克隆/删除/查看源码/默认形态与自动重载。

import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginCategoryCounts } from "@cogx/shared/types/PluginCategoryCounts";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { DEFAULT_PAGE_SIZE } from "@src/ui/pagination";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import { Checkbox } from "@src/components/ui/checkbox";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Label } from "@src/components/ui/label";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import PluginCard from "@src/control/components/PluginCard.vue";
import PluginConfigForm from "@src/control/components/PluginConfigForm.vue";
import PluginReadmeView from "@src/control/components/PluginReadmeView.vue";
import PluginToolbar from "@src/control/pages/workspace/PluginToolbar.vue";
import type { EnabledFilter } from "@src/control/pages/workspace/plugin-filter";
import { loadPluginModelsBundle } from "@src/ui/plugin-model";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspace, selectedWorkspaceId, settingsFocus } = store;

const searchText = useDraft("plugins.searchText", "");
const sourceFilter = useDraft("plugins.sourceFilter", "all");
const enabledFilter = ref<EnabledFilter>("all");
type PluginCategory = "private" | "added" | "not_added";
const category = ref<PluginCategory>("private");
const categoryCounts = ref<PluginCategoryCounts>({ private: 0, added: 0, not_added: 0 });
const loading = ref(false);
const loadingMore = ref(false);
const savingConfig = ref(false);
// 当前页插件模型与分页信息（筛选、排序、搜索与分页均由 Rust 端完成）。
const plugins = ref<PluginViewModel[]>([]);
const sources = ref<string[]>([]);
const page = ref(1);
const total = ref(0);
const hasMore = ref(false);
// 克隆弹窗内的“连同数据一起克隆”选项，默认不勾选。
const cloneWithData = ref(false);
// 被 settings/open 定位高亮的插件卡片。
const highlightPluginId = ref<string | null>(null);
// 原地展开的插件卡片；同一时间只展开一张。
const expandedPluginId = ref<string | null>(null);
// 每个插件的配置生效值与 schema。
const pluginConfigs = ref<{ [key: string]: PluginConfig }>({});
const pluginSchemas = ref<{ [key: string]: JsonValue }>({});
// 说明书单屏视图当前展示的插件。
const readmePlugin = ref<PluginViewModel | null>(null);
const pendingDelete = ref<PluginViewModel | null>(null);
const pendingClone = ref<PluginViewModel | null>(null);
const configPlugin = ref<PluginViewModel | null>(null);
let searchTimer: ReturnType<typeof setTimeout> | null = null;

const hasActiveFilter = computed(
  () =>
    searchText.value.trim().length > 0 ||
    sourceFilter.value !== "all" ||
    enabledFilter.value !== "all",
);

async function refresh(reset = true): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    plugins.value = [];
    sources.value = [];
    total.value = 0;
    hasMore.value = false;
    page.value = 1;
    return;
  }
  if (!reset && (loading.value || loadingMore.value)) {
    return;
  }
  if (reset) {
    loading.value = true;
  } else {
    loadingMore.value = true;
  }
  try {
    const targetPage = reset ? 1 : page.value + 1;
    const bundle = await loadPluginModelsBundle(api, workspaceId, {
      includeRuntime: true,
      includePermissions: true,
      includeUsage: true,
      listParams: {
        search: searchText.value.trim().length > 0 ? searchText.value.trim() : undefined,
        source: sourceFilter.value === "all" ? undefined : sourceFilter.value,
        enabled: enabledFilter.value === "all" ? undefined : enabledFilter.value === "enabled",
        category: category.value,
        page: targetPage,
        page_size: DEFAULT_PAGE_SIZE,
      },
    });
    if (selectedWorkspaceId.value !== workspaceId) {
      return;
    }
    plugins.value = reset ? bundle.models : [...plugins.value, ...bundle.models];
    sources.value = bundle.sources;
    categoryCounts.value = bundle.category_counts;
    page.value = bundle.page;
    total.value = bundle.total;
    hasMore.value = bundle.has_more;
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
    loadingMore.value = false;
  }
}

const { notice, run } = usePageNotice(async () => {
  await refresh(true);
  await store.refreshPlugins();
});

useActivePage({
  domain: "workspace",
  menu: "plugins",
  refresh: () => refresh(true),
  pushEvents: ["plugins-changed", "permissions-changed"],
});

// 筛选条件变化后延迟刷新，避免每次输入都立即请求。
watch([searchText, sourceFilter, enabledFilter, category], () => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    void refresh(true);
  }, 250);
});

watch(selectedWorkspaceId, () => {
  expandedPluginId.value = null;
  void refresh(true);
});

onBeforeUnmount(() => {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
    searchTimer = null;
  }
});

function setAdded(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      added: !plugin.added,
    }),
  );
}

function setEnabled(plugin: PluginViewModel, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update({ workspace_id: workspaceId, plugin_id: plugin.plugin_id, enabled }),
  );
}

function setAutoReload(plugin: PluginViewModel, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      auto_reload: enabled,
    }),
  );
}

function setNavbar(plugin: PluginViewModel, navbar: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update({ workspace_id: workspaceId, plugin_id: plugin.plugin_id, navbar }),
  );
}

function runInWallpaper(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    await api.plugin.run({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      mode: "wallpaper",
    });
    await store.refreshPlugins();
  });
}

function setDefaultMode(plugin: PluginViewModel, next: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      default_mode: next as PluginMode,
    }),
  );
}

// 打开克隆确认弹窗。
function askClone(plugin: PluginViewModel): void {
  cloneWithData.value = false;
  pendingClone.value = plugin;
}

// 确认克隆：按弹窗中是否勾选连同数据一起复制。
function confirmClone(): void {
  const plugin = pendingClone.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingClone.value = null;
  if (plugin === null || workspaceId === null) {
    return;
  }
  const withData = cloneWithData.value;
  void run(async () => {
    await api.plugin.clone({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      copy_data: withData,
    });
  });
}

// 打开插件设置项弹窗并加载配置。
async function openConfig(plugin: PluginViewModel): Promise<void> {
  configPlugin.value = plugin;
  if (plugin.configurable) {
    await loadConfig(plugin);
  }
}

function closeConfig(): void {
  configPlugin.value = null;
}

// 重启运行中的插件实例。
function restart(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.plugin.restart({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }));
}

function askDeletePlugin(plugin: PluginViewModel): void {
  pendingDelete.value = plugin;
}

function confirmDeletePlugin(): void {
  const plugin = pendingDelete.value;
  const workspaceId = selectedWorkspaceId.value;
  pendingDelete.value = null;
  if (plugin === null || workspaceId === null) {
    return;
  }
  void run(async () => {
    await api.plugin.delete({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
  });
}

function openSourceDir(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.open_source_dir({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }),
  );
}

function open(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    if (!plugin.added) {
      await api.plugin.update({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        added: true,
      });
    }
    if (!plugin.enabled) {
      await api.plugin.update({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        enabled: true,
      });
    }
    // 运行形态决定是否唤醒工作区主窗：Dock 由宿主打开主窗，Solo 只打开独立窗口。
    await api.plugin.run({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
  });
}

function close(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.plugin.close({ workspace_id: workspaceId, plugin_id: plugin.plugin_id }));
}

// 展开卡片时读取插件配置与 schema 快照。
async function loadConfig(plugin: PluginViewModel): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || !plugin.configurable) {
    return;
  }
  try {
    const result = await api.plugin.config.get({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
    });
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: result.config };
    pluginSchemas.value = {
      ...pluginSchemas.value,
      [plugin.plugin_id]: (plugin.meta?.config ?? {}) as JsonValue,
    };
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function saveConfigValue(
  plugin: PluginViewModel,
  key: string,
  value: JsonValue,
): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || savingConfig.value) {
    return;
  }
  savingConfig.value = true;
  const current = pluginConfigs.value[plugin.plugin_id] ?? {};
  const next: PluginConfig = { ...current, [key]: value };
  try {
    notice.value = null;
    const result = await api.plugin.config.save({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      config: next,
    });
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: result.config };
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    savingConfig.value = false;
  }
}

// 配置表单保存事件：更新插件配置并给出保存提示。
function onSaveConfig(plugin: PluginViewModel, payload: { key: string; value: JsonValue }): void {
  void saveConfigValue(plugin, payload.key, payload.value);
}

// 插件设置项弹窗内保存：把表单字段写回当前弹窗插件。
function onSaveConfigFromModal(key: string, value: JsonValue): void {
  const plugin = configPlugin.value;
  if (plugin === null) {
    return;
  }
  onSaveConfig(plugin, { key, value });
}

function toggleExpand(plugin: PluginViewModel): void {
  if (expandedPluginId.value === plugin.plugin_id) {
    expandedPluginId.value = null;
    return;
  }
  expandedPluginId.value = plugin.plugin_id;
  if (plugin.configurable) {
    void loadConfig(plugin);
  }
}

function openReadme(plugin: PluginViewModel): void {
  readmePlugin.value = plugin;
}

function pluginById(pluginId: string): PluginViewModel | null {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin;
    }
  }
  return null;
}

// 滚动到指定插件卡片；若定位面板是配置或授权，再滚动到卡片内对应区块。
async function scrollToPlugin(pluginId: string, panel: string): Promise<void> {
  await nextTick();
  const node = document.querySelector(`[data-plugin-id="${CSS.escape(pluginId)}"]`);
  if (!(node instanceof HTMLElement)) {
    return;
  }
  node.scrollIntoView({ behavior: "smooth", block: "center" });
  let selector = "";
  if (panel === "permissions") {
    selector = '[data-plugin-section="permissions"]';
  } else if (panel === "config") {
    selector = '[data-plugin-section="config"]';
  }
  if (selector.length === 0) {
    return;
  }
  const section = node.querySelector(selector);
  if (section instanceof HTMLElement) {
    section.scrollIntoView({ behavior: "smooth", block: "center" });
  }
}

// 鼠标移入被定位的插件卡片后收起高亮圈。
function dismissHighlight(): void {
  highlightPluginId.value = null;
}

watch(
  settingsFocus,
  (focus) => {
    if (focus === null || focus.workspace_id !== selectedWorkspaceId.value) {
      return;
    }
    highlightPluginId.value = focus.plugin_id;
    expandedPluginId.value = focus.plugin_id;
    void refresh(true).then(async () => {
      const plugin = pluginById(focus.plugin_id);
      if (plugin !== null) {
        await loadConfig(plugin);
      }
      await scrollToPlugin(focus.plugin_id, focus.panel);
    });
  },
  { immediate: true },
);
</script>

<template>
  <PageShell
    block="cogx-page-workspace-plugins"
    :title="t('workspacePlugins.title')"
    :description="
      t('workspacePlugins.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button
        variant="outline"
        bem="cogx-page-workspace-plugins__refresh-button"
        :loading="loading"
        @click="refresh(true)"
      >
        {{ t("workspacePlugins.refresh") }}
      </Button>
    </template>
    <div class="cogx-page-workspace-plugins__categories flex flex-wrap items-center gap-2">
      <Button
        v-for="item in [
          {
            id: 'private' as const,
            label: t('workspacePlugins.categoryPrivate'),
            count: categoryCounts.private,
          },
          {
            id: 'added' as const,
            label: t('workspacePlugins.categoryAdded'),
            count: categoryCounts.added,
          },
          {
            id: 'not_added' as const,
            label: t('workspacePlugins.categoryNotAdded'),
            count: categoryCounts.not_added,
          },
        ]"
        :key="item.id"
        :variant="category === item.id ? 'default' : 'outline'"
        size="sm"
        bem="cogx-page-workspace-plugins__category-button"
        @click="category = item.id"
      >
        {{ item.label }}（{{ item.count }}）
      </Button>
    </div>
    <PluginToolbar
      :search-text="searchText"
      :source-filter="sourceFilter"
      :enabled-filter="enabledFilter"
      :sources="sources"
      :shown="plugins.length"
      :total="total"
      @search="searchText = $event"
      @source="sourceFilter = $event"
      @enabled="enabledFilter = $event"
    />
    <p
      v-if="!loading && plugins.length === 0 && !hasActiveFilter"
      class="cogx-page-workspace-plugins__empty text-xs text-muted-foreground"
    >
      {{ t("workspacePlugins.emptyDir") }}
    </p>
    <p
      v-else-if="!loading && plugins.length === 0"
      class="cogx-page-workspace-plugins__empty-filter text-xs text-muted-foreground"
    >
      {{ t("workspacePlugins.emptyFilter") }}
    </p>
    <div class="cogx-page-workspace-plugins__list flex flex-col gap-2">
      <PluginCard
        v-for="plugin in plugins"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :expanded="expandedPluginId === plugin.plugin_id"
        :highlighted="highlightPluginId === plugin.plugin_id"
        :workspace-id="selectedWorkspaceId ?? ''"
        :busy="
          savingConfig &&
          (expandedPluginId === plugin.plugin_id || configPlugin?.plugin_id === plugin.plugin_id)
        "
        @toggle="toggleExpand(plugin)"
        @toggle-added="setAdded(plugin)"
        @set-enabled="setEnabled(plugin, $event)"
        @open="open(plugin)"
        @close="close(plugin)"
        @restart="restart(plugin)"
        @readme="openReadme(plugin)"
        @open-config="openConfig(plugin)"
        @auto-reload="setAutoReload(plugin, $event)"
        @navbar="setNavbar(plugin, $event)"
        @default-mode="setDefaultMode(plugin, $event)"
        @run-wallpaper="runInWallpaper(plugin)"
        @ask-clone="askClone(plugin)"
        @source-dir="openSourceDir(plugin)"
        @delete="askDeletePlugin(plugin)"
        @dismiss-highlight="dismissHighlight"
      />
    </div>
    <div v-if="hasMore" class="cogx-page-workspace-plugins__pagination flex justify-center">
      <Button
        variant="outline"
        bem="cogx-page-workspace-plugins__load-more-button"
        :loading="loadingMore"
        @click="refresh(false)"
      >
        {{ t("workspacePlugins.loadMore") }}
      </Button>
    </div>
    <PluginReadmeView
      v-if="readmePlugin !== null && selectedWorkspaceId !== null"
      :key="readmePlugin.plugin_id"
      :workspace-id="selectedWorkspaceId"
      :plugin-id="readmePlugin.plugin_id"
      :title="readmePlugin.title"
      @close="readmePlugin = null"
    />
    <ConfirmDialog
      :open="pendingDelete !== null"
      :title="t('workspacePlugins.delete')"
      :description="
        pendingDelete !== null
          ? t('workspacePlugins.confirmDelete', { title: pendingDelete.title })
          : ''
      "
      :confirm-text="t('workspacePlugins.delete')"
      :cancel-text="t('common.cancel')"
      destructive
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingDelete = null;
          }
        }
      "
      @confirm="confirmDeletePlugin"
    />
    <!-- 克隆确认弹窗：确认来源与目标目录，并可选择连同数据一起复制。 -->
    <Dialog
      :open="pendingClone !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            pendingClone = null;
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("workspacePlugins.confirmCloneTitle") }}</DialogTitle>
          <DialogDescription class="cogx-selectable break-all">
            {{
              pendingClone !== null
                ? t("workspacePlugins.confirmCloneMessage", {
                    title: pendingClone.title,
                    source: pendingClone.plugin_id,
                    target: ".cogx/plugins",
                  })
                : ""
            }}
          </DialogDescription>
        </DialogHeader>
        <div class="cogx-page-workspace-plugins__clone-field flex items-center gap-2">
          <Checkbox
            id="cogx-clone-with-data-dialog"
            :model-value="cloneWithData"
            @update:model-value="cloneWithData = $event === true"
          />
          <Label for="cogx-clone-with-data-dialog" class="cursor-pointer text-sm font-normal">
            {{ t("workspacePlugins.cloneWithData") }}
          </Label>
        </div>
        <DialogFooter class="gap-2">
          <Button
            variant="outline"
            bem="cogx-page-workspace-plugins__clone-cancel-button"
            @click="pendingClone = null"
          >
            {{ t("common.cancel") }}
          </Button>
          <Button bem="cogx-page-workspace-plugins__clone-confirm-button" @click="confirmClone">
            {{ t("workspacePlugins.clone") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <!-- 插件设置项弹窗：嵌在控制中心内的遮罩小窗，展示 meta.config 配置表单。 -->
    <Dialog
      :open="configPlugin !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            closeConfig();
          }
        }
      "
    >
      <DialogContent class="max-h-[80vh] overflow-y-auto sm:max-w-xl">
        <DialogHeader>
          <DialogTitle>
            {{
              configPlugin !== null
                ? t("workspacePlugins.configModalTitle", { title: configPlugin.title })
                : ""
            }}
          </DialogTitle>
          <DialogDescription>{{ t("workspacePlugins.configModalDesc") }}</DialogDescription>
        </DialogHeader>
        <PluginConfigForm
          v-if="configPlugin !== null"
          :config="pluginConfigs[configPlugin.plugin_id]"
          :schema="(configPlugin.meta?.config ?? {}) as JsonValue"
          :configurable="configPlugin.configurable"
          :busy="savingConfig"
          @save="onSaveConfigFromModal"
        />
        <DialogFooter>
          <Button
            variant="outline"
            bem="cogx-page-workspace-plugins__config-close-button"
            @click="closeConfig"
          >
            {{ t("common.close") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </PageShell>
</template>
