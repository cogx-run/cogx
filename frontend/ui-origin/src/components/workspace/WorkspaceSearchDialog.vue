<script setup lang="ts">
// 工作区快速搜索弹窗：同时搜索插件与工作区文件名/文本内容，点击结果直接打开。

import { pluginSourceDisplayName } from "@src/ui/display-name";
import type { WorkspaceFileSearchHit } from "@cogx/shared/types/WorkspaceFileSearchHit";
import type { HostClient } from "@cogx/ui-api";
import type { PluginViewModel } from "@src/ui/plugin-model";
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { PhFile, PhMagnifyingGlass, PhTextAa } from "@phosphor-icons/vue";
import { errorMessage } from "@cogx/ui-api";
import { buildPluginModel, pluginIconUrl } from "@src/ui/plugin-model";
import { Button } from "@src/components/ui/button";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@src/components/ui/dialog";
import { Input } from "@src/components/ui/input";
import { Spinner } from "@src/components/ui/spinner";
import PluginAvatar from "@src/components/PluginAvatar.vue";

const props = defineProps<{
  open: boolean;
  client: HostClient;
  workspaceId: string;
  plugins: PluginViewModel[];
}>();

const emit = defineEmits<{
  "update:open": [value: boolean];
  "select-plugin": [plugin: PluginViewModel];
  "select-file": [path: string, name: string];
}>();

const { t } = useI18n();
const query = ref("");
const fileHits = ref<WorkspaceFileSearchHit[]>([]);
const pluginHits = ref<PluginViewModel[]>([]);
const truncated = ref(false);
const searching = ref(false);
const searchError = ref<string | null>(null);
const inputRef = ref<InstanceType<typeof Input> | null>(null);
let searchTimer: ReturnType<typeof setTimeout> | null = null;
let requestToken = 0;

const hasQuery = computed(() => query.value.trim().length > 0);

// 空关键字时展示已加载的前 12 个插件，便于快速打开；有关键字后由宿主搜索。
function initialPluginHits(): PluginViewModel[] {
  return props.plugins.slice(0, 12);
}

const showEmpty = computed(() => {
  if (!hasQuery.value || searching.value || searchError.value !== null) {
    return false;
  }
  return pluginHits.value.length === 0 && fileHits.value.length === 0;
});

function clearSearchTimer(): void {
  if (searchTimer !== null) {
    clearTimeout(searchTimer);
    searchTimer = null;
  }
}

// 并行请求宿主搜索插件与工作区文件；过期请求返回时丢弃结果。
async function runSearch(trimmed: string): Promise<void> {
  const token = requestToken + 1;
  requestToken = token;
  searching.value = true;
  searchError.value = null;
  try {
    const [fileResult, pluginResult] = await Promise.all([
      props.client.api.file.search({
        workspace_id: props.workspaceId,
        query: trimmed,
        limit: 50,
      }),
      props.client.api.plugin.list({
        workspace_id: props.workspaceId,
        search: trimmed,
        page_size: 20,
      }),
    ]);
    if (token !== requestToken) {
      return;
    }
    fileHits.value = fileResult.items;
    truncated.value = fileResult.truncated;
    pluginHits.value = pluginResult.items.map((plugin) => buildPluginModel(plugin));
  } catch (error) {
    if (token !== requestToken) {
      return;
    }
    fileHits.value = [];
    pluginHits.value = [];
    truncated.value = false;
    searchError.value = errorMessage(error);
  } finally {
    if (token === requestToken) {
      searching.value = false;
    }
  }
}

watch(query, (value) => {
  clearSearchTimer();
  const trimmed = value.trim();
  if (trimmed.length === 0) {
    requestToken += 1;
    fileHits.value = [];
    pluginHits.value = initialPluginHits();
    truncated.value = false;
    searching.value = false;
    searchError.value = null;
    return;
  }
  searchTimer = setTimeout(() => {
    searchTimer = null;
    void runSearch(trimmed);
  }, 180);
});

watch(
  () => props.plugins,
  (list) => {
    if (query.value.trim().length === 0) {
      pluginHits.value = list.slice(0, 12);
    }
  },
);

watch(
  () => props.open,
  async (value) => {
    if (!value) {
      clearSearchTimer();
      requestToken += 1;
      return;
    }
    query.value = "";
    fileHits.value = [];
    pluginHits.value = initialPluginHits();
    truncated.value = false;
    searchError.value = null;
    searching.value = false;
    await nextTick();
    inputRef.value?.focus();
  },
);

function choosePlugin(plugin: PluginViewModel): void {
  emit("select-plugin", plugin);
  emit("update:open", false);
}

function chooseFile(hit: WorkspaceFileSearchHit): void {
  emit("select-file", hit.path, hit.name);
  emit("update:open", false);
}

function onInputKeydown(event: KeyboardEvent): void {
  if (event.key !== "Enter" || event.isComposing) {
    return;
  }
  const plugin = pluginHits.value[0];
  if (plugin !== undefined) {
    event.preventDefault();
    choosePlugin(plugin);
    return;
  }
  const file = fileHits.value[0];
  if (file !== undefined) {
    event.preventDefault();
    chooseFile(file);
  }
}

onBeforeUnmount(() => {
  clearSearchTimer();
  requestToken += 1;
});
</script>

<template>
  <Dialog :open="props.open" @update:open="(value: boolean) => emit('update:open', value)">
    <DialogContent class="gap-3 p-4 sm:max-w-xl">
      <DialogHeader class="gap-0">
        <DialogTitle class="text-sm font-medium">{{ t("workspaceSearch.title") }}</DialogTitle>
        <DialogDescription class="sr-only">{{ t("workspaceSearch.hint") }}</DialogDescription>
      </DialogHeader>
      <div class="cogx-workspace-search-dialog__search relative">
        <PhMagnifyingGlass
          class="cogx-workspace-search-dialog__search-icon pointer-events-none absolute left-2.5 top-1/2 size-4 -translate-y-1/2 text-muted-foreground"
          aria-hidden="true"
        />
        <Input
          ref="inputRef"
          v-model="query"
          class="h-9 pl-8 pr-8"
          :placeholder="t('workspaceSearch.placeholder')"
          @keydown="onInputKeydown"
        />
        <Spinner
          v-if="searching"
          class="cogx-workspace-search-dialog__search-spinner absolute right-2.5 top-1/2 size-3.5 -translate-y-1/2 text-muted-foreground"
        />
      </div>
      <div
        class="cogx-workspace-search-dialog cogx-workspace-search-dialog__results flex max-h-96 min-h-20 flex-col gap-2 overflow-y-auto pr-1"
      >
        <p
          v-if="!hasQuery"
          class="cogx-workspace-search-dialog__hint px-1 text-xs text-muted-foreground"
        >
          {{ t("workspaceSearch.hint") }}
        </p>

        <template v-if="pluginHits.length > 0">
          <p
            class="cogx-workspace-search-dialog__group-title px-1 text-xs font-medium text-muted-foreground"
          >
            {{ t("workspaceSearch.plugins") }}
          </p>
          <Button
            v-for="plugin in pluginHits"
            :key="plugin.plugin_id"
            variant="ghost"
            bem="cogx-workspace-search-dialog__plugin-button"
            class="h-auto w-full justify-start gap-2 whitespace-normal px-2 py-1.5 text-left font-normal"
            @click="choosePlugin(plugin)"
          >
            <PluginAvatar
              :icon-url="pluginIconUrl(plugin)"
              :title="plugin.title"
              :seed="plugin.plugin_id"
              size="xs"
            />
            <span class="cogx-workspace-search-dialog__result-content flex min-w-0 flex-col">
              <span
                class="cogx-workspace-search-dialog__plugin-title truncate text-xs font-medium text-foreground"
                >{{ plugin.title }}</span
              >
              <span
                class="cogx-workspace-search-dialog__plugin-id truncate text-2xs text-muted-foreground"
              >
                {{ pluginSourceDisplayName(plugin) }}
              </span>
            </span>
          </Button>
        </template>

        <template v-if="fileHits.length > 0">
          <p
            class="cogx-workspace-search-dialog__group-title px-1 text-xs font-medium text-muted-foreground"
          >
            {{ t("workspaceSearch.files") }}
          </p>
          <Button
            v-for="hit in fileHits"
            :key="`${hit.kind}:${hit.path}:${hit.line ?? 0}`"
            variant="ghost"
            bem="cogx-workspace-search-dialog__file-button"
            class="h-auto w-full justify-start gap-2 whitespace-normal px-2 py-1.5 text-left font-normal"
            @click="chooseFile(hit)"
          >
            <component
              :is="hit.kind === 'content' ? PhTextAa : PhFile"
              class="cogx-workspace-search-dialog__file-icon size-4 shrink-0 text-muted-foreground"
              aria-hidden="true"
            />
            <span class="cogx-workspace-search-dialog__result-content flex min-w-0 flex-col">
              <span
                class="cogx-workspace-search-dialog__file-name-row flex min-w-0 items-center gap-1.5"
              >
                <span
                  class="cogx-workspace-search-dialog__file-name truncate text-xs font-medium text-foreground"
                  >{{ hit.name }}</span
                >
                <span
                  v-if="hit.kind === 'content' && hit.line !== null"
                  class="cogx-workspace-search-dialog__file-line shrink-0 text-2xs text-muted-foreground"
                >
                  {{ t("workspaceSearch.contentHit", { line: hit.line }) }}
                </span>
              </span>
              <span
                class="cogx-workspace-search-dialog__file-path truncate text-2xs text-muted-foreground"
                >{{ hit.path }}</span
              >
              <span
                v-if="hit.kind === 'content' && hit.snippet.length > 0"
                class="cogx-workspace-search-dialog__file-snippet truncate text-2xs text-muted-foreground/80"
              >
                {{ hit.snippet }}
              </span>
            </span>
          </Button>
        </template>

        <p
          v-if="truncated"
          class="cogx-workspace-search-dialog__truncated px-1 text-2xs text-muted-foreground"
        >
          {{ t("workspaceSearch.truncated") }}
        </p>
        <p
          v-if="searchError !== null"
          class="cogx-workspace-search-dialog__error cogx-selectable px-1 text-xs text-destructive"
        >
          {{ searchError }}
        </p>
        <p
          v-if="showEmpty"
          class="cogx-workspace-search-dialog__empty px-1 py-4 text-center text-xs text-muted-foreground"
        >
          {{ t("workspaceSearch.empty") }}
        </p>
      </div>
    </DialogContent>
  </Dialog>
</template>
