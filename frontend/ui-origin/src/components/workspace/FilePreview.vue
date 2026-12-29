<script setup lang="ts">
// 工作区文件只读预览：文本用 pre 展示，图片用 img 展示，其余或超大文件显示占位提示。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { WorkspaceFilePreviewResult } from "@cogx/shared/types/WorkspaceFilePreviewResult";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { formatBytes } from "@src/ui/format";
import { Spinner } from "@src/components/ui/spinner";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  path: string;
  title: string;
}>();
const { t } = useI18n();

const loading = ref(false);
const error = ref<string | null>(null);
const preview = ref<WorkspaceFilePreviewResult | null>(null);

async function load(): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  error.value = null;
  preview.value = null;
  try {
    preview.value = await props.client.api.workspace.files.read({
      workspace_id: props.workspaceId,
      path: props.path,
    });
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    loading.value = false;
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="cogx-file-preview flex h-full w-full flex-col overflow-hidden bg-background">
    <div v-if="loading" class="cogx-file-preview__loading flex flex-1 items-center justify-center">
      <Spinner class="size-5 text-muted-foreground" />
    </div>
    <div
      v-else-if="error !== null"
      class="cogx-file-preview__error cogx-selectable flex flex-1 items-center justify-center p-6 text-sm text-destructive"
    >
      {{ error }}
    </div>
    <pre
      v-else-if="preview !== null && preview.kind === 'text'"
      class="cogx-file-preview__text cogx-selectable m-0 h-full w-full overflow-auto whitespace-pre-wrap break-words p-4 font-mono text-xs leading-relaxed text-foreground"
      >{{ preview.content }}</pre>
    <div
      v-else-if="preview !== null && preview.kind === 'image'"
      class="cogx-file-preview__image flex h-full w-full items-center justify-center overflow-auto p-4"
    >
      <img
        :src="preview.content"
        :alt="title"
        class="cogx-file-preview__image-content max-h-full max-w-full object-contain"
      />
    </div>
    <div
      v-else-if="preview !== null"
      class="cogx-file-preview__unsupported flex flex-1 flex-col items-center justify-center gap-2 p-6 text-center"
    >
      <p class="cogx-file-preview__unsupported-title text-sm font-medium text-foreground">
        {{ t("workspacePreview.unsupportedTitle") }}
      </p>
      <p class="cogx-file-preview__unsupported-desc text-xs text-muted-foreground">
        {{ t("workspacePreview.unsupportedDesc", { size: formatBytes(preview.size) }) }}
      </p>
    </div>
  </div>
</template>
