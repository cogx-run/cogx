<script setup lang="ts">
// 全局管理 → AI助手：介绍外置 AI 助手用法，复制合并提示词，并只读预览内置 Markdown 文档。

import { onMounted, ref } from "vue";
import { useI18n } from "vue-i18n";
import type { HelperDocView } from "@cogx/shared/types/HelperDocView";
import { errorMessage } from "@cogx/ui-api";
import { useControlStore } from "@src/control/context";
import { useToastNotice } from "@src/control/composables/useToastNotice";
import { Button } from "@src/components/ui/button";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";
import { PhCaretDown } from "@phosphor-icons/vue";

const { t } = useI18n();
const store = useControlStore();
const notice = useToastNotice();
const docs = ref<HelperDocView[]>([]);
const expandedFiles = ref<string[]>([]);
const loading = ref(true);
const copying = ref(false);
const downloading = ref(false);
const errorText = ref<string | null>(null);

// 加载 assets/doc 下四份内置文档原文。
async function loadDocs(): Promise<void> {
  loading.value = true;
  errorText.value = null;
  try {
    const result = await store.client.api.helper.docs();
    docs.value = result.docs;
  } catch (error) {
    errorText.value = errorMessage(error);
  } finally {
    loading.value = false;
  }
}

// 点击复制提示词：Rust 合并四份文档与工作区路径后写入系统剪贴板。
async function copyPrompt(): Promise<void> {
  if (copying.value) {
    return;
  }
  copying.value = true;
  try {
    const result = await store.client.api.helper.copy_prompt();
    notice.value = t("aiHelper.copied", {
      count: result.doc_count,
      chars: result.chars,
    });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    copying.value = false;
  }
}

// 下载类型声明：Rust 把随包 cogx.d.ts 写入系统下载目录（同名覆盖），返回保存路径。
async function downloadTypes(): Promise<void> {
  if (downloading.value) {
    return;
  }
  downloading.value = true;
  try {
    const result = await store.client.api.helper.download_types();
    notice.value = t("aiHelper.downloaded", { path: result.path });
  } catch (error) {
    notice.value = errorMessage(error);
  } finally {
    downloading.value = false;
  }
}

// 展开或收起单份文档的原始 Markdown 预览。
function toggleDoc(fileName: string): void {
  if (expandedFiles.value.includes(fileName)) {
    expandedFiles.value = expandedFiles.value.filter((item) => item !== fileName);
    return;
  }
  expandedFiles.value = [...expandedFiles.value, fileName];
}

// 判断指定文档是否展开。
function isDocExpanded(fileName: string): boolean {
  return expandedFiles.value.includes(fileName);
}

onMounted(() => {
  void loadDocs();
});
</script>

<template>
  <PageShell
    block="cogx-page-ai-helper"
    :title="t('aiHelper.title')"
    :description="t('aiHelper.desc')"
  >
    <SectionCard
      block="cogx-page-ai-helper__usage-card"
      :title="t('aiHelper.usageTitle')"
      :description="t('aiHelper.usageDesc')"
    >
      <ol class="cogx-page-ai-helper__steps flex flex-col gap-2 text-sm text-foreground">
        <li class="cogx-page-ai-helper__step">{{ t("aiHelper.stepCopy") }}</li>
        <li class="cogx-page-ai-helper__step">{{ t("aiHelper.stepPaste") }}</li>
        <li class="cogx-page-ai-helper__step">{{ t("aiHelper.stepAsk") }}</li>
      </ol>
      <div class="cogx-page-ai-helper__copy-row flex flex-wrap items-center gap-2">
        <Button bem="cogx-page-ai-helper__copy-button" :loading="copying" @click="copyPrompt">
          {{ t("aiHelper.copyAction") }}
        </Button>
        <span class="cogx-page-ai-helper__copy-hint text-xs text-muted-foreground">
          {{ t("aiHelper.copyHint") }}
        </span>
      </div>
      <div class="cogx-page-ai-helper__download-row flex flex-wrap items-center gap-2">
        <Button
          bem="cogx-page-ai-helper__download-button"
          variant="outline"
          :loading="downloading"
          @click="downloadTypes"
        >
          {{ t("aiHelper.downloadAction") }}
        </Button>
        <span class="cogx-page-ai-helper__download-hint text-xs text-muted-foreground">
          {{ t("aiHelper.downloadHint") }}
        </span>
      </div>
    </SectionCard>

    <SectionCard block="cogx-page-ai-helper__intro-card">
      <p class="cogx-page-ai-helper__lead text-sm text-foreground">
        {{ t("aiHelper.lead") }}
      </p>
      <div class="cogx-page-ai-helper__capabilities flex flex-col gap-2">
        <p
          class="cogx-page-ai-helper__capabilities-title text-xs font-medium text-muted-foreground"
        >
          {{ t("aiHelper.capabilitiesTitle") }}
        </p>
        <ul
          class="cogx-page-ai-helper__capability-list flex flex-col gap-1.5 text-sm text-foreground"
        >
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityIntro") }}</li>
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityPlugin") }}</li>
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityTheme") }}</li>
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityLocate") }}</li>
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityConcept") }}</li>
          <li class="cogx-page-ai-helper__capability">{{ t("aiHelper.capabilityFuture") }}</li>
        </ul>
      </div>
    </SectionCard>

    <SectionCard
      block="cogx-page-ai-helper__docs-card"
      :title="t('aiHelper.previewTitle')"
      :description="t('aiHelper.previewDesc')"
    >
      <p class="cogx-page-ai-helper__loading min-h-4 text-xs text-muted-foreground">
        {{ loading ? t("aiHelper.loading") : (errorText ?? "") }}
      </p>
      <div class="cogx-page-ai-helper__doc-list flex flex-col gap-2">
        <div
          v-for="doc in docs"
          :key="doc.file_name"
          class="cogx-page-ai-helper__doc rounded-lg border border-border/70 bg-muted/20"
          :class="{ 'cogx-page-ai-helper__doc--expanded': isDocExpanded(doc.file_name) }"
        >
          <button
            type="button"
            class="cogx-page-ai-helper__doc-toggle flex w-full items-center justify-between gap-2 px-3 py-2 text-left text-sm text-foreground"
            @click="toggleDoc(doc.file_name)"
          >
            <span class="cogx-page-ai-helper__doc-name font-medium">{{ doc.file_name }}</span>
            <span
              class="cogx-page-ai-helper__doc-meta flex items-center gap-2 text-xs text-muted-foreground"
            >
              <span class="cogx-page-ai-helper__doc-chars">
                {{ t("aiHelper.docChars", { chars: doc.content.length }) }}
              </span>
              <PhCaretDown
                class="cogx-page-ai-helper__doc-caret size-3.5 transition-transform"
                :class="{ 'rotate-180': isDocExpanded(doc.file_name) }"
                aria-hidden="true"
              />
            </span>
          </button>
          <pre
            v-if="isDocExpanded(doc.file_name)"
            class="cogx-page-ai-helper__doc-content cogx-selectable whitespace-pre-wrap break-words border-t border-border/60 px-3 py-2 font-mono text-xs leading-5 text-foreground"
            >{{ doc.content }}</pre>
        </div>
      </div>
    </SectionCard>
  </PageShell>
</template>
