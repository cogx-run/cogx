<script setup lang="ts">
// 工作区文件只读预览：文本用 pre 展示，图片用 img 展示，HTML 用禁用脚本的沙箱 iframe 渲染，
// 其余或已关闭预览的文件显示占位提示与已配置的打开方式。

import { computed, onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { LauncherView } from "@cogx/shared/types/LauncherView";
import type { WorkspaceFilePreviewResult } from "@cogx/shared/types/WorkspaceFilePreviewResult";
import { errorMessage } from "@cogx/ui-api";
import type { HostClient } from "@cogx/ui-api";
import { formatBytes } from "@src/ui/format";
import { fileExtensionOf } from "@src/ui/file-open";
import { fileManagerName, syncFileManagerName } from "@src/ui/file-manager";
import { Button } from "@src/components/ui/button";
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
const actionError = ref<string | null>(null);
const preview = ref<WorkspaceFilePreviewResult | null>(null);
const launchers = ref<LauncherView[]>([]);

const extensionLabel = computed(() => fileExtensionOf(props.path) ?? "");
// 「在资源管理器中显示」按平台显示内置文件管理器名称（macOS 为访达）。
const revealLabel = computed(() =>
  t("fileMenu.openFolder", {
    name: fileManagerName.value ?? t("fileMenu.fileManagerFallback"),
  }),
);
const openerLaunchers = computed<LauncherView[]>(() => {
  const current = preview.value;
  if (current === null) {
    return [];
  }
  const result: LauncherView[] = [];
  for (const id of current.openers) {
    const launcher = launchers.value.find((item) => item.launcher_id === id);
    if (launcher !== undefined) {
      result.push(launcher);
    }
  }
  return result;
});

async function load(): Promise<void> {
  if (loading.value) {
    return;
  }
  loading.value = true;
  error.value = null;
  preview.value = null;
  try {
    const [previewResult, launcherResult] = await Promise.all([
      props.client.api.workspace.files.read({
        workspace_id: props.workspaceId,
        path: props.path,
      }),
      props.client.api.launcher.list(),
    ]);
    preview.value = previewResult;
    launchers.value = launcherResult.launchers;
    syncFileManagerName(launcherResult.launchers);
  } catch (cause) {
    error.value = errorMessage(cause);
  } finally {
    loading.value = false;
  }
}

// 用指定启动器打开当前文件；失败在占位区显示原因。
async function openWith(launcherId: string): Promise<void> {
  actionError.value = null;
  try {
    await props.client.api.workspace.files.open_with({
      workspace_id: props.workspaceId,
      path: props.path,
      launcher_id: launcherId,
    });
  } catch (cause) {
    actionError.value = errorMessage(cause);
  }
}

// 用系统默认程序打开当前文件。
async function openSystem(): Promise<void> {
  actionError.value = null;
  try {
    await props.client.api.workspace.files.open_with({
      workspace_id: props.workspaceId,
      path: props.path,
    });
  } catch (cause) {
    actionError.value = errorMessage(cause);
  }
}

// 在系统文件管理器中显示并选中当前文件。
async function openReveal(): Promise<void> {
  actionError.value = null;
  try {
    await props.client.api.workspace.files.reveal({
      workspace_id: props.workspaceId,
      path: props.path,
    });
  } catch (cause) {
    actionError.value = errorMessage(cause);
  }
}

// 打开控制中心 → 文件打开方式页，配置该后缀的打开方式。
async function openFileManager(): Promise<void> {
  actionError.value = null;
  try {
    await props.client.api.ui.open_control_settings({
      workspace_id: props.workspaceId,
      panel: "files",
    });
  } catch (cause) {
    actionError.value = errorMessage(cause);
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
      v-else-if="preview !== null && preview.kind === 'audio'"
      class="cogx-file-preview__audio flex h-full w-full items-center justify-center overflow-auto p-4"
    >
      <audio
        :src="preview.content"
        controls
        class="cogx-file-preview__audio-player w-full max-w-xl"
      ></audio>
    </div>
    <div
      v-else-if="preview !== null && preview.kind === 'video'"
      class="cogx-file-preview__video flex h-full w-full items-center justify-center overflow-auto bg-black p-4"
    >
      <video
        :src="preview.content"
        controls
        class="cogx-file-preview__video-player max-h-full max-w-full"
      ></video>
    </div>
    <!-- HTML 预览：sandbox 留空表示禁用脚本、表单、同源访问与弹窗，只渲染静态结构与样式。 -->
    <iframe
      v-else-if="preview !== null && preview.kind === 'html'"
      class="cogx-file-preview__html h-full w-full border-0 bg-white"
      sandbox=""
      referrerpolicy="no-referrer"
      :srcdoc="preview.content"
      :title="title"
    ></iframe>
    <div
      v-else-if="preview !== null"
      class="cogx-file-preview__unsupported flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center"
    >
      <div class="cogx-file-preview__unsupported-heading flex flex-col gap-1">
        <p class="cogx-file-preview__unsupported-title text-sm font-medium text-foreground">
          {{ t("workspacePreview.unsupportedTitle") }}
        </p>
        <p class="cogx-file-preview__unsupported-desc text-xs text-muted-foreground">
          {{
            t("workspacePreview.unsupportedDesc", {
              size: formatBytes(preview.size),
              ext: extensionLabel.length > 0 ? extensionLabel : t("workspacePreview.noExtension"),
            })
          }}
        </p>
      </div>
      <div
        v-if="openerLaunchers.length > 0"
        class="cogx-file-preview__openers flex flex-wrap items-center justify-center gap-2"
      >
        <Button
          v-for="launcher in openerLaunchers"
          :key="launcher.launcher_id"
          variant="outline"
          size="sm"
          bem="cogx-file-preview__opener-button"
          @click="openWith(launcher.launcher_id)"
        >
          {{ t("fileMenu.openWith", { name: launcher.name }) }}
        </Button>
      </div>
      <p v-else class="cogx-file-preview__no-openers text-xs text-muted-foreground">
        {{ t("workspacePreview.noOpenersHint") }}
      </p>
      <div class="cogx-file-preview__actions flex flex-wrap items-center justify-center gap-2">
        <Button
          variant="outline"
          size="sm"
          bem="cogx-file-preview__system-button"
          @click="openSystem"
        >
          {{ t("fileMenu.openSystem") }}
        </Button>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-file-preview__reveal-button"
          @click="openReveal"
        >
          {{ revealLabel }}
        </Button>
        <Button
          variant="outline"
          size="sm"
          bem="cogx-file-preview__files-button"
          @click="openFileManager"
        >
          {{ t("workspacePreview.fileManagerAction") }}
        </Button>
      </div>
    </div>
    <div
      v-if="actionError !== null"
      class="cogx-file-preview__action-error fixed bottom-4 right-4 z-[200] max-w-sm rounded-md border border-destructive/40 bg-destructive px-3 py-2 text-xs text-destructive-foreground shadow-lg"
    >
      {{ actionError }}
    </div>
  </div>
</template>
