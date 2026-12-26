<script setup lang="ts">
// 工作区 → 插件管理：卡片图标/占用/权限标签、原地展开配置表单与授权、说明书单屏、
// 收藏/启停/打开/克隆/删除/查看源码/随工作区启用/默认形态与自动重载。

import { computed, nextTick, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@cogx/shared/types/PluginConfig";
import type { PluginMode } from "@cogx/shared/types/PluginMode";
import type { PluginViewModel } from "@src/ui/plugin-model";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { useControlStore } from "@src/control/context";
import { useActivePage } from "@src/control/composables/useActivePage";
import { usePageNotice } from "@src/control/composables/usePageNotice";
import { useDraft } from "@src/control/composables/useDraft";
import { errorMessage } from "@cogx/ui-api";
import { Button } from "@src/components/ui/button";
import ConfirmDialog from "@src/components/common/ConfirmDialog.vue";
import PageShell from "@src/components/common/PageShell.vue";
import PluginCard from "@src/control/components/PluginCard.vue";
import PluginReadmeView from "@src/control/components/PluginReadmeView.vue";
import PluginToolbar from "@src/control/pages/workspace/PluginToolbar.vue";
import { collectPluginSources, filterPlugins } from "@src/control/pages/workspace/plugin-filter";
import type { EnabledFilter } from "@src/control/pages/workspace/plugin-filter";
import { loadPluginModels } from "@src/ui/plugin-model";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, settingsFocus } = store;

const plugins = ref<PluginViewModel[]>([]);
const searchText = useDraft("plugins.searchText", "");
const sourceFilter = useDraft("plugins.sourceFilter", "all");
const enabledFilter = ref<EnabledFilter>("all");
const loading = ref(false);
const savingConfig = ref(false);
// 每张插件卡片的「连同数据一起克隆」选项，默认不勾选。
const cloneDataFlags = ref<{ [key: string]: boolean }>({});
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

const sources = computed(() => collectPluginSources(plugins.value));
const filtered = computed(() =>
  filterPlugins(plugins.value, {
    search: searchText.value,
    source: sourceFilter.value,
    enabled: enabledFilter.value,
  }),
);

async function refresh(): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    plugins.value = [];
    return;
  }
  loading.value = true;
  try {
    plugins.value = await loadPluginModels(api, workspaceId, {
      includeRuntime: true,
      includePermissions: true,
      includeUsage: true,
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 插件变更后同步刷新工作区列表，更新插件数量等摘要信息。
async function refreshWithWorkspaces(): Promise<void> {
  await refresh();
  await store.refreshWorkspaces(store.selectedWorkspaceId.value);
}

const { notice, run } = usePageNotice(refreshWithWorkspaces);

function setFavorite(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.set({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      favorited: !plugin.favorited,
    }),
  );
}

function setEnabled(plugin: PluginViewModel, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.set({ workspace_id: workspaceId, plugin_id: plugin.plugin_id, enabled }),
  );
}

function setAutoReload(plugin: PluginViewModel, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () =>
      api.plugin.set({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        auto_reload: enabled,
      }),
    t(enabled ? "workspacePlugins.autoReloadOn" : "workspacePlugins.autoReloadOff", {
      title: plugin.title,
    }),
  );
}

function setNavbar(plugin: PluginViewModel, navbar: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.plugin.set({ workspace_id: workspaceId, plugin_id: plugin.plugin_id, navbar }),
    t(navbar ? "workspacePlugins.navbarShown" : "workspacePlugins.navbarHidden", {
      title: plugin.title,
    }),
  );
}

function setOpenWithWorkspace(plugin: PluginViewModel, next: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () =>
      api.plugin.set({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        open_with_workspace: next,
      }),
    t(next ? "workspacePlugins.openWithWorkspaceOn" : "workspacePlugins.openWithWorkspaceOff", {
      title: plugin.title,
    }),
  );
}

function setDefaultMode(plugin: PluginViewModel, next: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.set({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      default_mode: next as PluginMode,
    }),
  );
}

function setCloneWithData(pluginId: string, checked: boolean): void {
  cloneDataFlags.value = { ...cloneDataFlags.value, [pluginId]: checked };
}

function clone(plugin: PluginViewModel): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const withData = cloneDataFlags.value[plugin.plugin_id] === true;
  void run(async () => {
    const result = await api.plugin.clone({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      copy_data: withData,
    });
    notice.value = t(withData ? "workspacePlugins.clonedWithData" : "workspacePlugins.cloned", {
      id: result.plugin.plugin_id,
    });
    cloneDataFlags.value = { ...cloneDataFlags.value, [plugin.plugin_id]: false };
  });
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
    notice.value = t("workspacePlugins.deleted", { title: plugin.title });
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
    if (!plugin.favorited) {
      await api.plugin.set({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        favorited: true,
      });
    }
    if (!plugin.enabled) {
      await api.plugin.set({
        workspace_id: workspaceId,
        plugin_id: plugin.plugin_id,
        enabled: true,
      });
    }
    const workspace = selectedWorkspace.value;
    if (workspace !== null && !workspace.open) {
      await api.workspace.open({ workspace_id: workspaceId });
    }
    await api.plugin.open({ workspace_id: workspaceId, plugin_id: plugin.plugin_id });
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
    const result = await api.plugin.config.set({
      workspace_id: workspaceId,
      plugin_id: plugin.plugin_id,
      config: next,
    });
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: result.config };
    notice.value = t("workspacePlugins.configSaved", { title: plugin.title });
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

useActivePage({
  domain: "workspace",
  menu: "plugins",
  refresh,
  pushEvents: ["plugins-changed"],
});

// 滚动到指定插件卡片；列表渲染完成后执行。
async function scrollToPlugin(pluginId: string): Promise<void> {
  await nextTick();
  const node = document.querySelector(`[data-plugin-id="${pluginId}"]`);
  if (node instanceof HTMLElement) {
    node.scrollIntoView({ behavior: "smooth", block: "center" });
  }
}

watch(
  settingsFocus,
  (focus) => {
    if (focus === null || focus.workspace_id !== selectedWorkspaceId.value) {
      return;
    }
    highlightPluginId.value = focus.plugin_id;
    expandedPluginId.value = focus.plugin_id;
    void refresh().then(async () => {
      const plugin = pluginById(focus.plugin_id);
      if (plugin !== null) {
        await loadConfig(plugin);
      }
      await scrollToPlugin(focus.plugin_id);
    });
  },
  { immediate: true },
);
</script>

<template>
  <PageShell
    :title="t('workspacePlugins.title')"
    :description="
      t('workspacePlugins.desc', {
        name: selectedWorkspace?.name ?? t('common.notSelectedWorkspace'),
      })
    "
  >
    <template #actions>
      <Button variant="outline" :loading="loading" @click="refresh">
        {{ t("workspacePlugins.refresh") }}
      </Button>
    </template>
    <PluginToolbar
      :search-text="searchText"
      :source-filter="sourceFilter"
      :enabled-filter="enabledFilter"
      :sources="sources"
      :shown="filtered.length"
      :total="plugins.length"
      @search="searchText = $event"
      @source="sourceFilter = $event"
      @enabled="enabledFilter = $event"
    />
    <p v-if="loading" class="text-xs text-muted-foreground">{{ t("workspacePlugins.loading") }}</p>
    <p v-else-if="plugins.length === 0" class="text-xs text-muted-foreground">
      {{ t("workspacePlugins.emptyDir") }}
    </p>
    <p v-else-if="filtered.length === 0" class="text-xs text-muted-foreground">
      {{ t("workspacePlugins.emptyFilter") }}
    </p>
    <div class="flex flex-col gap-2">
      <PluginCard
        v-for="plugin in filtered"
        :key="plugin.plugin_id"
        :plugin="plugin"
        :expanded="expandedPluginId === plugin.plugin_id"
        :highlighted="highlightPluginId === plugin.plugin_id"
        :clone-with-data="cloneDataFlags[plugin.plugin_id] === true"
        :config="pluginConfigs[plugin.plugin_id]"
        :schema="pluginSchemas[plugin.plugin_id]"
        :workspace-id="selectedWorkspaceId ?? ''"
        :busy="savingConfig && expandedPluginId === plugin.plugin_id"
        @toggle="toggleExpand(plugin)"
        @favorite="setFavorite(plugin)"
        @set-enabled="setEnabled(plugin, $event)"
        @open="open(plugin)"
        @close="close(plugin)"
        @readme="openReadme(plugin)"
        @auto-reload="setAutoReload(plugin, $event)"
        @navbar="setNavbar(plugin, $event)"
        @open-with-workspace="setOpenWithWorkspace(plugin, $event)"
        @default-mode="setDefaultMode(plugin, $event)"
        @clone-with-data="setCloneWithData(plugin.plugin_id, $event)"
        @clone="clone(plugin)"
        @source-dir="openSourceDir(plugin)"
        @delete="askDeletePlugin(plugin)"
        @save-config="onSaveConfig(plugin, $event)"
      />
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
  </PageShell>
</template>
