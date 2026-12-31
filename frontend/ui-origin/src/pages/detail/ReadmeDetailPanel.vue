<script setup lang="ts">
// 独立说明书面板：展示主题或 UI 的说明书原文。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HostClient } from "@cogx/ui-api";
import { errorMessage } from "@cogx/ui-api";
import type { PluginReadme } from "@cogx/shared/types/PluginReadme";
import { Spinner } from "@src/components/ui/spinner";
import ReadmePanel from "@src/components/common/ReadmePanel.vue";

const props = defineProps<{
  client: HostClient;
  workspaceId: string;
  kind: string;
  targetId: string;
}>();

const emit = defineEmits<{ title: [title: string] }>();

const { t } = useI18n();
const api = props.client.api;

const readme = ref<PluginReadme | null>(null);
const title = ref("");
const loading = ref(true);
const error = ref<string | null>(null);

async function load(): Promise<void> {
  loading.value = true;
  error.value = null;
  try {
    if (props.kind === "ui") {
      const detail = await api.interface.get({ ui_id: props.targetId });
      readme.value = detail.readme;
      title.value = detail.ui.title;
    } else {
      const detail = await api.theme.get({
        workspace_id: props.workspaceId,
        theme_id: props.targetId,
      });
      readme.value = detail.readme;
      title.value = detail.theme.title;
    }
    emit("title", title.value);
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
  <div class="cogx-readme-detail flex flex-col gap-3 p-4">
    <div
      v-if="loading"
      class="cogx-readme-detail__loading flex items-center justify-center gap-2 py-12 text-sm text-muted-foreground"
    >
      <Spinner class="size-4" />
      <span>{{ t("readmeDetail.loading") }}</span>
    </div>
    <div
      v-else-if="error !== null"
      class="cogx-readme-detail__error cogx-selectable p-6 text-sm text-destructive"
    >
      {{ error }}
    </div>
    <template v-else>
      <header class="cogx-readme-detail__header flex flex-col gap-0.5">
        <h1 class="cogx-readme-detail__title text-base font-semibold text-foreground">
          {{ title }}
        </h1>
        <span class="cogx-readme-detail__id cogx-selectable text-xs text-muted-foreground">
          {{ targetId }}
        </span>
      </header>
      <ReadmePanel v-if="readme !== null" :readme="readme" />
      <p v-else class="cogx-readme-detail__empty text-xs text-muted-foreground">
        {{ t("readmeDetail.empty") }}
      </p>
    </template>
  </div>
</template>
