<script setup lang="ts">
// CogX 控制中心 Vue 根组件：顶栏域切换器 + 分组侧栏 + 右侧单功能页。

import { computed, defineAsyncComponent, provide, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import ControlDomainSwitcher from "@src/control/components/ControlDomainSwitcher.vue";
import WindowTitleBar from "@src/components/WindowTitleBar.vue";
import { Button } from "@src/components/ui/button";
import { refreshThemeLinks } from "@src/theme-links";

// 控制中心各功能页拆成独立异步 chunk，避免首屏主包过大；v-show 保持已加载页面状态。
const GlobalAppearancePage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalAppearancePage.vue"),
);
const GlobalBackupsPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalBackupsPage.vue"),
);
const GlobalCachePage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalCachePage.vue"),
);
const GlobalExitPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalExitPage.vue"),
);
const GlobalLanguagePage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalLanguagePage.vue"),
);
const GlobalLogsPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalLogsPage.vue"),
);
const GlobalStartupPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalStartupPage.vue"),
);
const GlobalSystemPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalSystemPage.vue"),
);
const GlobalWorkspacePage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalWorkspacePage.vue"),
);
const WorkspaceDataPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceDataPage.vue"),
);
const WorkspaceDockPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceDockPage.vue"),
);
const WorkspaceImportPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceImportPage.vue"),
);
const WorkspacePluginsPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspacePluginsPage.vue"),
);
const WorkspacePrefsPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspacePrefsPage.vue"),
);
const WorkspacePresetsPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspacePresetsPage.vue"),
);
const WorkspaceRunningPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceRunningPage.vue"),
);
const WorkspaceThemePage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceThemePage.vue"),
);
const WorkspaceTrashPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspaceTrashPage.vue"),
);
const WorkshopMountPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopMountPage.vue"),
);
const WorkshopPlaceholderPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopPlaceholderPage.vue"),
);
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { CONTROL_STORE_KEY } from "@src/control/context";
import { CONTROL_NAV } from "@src/control/navigation";
import { createControlStore, workshopTitleKey } from "@src/control/store";

const { t } = useI18n();
const props = defineProps<{ client: HostClient }>();
const store = createControlStore(props.client);
provide(CONTROL_STORE_KEY, store);
const { domain, activeMenu, notice, selectedWorkspaceId } = store;

/// 限流弹窗数据：首次超限时由宿主推送，控制中心展示一次并允许禁用作品。
interface RateLimitAlert {
  workspace_id: string;
  plugin_id: string;
}

const rateLimitAlert = ref<RateLimitAlert | null>(null);

// 接收宿主限流提示：只保留最新一条，按钮可禁用作品。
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

function dismissRateLimitAlert(): void {
  rateLimitAlert.value = null;
}

function disableRateLimitedPlugin(): void {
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
}

const navGroups = computed(() => CONTROL_NAV[domain.value]);

const placeholderTitle = computed(() => {
  return t(workshopTitleKey(activeMenu.value));
});

function selectMenu(menu: string): void {
  store.selectMenu(menu);
}

// 处理 openUrl 的 settings/open 定位推送：切到对应工作区作品管理并高亮目标作品。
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
      void refreshThemeLinks(props.client);
    }
  }
});

void store.refreshWorkspaces(null);
</script>

<template>
  <div
    class="cogx-window-shell cogx-window-shell--host flex h-screen w-screen flex-col overflow-hidden"
  >
    <WindowTitleBar :client="client" :title="t('labels.control_window_title')" />
    <header class="flex h-14 shrink-0 items-center gap-3 border-b border-border bg-background px-4">
      <ControlDomainSwitcher />
    </header>
    <div
      v-if="notice !== null"
      class="mx-6 mt-4 shrink-0 rounded-lg border border-border bg-muted px-4 py-2 text-sm text-foreground"
    >
      {{ notice }}
    </div>
    <div class="flex min-h-0 flex-1">
      <aside
        class="flex w-[220px] shrink-0 flex-col gap-4 overflow-y-auto border-r border-sidebar-border bg-sidebar p-3 text-sidebar-foreground"
      >
        <nav v-for="group in navGroups" :key="group.id" class="flex flex-col gap-1">
          <p class="px-2 pb-1 text-xs font-medium text-muted-foreground">
            {{ t(group.labelKey) }}
          </p>
          <button
            v-for="item in group.items"
            :key="item.id"
            type="button"
            class="flex w-full items-center gap-2 rounded-lg px-2.5 py-2 text-left text-sm transition-colors"
            :class="
              activeMenu === item.id
                ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
                : 'text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground'
            "
            @click="selectMenu(item.id)"
          >
            <component :is="item.icon" class="size-4 shrink-0" />
            <span class="truncate">{{ t(item.labelKey) }}</span>
          </button>
        </nav>
      </aside>
      <main class="min-w-0 flex-1 overflow-y-auto bg-background">
        <div class="mx-auto flex w-full max-w-[1120px] flex-col gap-6 px-6 py-6">
          <div v-if="domain === 'global'" class="flex flex-col gap-6">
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
          <div v-else-if="domain === 'workshop'" class="flex flex-col gap-6">
            <WorkshopMountPage v-show="activeMenu === 'mount'" />
            <WorkshopPlaceholderPage v-show="activeMenu !== 'mount'" :title="placeholderTitle" />
          </div>
          <div v-else class="flex flex-col gap-6">
            <section
              v-if="selectedWorkspaceId === null"
              class="rounded-lg border border-border bg-card p-6 text-sm text-muted-foreground"
            >
              {{ t("shell.noWorkspace") }}
            </section>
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
        </div>
      </main>
    </div>
    <Dialog
      :open="rateLimitAlert !== null"
      @update:open="
        (open: boolean) => {
          if (!open) {
            dismissRateLimitAlert();
          }
        }
      "
    >
      <DialogContent class="sm:max-w-md">
        <DialogHeader>
          <DialogTitle>{{ t("rateLimitAlert.title") }}</DialogTitle>
          <DialogDescription class="break-all">
            {{
              rateLimitAlert !== null
                ? t("rateLimitAlert.message", { plugin: rateLimitAlert.plugin_id })
                : ""
            }}
          </DialogDescription>
        </DialogHeader>
        <DialogFooter class="gap-2">
          <Button variant="outline" @click="dismissRateLimitAlert()">
            {{ t("rateLimitAlert.dismiss") }}
          </Button>
          <Button variant="destructive" @click="disableRateLimitedPlugin()">
            {{ t("rateLimitAlert.disable") }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
