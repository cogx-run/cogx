<script setup lang="ts">
// 工作区 → 插件管理：卡片图标/占用/权限标签、原地展开配置表单与授权、说明书单屏、
// 收藏/启停/打开/克隆/删除/查看源码/随工作区启用/默认形态与自动重载。

import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginConfig } from "@shared/types/PluginConfig";
import type { PluginMode } from "@shared/types/PluginMode";
import type { PluginView } from "@shared/types/PluginView";
import type { JsonValue } from "@shared/types/serde_json/JsonValue";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@host-api/error";
import PluginCard from "@src/control/components/PluginCard.vue";
import PluginReadmeView from "@src/control/components/PluginReadmeView.vue";
import { collectPluginSources, filterPlugins } from "@src/control/plugin-filter";
import type { EnabledFilter } from "@src/control/plugin-filter";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;
const { selectedWorkspaceId, selectedWorkspace, domain, activeMenu, settingsFocus } = store;

const plugins = ref<PluginView[]>([]);
const searchText = ref("");
const sourceFilter = ref("all");
const enabledFilter = ref<EnabledFilter>("all");
const notice = ref<string | null>(null);
const loading = ref(false);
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
const readmePlugin = ref<PluginView | null>(null);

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
    plugins.value = await api.plugin.list(workspaceId);
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

async function run(operation: () => Promise<unknown>, message?: string): Promise<void> {
  notice.value = null;
  try {
    await operation();
    if (message !== undefined) {
      notice.value = message;
    }
    await refresh();
    await store.refreshWorkspaces(store.selectedWorkspaceId.value);
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

function setFavorite(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update(workspaceId, plugin.plugin_id, { favorited: !plugin.favorited }),
  );
}

function setEnabled(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.plugin.update(workspaceId, plugin.plugin_id, { enabled }));
}

function setAutoReload(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.plugin.update(workspaceId, plugin.plugin_id, { auto_reload: enabled }),
    t(enabled ? "workspacePlugins.autoReloadOn" : "workspacePlugins.autoReloadOff", {
      title: plugin.title,
    }),
  );
}

function setNavbar(plugin: PluginView, navbar: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.plugin.update(workspaceId, plugin.plugin_id, { navbar }),
    t(navbar ? "workspacePlugins.navbarShown" : "workspacePlugins.navbarHidden", {
      title: plugin.title,
    }),
  );
}

function setOpenWithWorkspace(plugin: PluginView, next: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.plugin.update(workspaceId, plugin.plugin_id, { open_with_workspace: next }),
    t(next ? "workspacePlugins.openWithWorkspaceOn" : "workspacePlugins.openWithWorkspaceOff", {
      title: plugin.title,
    }),
  );
}

function setDefaultMode(plugin: PluginView, next: string): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() =>
    api.plugin.update(workspaceId, plugin.plugin_id, { default_mode: next as PluginMode }),
  );
}

function setCloneWithData(pluginId: string, checked: boolean): void {
  cloneDataFlags.value = { ...cloneDataFlags.value, [pluginId]: checked };
}

function clone(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const withData = cloneDataFlags.value[plugin.plugin_id] === true;
  void run(async () => {
    const cloned = await api.plugin.clone(workspaceId, plugin.plugin_id, withData);
    notice.value = t(withData ? "workspacePlugins.clonedWithData" : "workspacePlugins.cloned", {
      id: cloned.plugin_id,
    });
    cloneDataFlags.value = { ...cloneDataFlags.value, [plugin.plugin_id]: false };
  });
}

function deletePlugin(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  if (!window.confirm(t("workspacePlugins.confirmDelete", { title: plugin.title }))) {
    return;
  }
  void run(async () => {
    await api.plugin.delete(workspaceId, plugin.plugin_id);
    notice.value = t("workspacePlugins.deleted", { title: plugin.title });
  });
}

function openSourceDir(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.plugin.openSourceDir(workspaceId, plugin.plugin_id));
}

function open(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    if (!plugin.favorited) {
      await api.plugin.update(workspaceId, plugin.plugin_id, { favorited: true });
    }
    if (!plugin.enabled) {
      await api.plugin.update(workspaceId, plugin.plugin_id, { enabled: true });
    }
    const workspace = selectedWorkspace.value;
    if (workspace !== null && !workspace.open) {
      await api.workspace.open(workspaceId);
    }
    await api.plugin.open(workspaceId, plugin.plugin_id);
  });
}

function close(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.plugin.close(workspaceId, plugin.plugin_id));
}

// 展开卡片时读取插件配置与 schema 快照。
async function loadConfig(plugin: PluginView): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null || !plugin.configurable) {
    return;
  }
  try {
    const info = await api.plugin.config.get(workspaceId, plugin.plugin_id);
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: info.config };
    pluginSchemas.value = { ...pluginSchemas.value, [plugin.plugin_id]: info.schema };
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

async function saveConfigValue(plugin: PluginView, key: string, value: JsonValue): Promise<void> {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  const current = pluginConfigs.value[plugin.plugin_id] ?? {};
  const next: PluginConfig = { ...current, [key]: value };
  try {
    notice.value = null;
    const saved = await api.plugin.config.set(workspaceId, plugin.plugin_id, next);
    pluginConfigs.value = { ...pluginConfigs.value, [plugin.plugin_id]: saved };
    notice.value = t("workspacePlugins.configSaved", { title: plugin.title });
  } catch (error) {
    notice.value = errorMessage(error);
  }
}

// 配置表单保存事件：更新插件配置并给出保存提示。
function onSaveConfig(plugin: PluginView, payload: { key: string; value: JsonValue }): void {
  void saveConfigValue(plugin, payload.key, payload.value);
}

function toggleExpand(plugin: PluginView): void {
  if (expandedPluginId.value === plugin.plugin_id) {
    expandedPluginId.value = null;
    return;
  }
  expandedPluginId.value = plugin.plugin_id;
  if (plugin.configurable) {
    void loadConfig(plugin);
  }
}

function openReadme(plugin: PluginView): void {
  readmePlugin.value = plugin;
}

function pluginById(pluginId: string): PluginView | null {
  for (const plugin of plugins.value) {
    if (plugin.plugin_id === pluginId) {
      return plugin;
    }
  }
  return null;
}

const listener = (event: string): void => {
  if (event === "plugins-changed") {
    void refresh();
  }
};

watch([selectedWorkspaceId, domain, activeMenu], () => {
  if (domain.value === "workspace" && activeMenu.value === "plugins") {
    void refresh();
  }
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

onMounted(() => {
  store.pushListeners.add(listener);
  void refresh();
});

onBeforeUnmount(() => {
  store.pushListeners.delete(listener);
});
</script>

<template>
  <section class="flex flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-sm">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <div>
        <h2 class="text-sm font-semibold text-slate-900">{{ t("workspacePlugins.title") }}</h2>
        <p class="text-xs text-slate-500">
          {{
            t("workspacePlugins.desc", {
              name: selectedWorkspace?.name ?? t("common.notSelectedWorkspace"),
            })
          }}
        </p>
      </div>
      <button
        type="button"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
        @click="refresh"
      >
        {{ t("workspacePlugins.refresh") }}
      </button>
    </div>
    <p v-if="notice !== null" class="text-xs text-amber-600">{{ notice }}</p>
    <div class="flex flex-wrap items-center gap-2">
      <input
        v-model="searchText"
        class="w-64 rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-900 placeholder:text-slate-400"
        :placeholder="t('workspacePlugins.searchPlaceholder')"
      />
      <select
        v-model="sourceFilter"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      >
        <option value="all">{{ t("workspacePlugins.allSources") }}</option>
        <option v-for="source in sources" :key="source" :value="source">{{ source }}</option>
      </select>
      <select
        v-model="enabledFilter"
        class="rounded border border-slate-300 bg-white px-2 py-1 text-xs"
      >
        <option value="all">{{ t("workspacePlugins.allStates") }}</option>
        <option value="enabled">{{ t("workspacePlugins.enabled") }}</option>
        <option value="disabled">{{ t("workspacePlugins.disabled") }}</option>
      </select>
      <span class="text-[11px] text-slate-500">
        {{
          t("workspacePlugins.count", {
            shown: filtered.length,
            total: plugins.length,
          })
        }}
      </span>
    </div>
    <p v-if="loading" class="text-xs text-slate-400">{{ t("workspacePlugins.loading") }}</p>
    <p v-else-if="plugins.length === 0" class="text-xs text-slate-400">
      {{ t("workspacePlugins.emptyDir") }}
    </p>
    <p v-else-if="filtered.length === 0" class="text-xs text-slate-400">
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
        @delete="deletePlugin(plugin)"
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
  </section>
</template>
