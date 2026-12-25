<script setup lang="ts">
// CogX 控制中心 Vue 根组件：全域切换器 + 左侧菜单 + 右侧单功能页。

import { computed, provide, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import ControlDomainSwitcher from "@src/control/components/ControlDomainSwitcher.vue";
import GlobalAppearancePage from "@src/control/pages/global/GlobalAppearancePage.vue";
import GlobalBackupsPage from "@src/control/pages/global/GlobalBackupsPage.vue";
import GlobalCachePage from "@src/control/pages/global/GlobalCachePage.vue";
import GlobalExitPage from "@src/control/pages/global/GlobalExitPage.vue";
import GlobalLanguagePage from "@src/control/pages/global/GlobalLanguagePage.vue";
import GlobalLogsPage from "@src/control/pages/global/GlobalLogsPage.vue";
import GlobalStartupPage from "@src/control/pages/global/GlobalStartupPage.vue";
import GlobalSystemPage from "@src/control/pages/global/GlobalSystemPage.vue";
import GlobalWorkspacePage from "@src/control/pages/global/GlobalWorkspacePage.vue";
import WorkspaceDataPage from "@src/control/pages/workspace/WorkspaceDataPage.vue";
import WorkspaceDockPage from "@src/control/pages/workspace/WorkspaceDockPage.vue";
import WorkspaceImportPage from "@src/control/pages/workspace/WorkspaceImportPage.vue";
import WorkspacePluginsPage from "@src/control/pages/workspace/WorkspacePluginsPage.vue";
import WorkspacePrefsPage from "@src/control/pages/workspace/WorkspacePrefsPage.vue";
import WorkspacePresetsPage from "@src/control/pages/workspace/WorkspacePresetsPage.vue";
import WorkspaceRunningPage from "@src/control/pages/workspace/WorkspaceRunningPage.vue";
import WorkspaceThemePage from "@src/control/pages/workspace/WorkspaceThemePage.vue";
import WorkspaceTrashPage from "@src/control/pages/workspace/WorkspaceTrashPage.vue";
import WorkshopMountPage from "@src/control/pages/workshop/WorkshopMountPage.vue";
import WorkshopPlaceholderPage from "@src/control/pages/workshop/WorkshopPlaceholderPage.vue";
import { CONTROL_STORE_KEY } from "@src/control/context";
import {
  GLOBAL_MENUS,
  WORKSHOP_MENUS,
  WORKSPACE_MENUS,
  createControlStore,
  workshopTitleKey,
} from "@src/control/store";

const { t } = useI18n();
const props = defineProps<{ client: HostClient }>();
const store = createControlStore(props.client);
provide(CONTROL_STORE_KEY, store);
const { domain, activeMenu, notice, selectedWorkspaceId } = store;

/// 限流弹窗数据：首次超限时由宿主推送，控制中心展示一次并允许禁用插件。
interface RateLimitAlert {
  workspace_id: string;
  plugin_id: string;
}
const rateLimitAlert = ref<RateLimitAlert | null>(null);
let dismissRateLimitAlert = (): void => {};
let disableRateLimitedPlugin = (): void => {};

// 接收宿主限流提示：只保留最新一条，按钮可禁用插件。
function handleRateLimitAlert(data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const workspaceId = data["workspace_id"];
  const pluginId = data["plugin_id"];
  if (typeof workspaceId !== "string" || typeof pluginId !== "string") {
    return;
  }
  rateLimitAlert.value = { workspace_id: workspaceId, plugin_id: pluginId };
}
dismissRateLimitAlert = () => {
  rateLimitAlert.value = null;
};
disableRateLimitedPlugin = () => {
  const alert = rateLimitAlert.value;
  if (alert === null) {
    return;
  }
  void store.client.api.plugin
    .set({ workspace_id: alert.workspace_id, plugin_id: alert.plugin_id, enabled: false })
    .catch((error: unknown) => {
      store.setNotice(errorMessage(error));
    })
    .finally(() => {
      rateLimitAlert.value = null;
    });
};

const menuItems = computed(() => {
  if (domain.value === "global") {
    return GLOBAL_MENUS;
  }
  if (domain.value === "workshop") {
    return WORKSHOP_MENUS;
  }
  return WORKSPACE_MENUS;
});

const placeholderTitle = computed(() => {
  return t(workshopTitleKey(activeMenu.value));
});

function selectMenu(menu: string): void {
  store.selectMenu(menu);
}

// 处理 openUrl 的 settings/open 定位推送：切到对应工作区插件管理并高亮目标插件。
function handleSettingsOpen(data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const workspaceId = data["workspace_id"];
  const pluginId = data["plugin_id"];
  const panel = data["panel"];
  if (typeof workspaceId !== "string" || typeof pluginId !== "string") {
    return;
  }
  store.openWorkspaceDomain(workspaceId, "plugins");
  const previousNonce = store.settingsFocus.value?.nonce ?? 0;
  store.settingsFocus.value = {
    workspace_id: workspaceId,
    plugin_id: pluginId,
    panel: typeof panel === "string" ? panel : "permissions",
    nonce: previousNonce + 1,
  };
}

// 处理宿主推送：交由各页面监听器处理，并刷新工作区列表。
props.client.api.onPush((event, data) => {
  for (const listener of store.pushListeners) {
    listener(event, data);
  }
  if (event === "workspaces-changed") {
    void store.refreshWorkspaces(store.selectedWorkspaceId.value);
  }
  if (event === "settings-open") {
    handleSettingsOpen(data);
  }
  if (event === "plugin-rate-limit") {
    handleRateLimitAlert(data);
  }
  if (event === "theme-changed" && data !== null && typeof data === "object") {
    const workspaceId = (data as Record<string, unknown>)["workspace_id"];
    if (workspaceId === null || workspaceId === undefined) {
      window.location.reload();
    }
  }
});

void store.refreshWorkspaces(null);
</script>

<template>
  <div class="flex h-screen w-screen flex-col bg-slate-50 text-sm text-slate-900">
    <header class="flex h-12 shrink-0 items-center gap-3 border-b border-slate-200 bg-white px-4">
      <h1 class="shrink-0 text-base font-semibold text-slate-900">{{ t("shell.title") }}</h1>
      <ControlDomainSwitcher />
      <span class="ml-auto text-[11px] text-slate-400">{{ t("shell.subtitle") }}</span>
    </header>
    <div
      v-if="notice !== null"
      class="mx-4 mt-3 shrink-0 rounded border border-amber-300 bg-amber-50 px-3 py-2 text-xs text-amber-700"
    >
      {{ notice }}
    </div>
    <div class="flex min-h-0 flex-1">
      <aside
        class="flex w-48 shrink-0 flex-col gap-1 overflow-y-auto border-r border-slate-200 bg-white p-3"
      >
        <button
          v-for="item in menuItems"
          :key="item.id"
          type="button"
          class="w-full rounded px-3 py-2 text-left text-xs"
          :class="
            activeMenu === item.id
              ? 'bg-sky-100 font-medium text-sky-700'
              : 'text-slate-600 hover:bg-slate-100'
          "
          @click="selectMenu(item.id)"
        >
          {{ t(item.labelKey) }}
        </button>
        <p class="mt-auto px-2 pt-4 text-[10px] leading-relaxed text-slate-400">
          {{ t("shell.asideHint") }}
        </p>
      </aside>
      <main class="min-w-0 flex-1 overflow-y-auto p-6">
        <div v-if="domain === 'global'" class="flex flex-col gap-5">
          <GlobalWorkspacePage v-show="activeMenu === 'workspaces'" />
          <GlobalAppearancePage v-show="activeMenu === 'appearance'" />
          <GlobalStartupPage v-show="activeMenu === 'startup'" />
          <GlobalExitPage v-show="activeMenu === 'exit'" />
          <GlobalSystemPage v-show="activeMenu === 'system'" />
          <GlobalLanguagePage v-show="activeMenu === 'language'" />
          <GlobalLogsPage v-show="activeMenu === 'logs'" />
          <GlobalBackupsPage v-show="activeMenu === 'backups'" />
          <GlobalCachePage v-show="activeMenu === 'cache'" />
        </div>
        <div v-else-if="domain === 'workshop'" class="flex flex-col gap-5">
          <WorkshopMountPage v-show="activeMenu === 'mount'" />
          <WorkshopPlaceholderPage v-show="activeMenu !== 'mount'" :title="placeholderTitle" />
        </div>
        <div v-else class="flex flex-col gap-5">
          <div
            v-if="selectedWorkspaceId === null"
            class="rounded-lg border border-slate-200 bg-white p-6 text-xs text-slate-500 shadow-sm"
          >
            {{ t("shell.noWorkspace") }}
          </div>
          <template v-else>
            <WorkspacePrefsPage v-show="activeMenu === 'prefs'" />
            <WorkspaceThemePage v-show="activeMenu === 'theme'" />
            <WorkspaceRunningPage v-show="activeMenu === 'running'" />
            <WorkspacePluginsPage v-show="activeMenu === 'plugins'" />
            <WorkspacePresetsPage v-show="activeMenu === 'presets'" />
            <WorkspaceDockPage v-show="activeMenu === 'dock'" />
            <WorkspaceImportPage v-show="activeMenu === 'import'" />
            <WorkspaceDataPage v-show="activeMenu === 'data'" />
            <WorkspaceTrashPage v-show="activeMenu === 'trash'" />
          </template>
        </div>
      </main>
    </div>
    <div
      v-if="rateLimitAlert !== null"
      class="fixed inset-0 z-50 flex items-center justify-center bg-slate-900/40 p-6"
    >
      <div
        class="flex w-full max-w-md flex-col gap-3 rounded-lg border border-slate-200 bg-white p-4 shadow-xl"
      >
        <h2 class="text-sm font-semibold text-slate-900">{{ t("rateLimitAlert.title") }}</h2>
        <p class="break-all text-xs text-slate-600">
          {{ t("rateLimitAlert.message", { plugin: rateLimitAlert.plugin_id }) }}
        </p>
        <div class="flex justify-end gap-2">
          <button
            type="button"
            class="rounded border border-slate-300 bg-white px-3 py-1 text-xs text-slate-700 hover:border-slate-400"
            @click="dismissRateLimitAlert()"
          >
            {{ t("rateLimitAlert.dismiss") }}
          </button>
          <button
            type="button"
            class="rounded bg-rose-600 px-3 py-1 text-xs font-medium text-white hover:bg-rose-500"
            @click="disableRateLimitedPlugin()"
          >
            {{ t("rateLimitAlert.disable") }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>
