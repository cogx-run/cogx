<script setup lang="ts">
// 全域切换器：用 shadcn-vue DropdownMenu 在全局管理、CogX 工坊与工作区之间切换。
// 展开态与收窄态都显示当前域图标，下拉项带域图标与明确的选中标记。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretDown, PhCheck, PhFolders, PhGlobe, PhPackage, PhPlus } from "@phosphor-icons/vue";
import { Button } from "@src/components/ui/button";
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from "@src/components/ui/dropdown-menu";
import { useControlStore } from "@src/control/context";

withDefaults(defineProps<{ compact?: boolean }>(), { compact: false });

const { t } = useI18n();
const store = useControlStore();
const { domain, selectedWorkspaceId, workspaces } = store;

const currentIcon = computed(() => {
  if (domain.value === "global") {
    return PhGlobe;
  }
  if (domain.value === "workshop") {
    return PhPackage;
  }
  return PhFolders;
});

const currentLabel = computed(() => {
  if (domain.value === "global") {
    return t("switcher.global");
  }
  if (domain.value === "workshop") {
    return t("switcher.workshop");
  }
  for (const workspace of workspaces.value) {
    if (workspace.workspace_id === selectedWorkspaceId.value) {
      return t("switcher.workspaceItem", {
        name: workspace.name,
        id: workspace.workspace_id,
      });
    }
  }
  return t("switcher.workspaceFallback");
});

function chooseGlobal(): void {
  store.switchDomain("global", null, "workspaces");
}

function chooseWorkshop(): void {
  store.switchDomain("workshop", null, "mount");
}

function chooseWorkspace(workspaceId: string): void {
  store.openWorkspaceDomain(workspaceId, "prefs");
}

function chooseAddWorkspace(): void {
  store.addWorkspace();
}
</script>

<template>
  <DropdownMenu>
    <DropdownMenuTrigger as-child>
      <Button
        v-if="compact"
        variant="outline"
        size="icon"
        class="size-9 rounded-md bg-card"
        :title="currentLabel"
        :aria-label="currentLabel"
      >
        <component :is="currentIcon" class="size-4" aria-hidden="true" />
      </Button>
      <Button
        v-else
        variant="outline"
        size="sm"
        class="h-8 w-full justify-between rounded-md bg-card px-2 text-xs font-medium"
      >
        <span class="flex min-w-0 items-center gap-1.5">
          <component :is="currentIcon" class="size-3.5 shrink-0 text-muted-foreground" />
          <span class="truncate">{{ currentLabel }}</span>
        </span>
        <PhCaretDown class="size-3 shrink-0 text-muted-foreground" />
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start" class="w-72">
      <DropdownMenuLabel class="text-xs text-muted-foreground">
        {{ t("menuGroup.workspace") }}
      </DropdownMenuLabel>
      <DropdownMenuItem
        :class="domain === 'global' ? 'bg-accent font-medium text-accent-foreground' : ''"
        @select="chooseGlobal"
      >
        <PhGlobe class="size-4" />
        <span class="flex-1">{{ t("switcher.global") }}</span>
        <PhCheck v-if="domain === 'global'" class="size-4 text-primary" />
      </DropdownMenuItem>
      <DropdownMenuItem
        :class="domain === 'workshop' ? 'bg-accent font-medium text-accent-foreground' : ''"
        @select="chooseWorkshop"
      >
        <PhPackage class="size-4" />
        <span class="flex-1">{{ t("switcher.workshop") }}</span>
        <PhCheck v-if="domain === 'workshop'" class="size-4 text-primary" />
      </DropdownMenuItem>
      <DropdownMenuSeparator />
      <DropdownMenuLabel class="text-xs text-muted-foreground">
        {{ t("switcher.workspacesTitle") }}
      </DropdownMenuLabel>
      <p v-if="workspaces.length === 0" class="px-2 py-1.5 text-xs text-muted-foreground">
        {{ t("switcher.noWorkspaces") }}
      </p>
      <DropdownMenuItem
        v-for="workspace in workspaces"
        :key="workspace.workspace_id"
        :class="
          domain === 'workspace' && selectedWorkspaceId === workspace.workspace_id
            ? 'bg-accent font-medium text-accent-foreground'
            : ''
        "
        class="gap-2"
        @select="chooseWorkspace(workspace.workspace_id)"
      >
        <PhFolders class="size-4" />
        <span class="flex min-w-0 flex-1 flex-col">
          <span class="truncate">{{ workspace.name }}</span>
          <span class="truncate text-xs font-normal text-muted-foreground">
            {{ workspace.workspace_id }}
          </span>
        </span>
        <PhCheck
          v-if="domain === 'workspace' && selectedWorkspaceId === workspace.workspace_id"
          class="size-4 text-primary"
        />
      </DropdownMenuItem>
      <DropdownMenuSeparator />
      <DropdownMenuItem @select="chooseAddWorkspace">
        <PhPlus class="size-4" />
        <span>{{ t("switcher.addWorkspace") }}</span>
      </DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>
</template>
