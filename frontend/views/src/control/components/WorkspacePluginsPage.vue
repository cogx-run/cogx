<script setup lang="ts">
// 工作区 → 插件管理：搜索筛选、收藏/启停/打开/自动重载/克隆、内置插件只读标识与权限编辑。

import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import type { PluginView } from "@shared/types/PluginView";
import { useControlStore } from "@src/control/context";
import { errorMessage } from "@src/api/error";
import PermissionEditorHost from "@src/control/components/PermissionEditorHost.vue";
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
    plugins.value = await api.listPlugins(workspaceId);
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

// 内置插件来源固定在安装包只读目录，不可删除、卸载或查看源码。
function isBuiltIn(plugin: PluginView): boolean {
  return plugin.source === "built-in";
}

function setFavorite(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.setPluginFavorite(workspaceId, plugin.plugin_id, !plugin.favorited));
}

function setEnabled(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.setPluginEnabled(workspaceId, plugin.plugin_id, enabled));
}

function setAutoReload(plugin: PluginView, enabled: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.setPluginAutoReload(workspaceId, plugin.plugin_id, enabled),
    t(enabled ? "workspacePlugins.autoReloadOn" : "workspacePlugins.autoReloadOff", {
      title: plugin.title,
    }),
  );
}

// 切换插件导航栏显示；写入 plugins.json 的覆盖值，运行中的页面即时挂载或卸载。
function setNavbar(plugin: PluginView, navbar: boolean): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(
    () => api.setPluginNavbar(workspaceId, plugin.plugin_id, navbar),
    t(navbar ? "workspacePlugins.navbarShown" : "workspacePlugins.navbarHidden", {
      title: plugin.title,
    }),
  );
}

// 切换卡片上「连同数据一起克隆」选项。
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
    const cloned = await api.clonePlugin(workspaceId, plugin.plugin_id, withData);
    notice.value = t(withData ? "workspacePlugins.clonedWithData" : "workspacePlugins.cloned", {
      id: cloned.plugin_id,
    });
    cloneDataFlags.value = { ...cloneDataFlags.value, [plugin.plugin_id]: false };
  });
}

function open(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(async () => {
    if (!plugin.favorited) {
      await api.setPluginFavorite(workspaceId, plugin.plugin_id, true);
    }
    if (!plugin.enabled) {
      await api.setPluginEnabled(workspaceId, plugin.plugin_id, true);
    }
    const workspace = selectedWorkspace.value;
    if (workspace !== null && !workspace.open) {
      await api.openWorkspace(workspaceId);
    }
    await api.openPlugin(workspaceId, plugin.plugin_id);
  });
}

function close(plugin: PluginView): void {
  const workspaceId = selectedWorkspaceId.value;
  if (workspaceId === null) {
    return;
  }
  void run(() => api.closePlugin(workspaceId, plugin.plugin_id));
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
    void refresh().then(() => scrollToPlugin(focus.plugin_id));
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
      <div
        v-for="plugin in filtered"
        :key="plugin.plugin_id"
        :data-plugin-id="plugin.plugin_id"
        class="flex flex-col gap-1.5 rounded border border-slate-200 bg-slate-50/70 p-3"
        :class="highlightPluginId === plugin.plugin_id ? 'ring-2 ring-sky-400' : ''"
      >
        <div class="flex flex-wrap items-center justify-between gap-2">
          <div class="min-w-0">
            <p class="truncate text-xs font-medium text-slate-900">{{ plugin.title }}</p>
            <p class="truncate text-[11px] text-slate-500">
              {{ plugin.plugin_id }} · v{{ plugin.version }} · {{ plugin.source }}
            </p>
          </div>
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
        <template v-if="plugin.installed">
          <label
            v-if="plugin.favorited && !isBuiltIn(plugin)"
            class="flex items-center gap-1.5 text-[11px] text-slate-600"
          >
            <input
              type="checkbox"
              :checked="plugin.auto_reload"
              @change="setAutoReload(plugin, ($event.target as HTMLInputElement).checked)"
            />
            {{ t("workspacePlugins.autoReload") }}
          </label>
          <label class="flex items-center gap-1.5 text-[11px] text-slate-600">
            <input
              type="checkbox"
              :checked="plugin.navbar"
              @change="setNavbar(plugin, ($event.target as HTMLInputElement).checked)"
            />
            {{ t("workspacePlugins.navbar") }}
          </label>
          <label
            v-if="!isBuiltIn(plugin)"
            class="flex items-center gap-1.5 text-[11px] text-slate-600"
          >
            <input
              type="checkbox"
              :checked="cloneDataFlags[plugin.plugin_id] === true"
              @change="
                setCloneWithData(plugin.plugin_id, ($event.target as HTMLInputElement).checked)
              "
            />
            {{ t("workspacePlugins.cloneWithData") }}
          </label>
          <div class="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="setFavorite(plugin)"
            >
              {{
                plugin.favorited ? t("workspacePlugins.unfavorite") : t("workspacePlugins.favorite")
              }}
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
              v-if="!plugin.running"
              type="button"
              class="rounded bg-sky-600 px-2 py-1 text-xs font-medium text-white hover:bg-sky-500"
              @click="open(plugin)"
            >
              {{
                plugin.enabled ? t("workspacePlugins.open") : t("workspacePlugins.enableAndOpen")
              }}
            </button>
            <button
              v-else
              type="button"
              class="rounded border border-rose-300 bg-white px-2 py-1 text-xs text-rose-600 hover:bg-rose-50"
              @click="close(plugin)"
            >
              {{ t("workspacePlugins.close") }}
            </button>
            <button
              v-if="!isBuiltIn(plugin)"
              type="button"
              class="rounded border border-slate-300 bg-white px-2 py-1 text-xs text-slate-700 hover:border-sky-500"
              @click="clone(plugin)"
            >
              {{ t("workspacePlugins.clone") }}
            </button>
          </div>
          <PermissionEditorHost
            v-if="selectedWorkspaceId !== null"
            :workspace-id="selectedWorkspaceId"
            :plugin-id="plugin.plugin_id"
          />
        </template>
      </div>
    </div>
  </section>
</template>
