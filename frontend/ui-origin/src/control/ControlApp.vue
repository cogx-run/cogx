<script setup lang="ts">
// CogX 控制中心 Vue 根组件：两栏外壳、侧栏域切换与菜单、按域隔离的页面标签与主题跟随。

import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  onMounted,
  provide,
  ref,
  watch,
} from "vue";
import type { Component } from "vue";
import { useI18n } from "vue-i18n";
import type { JsonValue } from "@cogx/shared/types/serde_json/JsonValue";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { PhFolders, PhGlobe, PhPackage } from "@phosphor-icons/vue";
import HostShell from "@src/components/shell/HostShell.vue";
import ShellTabs from "@src/components/shell/ShellTabs.vue";
import type { ShellTab } from "@src/components/shell/types";
import { useSidebarPreference } from "@src/components/shell/useSidebarPreference";
import ControlDomainSwitcher from "@src/control/components/ControlDomainSwitcher.vue";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { applyThemeLinksEvent } from "@src/theme-links";
import ToastHost from "@src/components/common/ToastHost.vue";
import { CONTROL_STORE_KEY } from "@src/control/context";
import { CONTROL_NAV, navLabelKey } from "@src/control/navigation";
import { createControlStore, workshopTitleKey } from "@src/control/store";

const loadGlobalAppearance = () => import("@src/control/pages/global/GlobalAppearancePage.vue");
const loadGlobalBackups = () => import("@src/control/pages/global/GlobalBackupsPage.vue");
const loadGlobalCache = () => import("@src/control/pages/global/GlobalCachePage.vue");
const loadGlobalExit = () => import("@src/control/pages/global/GlobalExitPage.vue");
const loadGlobalLanguage = () => import("@src/control/pages/global/GlobalLanguagePage.vue");
const loadGlobalLogs = () => import("@src/control/pages/global/GlobalLogsPage.vue");
const loadGlobalStartup = () => import("@src/control/pages/global/GlobalStartupPage.vue");
const loadGlobalSystem = () => import("@src/control/pages/global/GlobalSystemPage.vue");
const loadGlobalWorkspace = () => import("@src/control/pages/global/GlobalWorkspacePage.vue");
const loadWorkspaceData = () => import("@src/control/pages/workspace/WorkspaceDataPage.vue");
const loadWorkspaceDock = () => import("@src/control/pages/workspace/WorkspaceDockPage.vue");
const loadWorkspaceImport = () => import("@src/control/pages/workspace/WorkspaceImportPage.vue");
const loadWorkspacePlugins = () => import("@src/control/pages/workspace/WorkspacePluginsPage.vue");
const loadWorkspacePrefs = () => import("@src/control/pages/workspace/WorkspacePrefsPage.vue");
const loadWorkspacePresets = () => import("@src/control/pages/workspace/WorkspacePresetsPage.vue");
const loadWorkspaceRunning = () => import("@src/control/pages/workspace/WorkspaceRunningPage.vue");
const loadWorkspaceTheme = () => import("@src/control/pages/workspace/WorkspaceThemePage.vue");
const loadWorkspaceTrash = () => import("@src/control/pages/workspace/WorkspaceTrashPage.vue");
const loadWorkshopMount = () => import("@src/control/pages/workshop/WorkshopMountPage.vue");
const loadWorkshopPlaceholder = () =>
  import("@src/control/pages/workshop/WorkshopPlaceholderPage.vue");

// 控制中心各功能页按需异步加载；同一域内已打开标签用 v-show 保活。
const GlobalAppearancePage = defineAsyncComponent(loadGlobalAppearance);
const GlobalBackupsPage = defineAsyncComponent(loadGlobalBackups);
const GlobalCachePage = defineAsyncComponent(loadGlobalCache);
const GlobalExitPage = defineAsyncComponent(loadGlobalExit);
const GlobalLanguagePage = defineAsyncComponent(loadGlobalLanguage);
const GlobalLogsPage = defineAsyncComponent(loadGlobalLogs);
const GlobalStartupPage = defineAsyncComponent(loadGlobalStartup);
const GlobalSystemPage = defineAsyncComponent(loadGlobalSystem);
const GlobalWorkspacePage = defineAsyncComponent(loadGlobalWorkspace);
const WorkspaceDataPage = defineAsyncComponent(loadWorkspaceData);
const WorkspaceDockPage = defineAsyncComponent(loadWorkspaceDock);
const WorkspaceImportPage = defineAsyncComponent(loadWorkspaceImport);
const WorkspacePluginsPage = defineAsyncComponent(loadWorkspacePlugins);
const WorkspacePrefsPage = defineAsyncComponent(loadWorkspacePrefs);
const WorkspacePresetsPage = defineAsyncComponent(loadWorkspacePresets);
const WorkspaceRunningPage = defineAsyncComponent(loadWorkspaceRunning);
const WorkspaceThemePage = defineAsyncComponent(loadWorkspaceTheme);
const WorkspaceTrashPage = defineAsyncComponent(loadWorkspaceTrash);
const WorkshopMountPage = defineAsyncComponent(loadWorkshopMount);
const WorkshopPlaceholderPage = defineAsyncComponent(loadWorkshopPlaceholder);

const GLOBAL_PAGES: Record<string, Component> = {
  workspaces: GlobalWorkspacePage,
  appearance: GlobalAppearancePage,
  startup: GlobalStartupPage,
  exit: GlobalExitPage,
  system: GlobalSystemPage,
  language: GlobalLanguagePage,
  logs: GlobalLogsPage,
  backups: GlobalBackupsPage,
  cache: GlobalCachePage,
};

const WORKSPACE_PAGES: Record<string, Component> = {
  prefs: WorkspacePrefsPage,
  theme: WorkspaceThemePage,
  running: WorkspaceRunningPage,
  plugins: WorkspacePluginsPage,
  presets: WorkspacePresetsPage,
  dock: WorkspaceDockPage,
  import: WorkspaceImportPage,
  data: WorkspaceDataPage,
  trash: WorkspaceTrashPage,
};

const { t } = useI18n();
const props = defineProps<{ client: HostClient }>();
const store = createControlStore(props.client);
provide(CONTROL_STORE_KEY, store);
const { domain, activeMenu, selectedWorkspaceId, tabs } = store;
const sidebar = useSidebarPreference(
  props.client,
  "control_sidebar_collapsed",
  (message: string) => {
    store.setNotice(message);
  },
);
const sidebarCollapsed = sidebar.collapsed;
// 侧栏折叠状态直接复用仓库里的 settings，不再单独发一次 settings.get。
watch(
  () => store.settings.value?.control_sidebar_collapsed,
  (value) => {
    if (typeof value === "boolean") {
      sidebar.collapsed.value = value;
    }
  },
  { immediate: true },
);

/// 限流弹窗数据：首次超限时由宿主推送，控制中心展示一次并允许禁用插件。
interface RateLimitAlert {
  workspace_id: string;
  plugin_id: string;
}

const rateLimitAlert = ref<RateLimitAlert | null>(null);
const rateLimitBusy = ref(false);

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

function dismissRateLimitAlert(): void {
  rateLimitAlert.value = null;
}

function disableRateLimitedPlugin(): void {
  const alert = rateLimitAlert.value;
  if (alert === null || rateLimitBusy.value) {
    return;
  }
  rateLimitBusy.value = true;
  void store.client.api.plugin
    .set({ workspace_id: alert.workspace_id, plugin_id: alert.plugin_id, enabled: false })
    .catch((error: unknown) => {
      store.setNotice(errorMessage(error));
    })
    .finally(() => {
      rateLimitBusy.value = false;
      rateLimitAlert.value = null;
    });
}

const navGroups = computed(() => CONTROL_NAV[domain.value]);
const contextKey = computed(() => `${domain.value}:${selectedWorkspaceId.value ?? ""}`);

const breadcrumbIcon = computed(() => {
  if (domain.value === "global") {
    return PhGlobe;
  }
  if (domain.value === "workshop") {
    return PhPackage;
  }
  return PhFolders;
});

const breadcrumbRoot = computed(() => {
  if (domain.value === "global") {
    return t("switcher.global");
  }
  if (domain.value === "workshop") {
    return t("switcher.workshop");
  }
  const workspace = store.selectedWorkspace.value;
  if (workspace === null) {
    return t("switcher.workspaceFallback");
  }
  return workspace.name;
});

const breadcrumbPage = computed(() => {
  if (activeMenu.value === "") {
    return "";
  }
  return t(navLabelKey(domain.value, activeMenu.value));
});

// 当前域菜单对应的页面组件；工作区未选择时返回 null。
function resolvePage(
  menu: string,
): { component: Component; props: Record<string, unknown> } | null {
  if (domain.value === "global") {
    const component = GLOBAL_PAGES[menu] ?? GlobalWorkspacePage;
    return { component, props: {} };
  }
  if (domain.value === "workshop") {
    if (menu === "mount") {
      return { component: WorkshopMountPage, props: {} };
    }
    return {
      component: WorkshopPlaceholderPage,
      props: { title: t(workshopTitleKey(menu)) },
    };
  }
  if (selectedWorkspaceId.value === null) {
    return null;
  }
  const component = WORKSPACE_PAGES[menu] ?? WorkspacePrefsPage;
  return { component, props: {} };
}

const tabItems = computed(() => {
  const items: Array<{ menu: string; component: Component; props: Record<string, unknown> }> = [];
  for (const tab of tabs.value) {
    const page = resolvePage(tab.menu);
    if (page !== null) {
      items.push({ menu: tab.menu, component: page.component, props: page.props });
    }
  }
  return items;
});

const shellTabs = computed<ShellTab[]>(() => {
  const items: ShellTab[] = [];
  for (const tab of tabItems.value) {
    items.push({ id: tab.menu, title: t(navLabelKey(domain.value, tab.menu)), closable: true });
  }
  return items;
});

const emptyMessage = computed(() => {
  if (domain.value === "workspace" && selectedWorkspaceId.value === null) {
    return t("shell.noWorkspace");
  }
  return t("shell.noOpenTab");
});

function chooseMenu(menu: string, closeOverlay: () => void): void {
  store.selectMenu(menu);
  closeOverlay();
}

function selectTab(menu: string): void {
  store.selectMenu(menu);
}

function handleSidebarCollapsed(next: boolean): void {
  void sidebar.setCollapsed(next);
}

// 上次成功上报的主题上下文键；相同上下文不重复上报。
let lastThemeContextKey: string | null = null;

// 把当前域与工作区上报给 Rust，由 Rust 决定控制中心主题并主动推送 theme-links。
function syncThemeContext(): void {
  const workspaceId = domain.value === "workspace" ? selectedWorkspaceId.value : null;
  const contextKey = `${domain.value}:${workspaceId ?? ""}`;
  if (contextKey === lastThemeContextKey) {
    return;
  }
  lastThemeContextKey = contextKey;
  const params =
    workspaceId === null
      ? { domain: domain.value }
      : { domain: domain.value, workspace_id: workspaceId };
  void props.client.api.theme.context.set(params).catch((error: unknown) => {
    lastThemeContextKey = null;
    console.warn("[cogx] sync theme context failed", error);
  });
}

// 处理 settings-open 定位推送：切到对应工作区页面，有插件标识时高亮目标插件。
function handleSettingsOpen(data: JsonValue): void {
  if (typeof data !== "object" || data === null || Array.isArray(data)) {
    return;
  }
  const workspaceId = data["workspace_id"];
  const pluginId = data["plugin_id"];
  const panel = data["panel"];
  if (typeof workspaceId !== "string" || workspaceId.length === 0) {
    return;
  }
  const knownMenus = new Set([
    "prefs",
    "theme",
    "running",
    "plugins",
    "presets",
    "dock",
    "import",
    "data",
    "trash",
  ]);
  const hasPlugin = typeof pluginId === "string" && pluginId.length > 0;
  const requested = typeof panel === "string" ? panel : "";
  let menu = "prefs";
  if (knownMenus.has(requested)) {
    menu = requested;
  } else if (hasPlugin) {
    menu = "plugins";
  }
  store.openWorkspaceDomain(workspaceId, menu);
  if (hasPlugin) {
    const previousNonce = store.settingsFocus.value?.nonce ?? 0;
    store.settingsFocus.value = {
      workspace_id: workspaceId,
      plugin_id: pluginId,
      panel: requested.length > 0 ? requested : "permissions",
      nonce: previousNonce + 1,
    };
  }
}

watch([domain, selectedWorkspaceId], () => {
  syncThemeContext();
});

const disposers = [
  store.events.subscribe("settings-open", (_event, data) => {
    handleSettingsOpen(data);
  }),
  store.events.subscribe("plugin-rate-limit", (_event, data) => {
    handleRateLimitAlert(data);
  }),
  store.events.subscribe("theme-links", (_event, data) => {
    applyThemeLinksEvent(data);
  }),
];

onMounted(() => {
  void store.initialize(null);
  syncThemeContext();
  props.client.onOpen(() => {
    lastThemeContextKey = null;
    syncThemeContext();
    void store.initialize(store.selectedWorkspaceId.value);
  });
});

onBeforeUnmount(() => {
  for (const dispose of disposers) {
    dispose();
  }
  store.dispose();
});
</script>

<template>
  <HostShell
    :client="client"
    :collapsed="sidebarCollapsed"
    sidebar-width="220px"
    @update:collapsed="handleSidebarCollapsed"
  >
    <template #tabs>
      <ShellTabs
        :tabs="shellTabs"
        :active-id="activeMenu === '' ? null : activeMenu"
        @select="selectTab"
        @close="store.closeTab"
        @reorder="store.reorderTabs"
      />
    </template>
    <template #sidebar="{ rail, closeOverlay }">
      <div
        class="flex h-full flex-col gap-3 overflow-hidden p-3"
        :class="rail ? 'items-center px-2' : ''"
      >
        <ControlDomainSwitcher :compact="rail" />
        <div class="min-h-0 flex-1 overflow-y-auto">
          <nav v-for="group in navGroups" :key="group.id" class="flex flex-col gap-1">
            <p v-if="!rail" class="px-2 pb-1 text-xs font-medium text-muted-foreground">
              {{ t(group.labelKey) }}
            </p>
            <Button
              v-for="item in group.items"
              :key="item.id"
              variant="ghost"
              class="w-full rounded-lg px-2.5 text-sidebar-foreground hover:bg-sidebar-accent hover:text-sidebar-accent-foreground"
              :class="[
                activeMenu === item.id
                  ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
                  : '',
                rail ? 'justify-center px-0' : 'justify-start gap-2',
              ]"
              :title="rail ? t(item.labelKey) : undefined"
              :aria-label="t(item.labelKey)"
              @click="chooseMenu(item.id, closeOverlay)"
            >
              <component :is="item.icon" class="size-4 shrink-0" />
              <span v-if="!rail" class="truncate">{{ t(item.labelKey) }}</span>
            </Button>
          </nav>
        </div>
      </div>
    </template>
    <div class="flex min-h-0 flex-1 flex-col">
      <div
        class="cogx-breadcrumb flex shrink-0 items-center gap-1.5 border-b border-border bg-background/70 px-6 py-2 text-xs text-muted-foreground"
      >
        <component :is="breadcrumbIcon" class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="truncate">{{ breadcrumbRoot }}</span>
        <template v-if="breadcrumbPage.length > 0">
          <span class="text-muted-foreground/50">/</span>
          <span class="truncate font-medium text-foreground">{{ breadcrumbPage }}</span>
        </template>
      </div>
      <div v-if="tabItems.length === 0" class="flex flex-1 items-center justify-center p-6">
        <Card class="w-full max-w-md">
          <CardContent class="px-6 text-sm text-muted-foreground">
            {{ emptyMessage }}
          </CardContent>
        </Card>
      </div>
      <div
        v-for="item in tabItems"
        v-show="item.menu === activeMenu"
        :key="`${contextKey}:${item.menu}`"
        class="cogx-scroll-area min-h-0 flex-1 overflow-y-auto bg-background"
      >
        <div class="mx-auto flex w-full max-w-[1120px] flex-col gap-6 px-6 py-6">
          <div class="cogx-page-enter">
            <component :is="item.component" v-bind="item.props" />
          </div>
        </div>
      </div>
    </div>
  </HostShell>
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
        <DialogDescription class="cogx-selectable break-all">
          {{
            rateLimitAlert !== null
              ? t("rateLimitAlert.message", { plugin: rateLimitAlert.plugin_id })
              : ""
          }}
        </DialogDescription>
      </DialogHeader>
      <DialogFooter class="gap-2">
        <Button variant="outline" :disabled="rateLimitBusy" @click="dismissRateLimitAlert()">
          {{ t("rateLimitAlert.dismiss") }}
        </Button>
        <Button variant="destructive" :loading="rateLimitBusy" @click="disableRateLimitedPlugin()">
          {{ t("rateLimitAlert.disable") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
  <ToastHost />
</template>
