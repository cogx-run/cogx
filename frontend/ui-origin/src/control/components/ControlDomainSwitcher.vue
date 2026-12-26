<script setup lang="ts">
// 全域切换器：用 shadcn-vue DropdownMenu 在全局管理、CogX 工坊与工作区之间切换。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import { PhCaretDown, PhCheck, PhFolders, PhPlus } from "@phosphor-icons/vue";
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
        <PhFolders class="size-4" aria-hidden="true" />
      </Button>
      <Button
        v-else
        variant="outline"
        size="sm"
        class="h-8 w-full justify-between rounded-md bg-card px-2 text-xs font-medium"
      >
        <span class="truncate">{{ currentLabel }}</span>
        <PhCaretDown class="size-3 text-muted-foreground" />
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent align="start" class="w-72">
      <DropdownMenuLabel class="text-xs text-muted-foreground">
        {{ t("menuGroup.workspace") }}
      </DropdownMenuLabel>
      <DropdownMenuItem @select="chooseGlobal">
        <PhCheck class="size-4" :class="domain === 'global' ? 'opacity-100' : 'opacity-0'" />
        <span>{{ t("switcher.global") }}</span>
      </DropdownMenuItem>
      <DropdownMenuItem @select="chooseWorkshop">
        <PhCheck class="size-4" :class="domain === 'workshop' ? 'opacity-100' : 'opacity-0'" />
        <span>{{ t("switcher.workshop") }}</span>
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
        class="justify-between gap-2"
        @select="chooseWorkspace(workspace.workspace_id)"
      >
        <span class="flex min-w-0 items-center gap-2">
          <PhCheck
            class="size-4"
            :class="
              domain === 'workspace' && selectedWorkspaceId === workspace.workspace_id
                ? 'opacity-100'
                : 'opacity-0'
            "
          />
          <span class="truncate">{{ workspace.name }}</span>
        </span>
        <span class="shrink-0 text-xs text-muted-foreground">{{ workspace.workspace_id }}</span>
      </DropdownMenuItem>
      <DropdownMenuSeparator />
      <DropdownMenuItem @select="chooseAddWorkspace">
        <PhPlus class="size-4" />
        <span>{{ t("switcher.addWorkspace") }}</span>
      </DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>
</template>
