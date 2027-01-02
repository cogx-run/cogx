<script setup lang="ts">
// CogX 控制中心 Vue 根组件：两栏外壳、标题栏全域切换、侧栏菜单与主题跟随。

import { pluginShortName } from "@src/ui/display-name";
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
import { PhFolders, PhSlidersHorizontal, PhWrench } from "@phosphor-icons/vue";
import HammerSickleIcon from "@src/components/icons/HammerSickleIcon.vue";
import HostShell from "@src/components/shell/HostShell.vue";
import ShellTabs from "@src/components/shell/ShellTabs.vue";
import type { ShellTab } from "@src/components/shell/types";
import { useSidebarPreference } from "@src/components/shell/useSidebarPreference";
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
import ControlOnboardingDialog from "@src/control/components/ControlOnboardingDialog.vue";
import { CONTROL_STORE_KEY } from "@src/control/context";
import { CONTROL_NAV, buildWorkshopNav } from "@src/control/navigation";
import type { ControlStore } from "@src/control/store";

// 控制中心各功能页按需异步加载；同一域内已打开标签用 v-show 保活。
const GlobalWorkspacePage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalWorkspacePage.vue"),
);
const WorkspacePrefsPage = defineAsyncComponent(
  () => import("@src/control/pages/workspace/WorkspacePrefsPage.vue"),
);
const WorkshopMountPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopMountPage.vue"),
);
const WorkshopPlaceholderPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopPlaceholderPage.vue"),
);
const WorkshopHomePage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopHomePage.vue"),
);
const GlobalHelperPage = defineAsyncComponent(
  () => import("@src/control/pages/global/GlobalHelperPage.vue"),
);
const WorkshopMountSourcePage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopMountSourcePage.vue"),
);
const WorkshopWorkspaceSourcePage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopWorkspaceSourcePage.vue"),
);
const WorkshopPublishPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopPublishPage.vue"),
);
const WorkshopGithubPage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopGithubPage.vue"),
);
const WorkshopGithubSourcePage = defineAsyncComponent(
  () => import("@src/control/pages/workshop/WorkshopGithubSourcePage.vue"),
);

const GLOBAL_PAGES: Record<string, Component> = {
  helper: GlobalHelperPage,
  workspaces: GlobalWorkspacePage,
  appearance: defineAsyncComponent(
    () => import("@src/control/pages/global/GlobalAppearancePage.vue"),
  ),
  startup: defineAsyncComponent(() => import("@src/control/pages/global/GlobalStartupPage.vue")),
  exit: defineAsyncComponent(() => import("@src/control/pages/global/GlobalExitPage.vue")),
  system: defineAsyncComponent(() => import("@src/control/pages/global/GlobalSystemPage.vue")),
  launchers: defineAsyncComponent(
    () => import("@src/control/pages/global/GlobalLaunchersPage.vue"),
  ),
  proxy: defineAsyncComponent(() => import("@src/control/pages/global/GlobalProxyPage.vue")),
  language: defineAsyncComponent(() => import("@src/control/pages/global/GlobalLanguagePage.vue")),
  logs: defineAsyncComponent(() => import("@src/control/pages/global/GlobalLogsPage.vue")),
  backups: defineAsyncComponent(() => import("@src/control/pages/global/GlobalBackupsPage.vue")),
  cache: defineAsyncComponent(() => import("@src/control/pages/global/GlobalCachePage.vue")),
  wallpaper: defineAsyncComponent(() => import("@src/control/pages/global/WallpaperModePage.vue")),
  shortcuts: defineAsyncComponent(
    () => import("@src/control/pages/global/GlobalShortcutsPage.vue"),
  ),
};

const WORKSPACE_PAGES: Record<string, Component> = {
  prefs: WorkspacePrefsPage,
  theme: defineAsyncComponent(() => import("@src/control/pages/workspace/WorkspaceThemePage.vue")),
  files: defineAsyncComponent(() => import("@src/control/pages/workspace/WorkspaceFilesPage.vue")),
  running: defineAsyncComponent(
    () => import("@src/control/pages/workspace/WorkspaceRunningPage.vue"),
  ),
  plugins: defineAsyncComponent(
    () => import("@src/control/pages/workspace/WorkspacePluginsPage.vue"),
  ),
  presets: defineAsyncComponent(
    () => import("@src/control/pages/workspace/WorkspacePresetsPage.vue"),
  ),
  dock: defineAsyncComponent(() => import("@src/control/pages/workspace/WorkspaceDockPage.vue")),
  import: defineAsyncComponent(
    () => import("@src/control/pages/workspace/WorkspaceImportPage.vue"),
  ),
  data: defineAsyncComponent(() => import("@src/control/pages/workspace/WorkspaceDataPage.vue")),
  trash: defineAsyncComponent(() => import("@src/control/pages/workspace/WorkspaceTrashPage.vue")),
};

const { t } = useI18n();
const props = defineProps<{ client: HostClient; store: ControlStore }>();
const store = props.store;
provide(CONTROL_STORE_KEY, store);
const { domain, activeMenu, selectedWorkspaceId, workspaces } = store;
const sidebar = useSidebarPreference(props.client, "control", (message: string) => {
  store.setNotice(message);
});
const sidebarCollapsed = sidebar.collapsed;
const sidebarWidth = sidebar.width;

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
    .update({ workspace_id: alert.workspace_id, plugin_id: alert.plugin_id, enabled: false })
    .catch((error: unknown) => {
      store.setNotice(errorMessage(error));
    })
    .finally(() => {
      rateLimitBusy.value = false;
      rateLimitAlert.value = null;
    });
}

const navGroups = computed(() => {
  const current = domain.value;
  if (current === "workshop") {
    return buildWorkshopNav(store.mountSources.value, workspaces.value, store.githubSources.value);
  }
  return CONTROL_NAV[current];
});
const contextKey = computed(() => `${domain.value}:${selectedWorkspaceId.value ?? ""}`);

// 解析菜单展示文案：优先动态 label，其次翻译键。
function menuLabel(menu: string): string {
  for (const group of navGroups.value) {
    for (const item of group.items) {
      if (item.id === menu) {
        return item.label ?? t(item.labelKey);
      }
    }
  }
  return t("shell.placeholderTitle");
}

// 标题栏全域标签：全局管理、CogX工坊与每个工作区。
const domainTabs = computed<ShellTab[]>(() => {
  const tabs: ShellTab[] = [
    { id: "global", title: t("switcher.global"), icon: PhSlidersHorizontal, closable: false },
    { id: "workshop", title: t("switcher.workshop"), icon: HammerSickleIcon, closable: false },
  ];
  for (const workspace of workspaces.value) {
    tabs.push({
      id: `workspace:${workspace.workspace_id}`,
      title: workspace.name,
      icon: PhWrench,
      closable: false,
    });
  }
  return tabs;
});

const activeDomainTabId = computed<string | null>(() => {
  if (domain.value === "global") {
    return "global";
  }
  if (domain.value === "workshop") {
    return "workshop";
  }
  if (selectedWorkspaceId.value === null) {
    return null;
  }
  return `workspace:${selectedWorkspaceId.value}`;
});

// 点击标题栏标签切换全域：全局管理、CogX工坊或对应工作区设置页；已记住各标签上次菜单，已是当前标签时不跳转不刷新。
function selectDomainTab(id: string): void {
  if (activeDomainTabId.value === id) {
    return;
  }
  if (id === "global") {
    store.switchDomain("global", null);
    return;
  }
  if (id === "workshop") {
    store.switchDomain("workshop", null);
    return;
  }
  if (id.startsWith("workspace:")) {
    store.switchDomain("workspace", id.slice("workspace:".length));
  }
}

const breadcrumbIcon = computed(() => {
  if (domain.value === "global") {
    return PhSlidersHorizontal;
  }
  if (domain.value === "workshop") {
    return HammerSickleIcon;
  }
  return PhWrench;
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
  return menuLabel(activeMenu.value);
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
    if (menu === "home") {
      return { component: WorkshopHomePage, props: {} };
    }
    if (menu === "mount") {
      return { component: WorkshopMountPage, props: {} };
    }
    if (menu === "publish") {
      return { component: WorkshopPublishPage, props: {} };
    }
    if (menu === "develop") {
      return {
        component: WorkshopPlaceholderPage,
        props: { title: t("workshopNav.developPlugin") },
      };
    }
    if (menu === "github:register") {
      return { component: WorkshopGithubPage, props: {} };
    }
    if (menu.startsWith("github:github-")) {
      return {
        component: WorkshopGithubSourcePage,
        props: { sourceId: menu.slice("github:".length) },
      };
    }
    if (menu.startsWith("mount:")) {
      return {
        component: WorkshopMountSourcePage,
        props: { sourceId: menu.slice("mount:".length) },
      };
    }
    if (menu.startsWith("workspace-source:")) {
      return {
        component: WorkshopWorkspaceSourcePage,
        props: { workspaceId: menu.slice("workspace-source:".length) },
      };
    }
    return {
      component: WorkshopPlaceholderPage,
      props: { title: menuLabel(menu) },
    };
  }
  if (selectedWorkspaceId.value === null) {
    return null;
  }
  const component = WORKSPACE_PAGES[menu] ?? WorkspacePrefsPage;
  return { component, props: {} };
}

// 控制中心已取消页面标签页：当前菜单直接对应唯一展示页面。
const currentPage = computed(() => {
  if (activeMenu.value === "") {
    return null;
  }
  return resolvePage(activeMenu.value);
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

function handleSidebarCollapsed(next: boolean): void {
  void sidebar.setCollapsed(next);
}

// 上次成功上报的主题上下文键；相同上下文不重复上报。
let lastThemeContextKey: string | null = null;

// 把当前域与工作区上报给 Rust，由 Rust 决定控制中心主题并主动推送 theme-links。
function syncThemeContext(): void {
  const workspaceId = domain.value === "workspace" ? selectedWorkspaceId.value : null;
  const nextContextKey = `${domain.value}:${workspaceId ?? ""}`;
  if (nextContextKey === lastThemeContextKey) {
    return;
  }
  lastThemeContextKey = nextContextKey;
  const params =
    workspaceId === null
      ? { domain: domain.value }
      : { domain: domain.value, workspace_id: workspaceId };
  void props.client.api.view.theme_context(params).catch((error: unknown) => {
    lastThemeContextKey = null;
    console.warn("[cogx] sync theme context failed", error);
  });
}

watch([domain, selectedWorkspaceId], () => {
  syncThemeContext();
});

store.client.onPush("plugin.rate_limited", (data) => {
  handleRateLimitAlert(data);
});
store.client.onPush("theme.links_changed", (data) => {
  applyThemeLinksEvent(data);
});

// 打开控制中心时是否已检查过引导页，避免重连重复弹出。
let guideChecked = false;

// 初始化控制中心数据；首次打开且没有任何已登记工作区时自动弹出引导页。
async function initializeControl(): Promise<void> {
  await store.initialize(store.selectedWorkspaceId.value);
  if (guideChecked) {
    return;
  }
  guideChecked = true;
  if (store.workspaces.value.length === 0) {
    store.openGuide();
  }
}

onMounted(() => {
  void sidebar.load();
  void initializeControl();
  syncThemeContext();
  props.client.onOpen(() => {
    lastThemeContextKey = null;
    syncThemeContext();
    void initializeControl();
  });
});

onBeforeUnmount(() => {
  store.dispose();
});
</script>

<template>
  <HostShell
    block="cogx-control-app"
    data-cogx-control-window
    :client="client"
    :collapsed="sidebarCollapsed"
    :title="t('shell.title')"
    :sidebar-width="sidebarWidth"
    @update:collapsed="handleSidebarCollapsed"
    @update:sidebar-width="sidebar.setWidth"
    @sidebar-resize-end="sidebar.saveWidth"
  >
    <template #tabs>
      <ShellTabs :tabs="domainTabs" :active-id="activeDomainTabId" @select="selectDomainTab" />
    </template>
    <template #sidebar="{ rail, closeOverlay }">
      <div
        class="cogx-control-app__sidebar flex h-full flex-col gap-3 overflow-hidden"
        data-cogx-control-sidebar
        :class="rail ? 'items-center px-2 py-3' : 'p-3'"
      >
        <div
          class="cogx-control-app__nav min-h-0 w-full flex-1 overflow-x-hidden overflow-y-auto py-2"
          :class="rail ? 'px-0' : 'px-1.5'"
        >
          <template v-for="(group, groupIndex) in navGroups" :key="group.id">
            <div
              class="cogx-control-app__nav-group"
              :class="[
                rail ? 'flex flex-col items-center' : 'flex flex-col',
                !rail && groupIndex > 0 ? 'mt-5' : '',
              ]"
            >
              <div
                v-if="rail && groupIndex > 0"
                class="cogx-control-app__nav-divider my-1.5 h-px w-6 shrink-0 bg-sidebar-border"
                aria-hidden="true"
              ></div>
              <p
                v-if="!rail && group.labelKey.length > 0"
                class="cogx-control-app__nav-label mb-1.5 px-2 text-xs font-medium text-muted-foreground"
              >
                {{ t(group.labelKey) }}
              </p>
              <nav
                class="cogx-control-app__nav-list flex flex-col gap-1.5"
                :class="rail ? 'items-center' : ''"
              >
                <Button
                  v-for="item in group.items"
                  :key="item.id"
                  bem="cogx-control-app__menu-item"
                  variant="ghost"
                  :size="rail ? 'icon-lg' : 'default'"
                  class="cogx-hover cogx-hover--subtle text-sidebar-foreground"
                  :class="[
                    activeMenu === item.id
                      ? 'bg-sidebar-accent font-medium text-sidebar-accent-foreground'
                      : '',
                    rail
                      ? 'justify-center rounded-lg'
                      : 'w-full justify-start gap-2 rounded-lg px-2.5',
                  ]"
                  :title="rail ? menuLabel(item.id) : undefined"
                  :aria-label="menuLabel(item.id)"
                  @click="chooseMenu(item.id, closeOverlay)"
                >
                  <component :is="item.icon" class="size-4 shrink-0" />
                  <span v-if="!rail" class="truncate">{{ menuLabel(item.id) }}</span>
                </Button>
              </nav>
            </div>
          </template>
        </div>
      </div>
    </template>
    <div class="cogx-control-app__main flex min-h-0 flex-1 flex-col" data-cogx-control-main>
      <div
        class="cogx-control-app__breadcrumb cogx-breadcrumb flex shrink-0 items-center gap-1.5 border-b border-border bg-background/70 px-6 py-2 text-xs text-muted-foreground"
      >
        <component :is="breadcrumbIcon" class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="cogx-control-app__breadcrumb-root truncate">{{ breadcrumbRoot }}</span>
        <template v-if="breadcrumbPage.length > 0">
          <span class="cogx-control-app__breadcrumb-separator text-muted-foreground/50">/</span>
          <span class="cogx-control-app__breadcrumb-page truncate font-medium text-foreground">{{
            breadcrumbPage
          }}</span>
        </template>
      </div>
      <div
        v-if="currentPage === null"
        class="cogx-control-app__empty flex flex-1 items-center justify-center p-6"
      >
        <Card bem="cogx-control-app__empty-card" class="w-full max-w-md">
          <CardContent class="px-6 text-sm text-muted-foreground">
            {{ emptyMessage }}
          </CardContent>
        </Card>
      </div>
      <div
        v-else
        :key="`${contextKey}:${activeMenu}`"
        class="cogx-control-app__page cogx-scroll-area min-h-0 flex-1 overflow-y-auto bg-background"
        data-cogx-control-page
      >
        <div
          class="cogx-control-app__page-inner mx-auto flex w-full max-w-[1120px] flex-col gap-6 px-6 py-6"
          data-cogx-control-page-inner
        >
          <component :is="currentPage.component" v-bind="currentPage.props" />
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
              ? t("rateLimitAlert.message", { plugin: pluginShortName(rateLimitAlert.plugin_id) })
              : ""
          }}
        </DialogDescription>
      </DialogHeader>
      <DialogFooter class="gap-2">
        <Button
          variant="outline"
          :disabled="rateLimitBusy"
          bem="cogx-control-app__rate-limit-dismiss-button"
          @click="dismissRateLimitAlert()"
        >
          {{ t("rateLimitAlert.dismiss") }}
        </Button>
        <Button
          variant="destructive"
          :loading="rateLimitBusy"
          bem="cogx-control-app__rate-limit-disable-button"
          @click="disableRateLimitedPlugin()"
        >
          {{ t("rateLimitAlert.disable") }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
  <ControlOnboardingDialog />
  <ToastHost />
</template>
