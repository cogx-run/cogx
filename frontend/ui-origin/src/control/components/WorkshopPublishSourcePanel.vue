<script setup lang="ts">
// 工坊发布页 → 建立我的插件源：选源类型，按步骤生成 cogx-source.json，测试通过后显式登记 Github 源。

import { computed, ref, watch } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "@cogx/ui-api";
import type { WorkshopSourcePrepareResult } from "@cogx/shared/types/WorkshopSourcePrepareResult";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { useControlStore } from "@src/control/context";
import { useDraft } from "@src/control/composables/useDraft";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Input } from "@src/components/ui/input";
import SectionCard from "@src/components/common/SectionCard.vue";

const props = withDefaults(defineProps<{ githubOnly?: boolean }>(), { githubOnly: false });
const emit = defineEmits<{ (event: "go-publish"): void }>();
const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const activeType = ref("github");
const futureNotice = ref("");
const repo = useDraft("workshopPublish.source.repo", "");
const title = useDraft("workshopPublish.source.title", "");
const description = useDraft("workshopPublish.source.description", "");
const author = useDraft("workshopPublish.source.author", "");
const repoError = ref("");
const titleError = ref("");
const preparing = ref(false);
const testing = ref(false);
const registering = ref(false);
const prepareResult = ref<WorkshopSourcePrepareResult | null>(null);
const testResult = ref<WorkshopSourceTestResult | null>(null);
const generateError = ref("");
const testError = ref("");
const registerError = ref("");
const registered = ref(false);

const sourceTypes = computed(() => [
  { key: "github", title: t("workshopPublish.sourceTypeGithub") },
  { key: "object", title: t("workshopPublish.sourceTypeObject") },
  { key: "server", title: t("workshopPublish.sourceTypeServer") },
  { key: "cloud", title: t("workshopPublish.sourceTypeCloud") },
]);

function errorDetail(error: unknown): string {
  if (error instanceof Error && error.message.trim().length > 0) {
    return error.message;
  }
  return errorMessage(error);
}

function chooseType(key: string): void {
  activeType.value = key;
  futureNotice.value = key === "github" ? "" : t("workshopPublish.sourceTypeFuture");
}

// 仓库地址格式校验：接受 owner/repo 或 github.com 仓库链接。
function isValidRepoInput(value: string): boolean {
  const cleaned = value
    .trim()
    .replace(/\/+$/, "")
    .replace(/\.git$/i, "");
  return /^(?:(?:https?:\/\/)?(?:www\.)?github\.com\/)?[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(
    cleaned,
  );
}

// 校验必填项：仓库地址与源名称，错误就地展示在对应输入框下方。
function validateForm(): boolean {
  repoError.value = "";
  titleError.value = "";
  if (repo.value.trim().length === 0) {
    repoError.value = t("workshopPublish.sourceRepoRequired");
  } else if (!isValidRepoInput(repo.value)) {
    repoError.value = t("workshopPublish.sourceRepoInvalid");
  }
  if (title.value.trim().length === 0) {
    titleError.value = t("workshopPublish.sourceTitleRequired");
  }
  return repoError.value.length === 0 && titleError.value.length === 0;
}

async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast(t("workshopPublish.copied"), "success");
  } catch {
    showToast(t("workshopPublish.noticeCopyFailed"), "error");
  }
}

async function generate(): Promise<void> {
  if (preparing.value || !validateForm()) {
    return;
  }
  preparing.value = true;
  generateError.value = "";
  testError.value = "";
  testResult.value = null;
  registered.value = false;
  try {
    const result = await api.workshop.source_prepare({
      repo: repo.value.trim(),
      title: title.value.trim(),
      description: description.value.trim(),
      author: author.value.trim(),
    });
    prepareResult.value = result;
    if (result.title.trim().length > 0) {
      title.value = result.title;
    }
    if (result.description.trim().length > 0) {
      description.value = result.description;
    }
    if (result.author.trim().length > 0) {
      author.value = result.author;
    }
  } catch (error) {
    generateError.value = errorDetail(error);
  } finally {
    preparing.value = false;
  }
}

async function testSource(): Promise<void> {
  if (testing.value || !validateForm()) {
    return;
  }
  testing.value = true;
  testError.value = "";
  registerError.value = "";
  registered.value = false;
  try {
    testResult.value = await api.workshop.source_test({ repo: repo.value.trim() });
    showToast(t("workshopPublish.sourceTestPassedUnregistered"), "success");
  } catch (error) {
    testError.value = errorDetail(error);
    showToast(t("workshopPublish.sourceTestFailedToast"), "error");
  } finally {
    testing.value = false;
  }
}

async function registerSource(): Promise<void> {
  if (registering.value || !validateForm()) {
    return;
  }
  registering.value = true;
  registerError.value = "";
  try {
    testResult.value = await api.workshop.source_register({ repo: repo.value.trim() });
    registered.value = true;
    await store.refreshGithubSources();
    showToast(t("workshopPublish.sourceRegistered"), "success");
  } catch (error) {
    registerError.value = errorDetail(error);
    showToast(registerError.value, "error");
  } finally {
    registering.value = false;
  }
}

watch(repo, () => {
  repoError.value = "";
  prepareResult.value = null;
  testResult.value = null;
  registered.value = false;
  generateError.value = "";
  testError.value = "";
  registerError.value = "";
});
watch(title, () => {
  titleError.value = "";
});
</script>

<template>
  <div class="cogx-workshop-publish-source flex flex-col gap-4">
    <SectionCard
      block="cogx-workshop-publish-source__form-card"
      :title="t('workshopPublish.sourceTypeGithub')"
    >
      <div
        v-if="!props.githubOnly"
        class="cogx-workshop-publish-source__types flex flex-wrap gap-2"
      >
        <Button
          v-for="item in sourceTypes"
          :key="item.key"
          size="sm"
          :variant="activeType === item.key ? 'default' : 'outline'"
          @click="chooseType(item.key)"
        >
          {{ item.title }}
        </Button>
      </div>
      <p
        v-if="futureNotice.length > 0"
        class="cogx-workshop-publish-source__future-notice text-xs text-muted-foreground"
      >
        {{ futureNotice }}
      </p>

      <template v-if="activeType === 'github'">
        <div class="cogx-workshop-publish-source__steps-block flex flex-col gap-1.5">
          <p
            class="cogx-workshop-publish-source__intro-text cogx-selectable text-xs text-muted-foreground"
          >
            {{ t("workshopPublish.sourceJsonExplain") }}
          </p>
          <div
            class="cogx-workshop-publish-source__steps cogx-selectable flex flex-col gap-0.5 text-xs text-muted-foreground"
          >
            <span class="font-medium text-foreground">{{
              t("workshopPublish.sourceStepsTitle")
            }}</span>
            <span>1. {{ t("workshopPublish.sourceStepOne") }}</span>
            <span>2. {{ t("workshopPublish.sourceStepTwo") }}</span>
            <span>3. {{ t("workshopPublish.sourceStepThree") }}</span>
          </div>
        </div>

        <div class="cogx-workshop-publish-source__form flex flex-col gap-3">
          <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
            <span
              class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
            >
              {{ t("workshopPublish.sourceRepoLabel") }}
              <span class="text-destructive">*</span>
            </span>
            <Input
              v-model="repo"
              class="cogx-workshop-publish-source__repo-input"
              :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
            />
            <span v-if="repoError.length > 0" class="text-xs text-destructive">{{
              repoError
            }}</span>
            <span v-else class="text-xs text-muted-foreground">
              {{ t("workshopPublish.sourceRepoHint") }}
            </span>
          </div>
          <div class="cogx-workshop-publish-source__field-grid grid gap-3 sm:grid-cols-2">
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceTitleLabel") }}
                <span class="text-destructive">*</span>
              </span>
              <Input v-model="title" :placeholder="t('workshopPublish.sourceTitlePlaceholder')" />
              <span v-if="titleError.length > 0" class="text-xs text-destructive">
                {{ titleError }}
              </span>
            </div>
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceAuthorLabel") }}
              </span>
              <Input v-model="author" :placeholder="t('workshopPublish.sourceAuthorPlaceholder')" />
            </div>
          </div>
          <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
            <span
              class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
            >
              {{ t("workshopPublish.sourceDescriptionLabel") }}
            </span>
            <Input
              v-model="description"
              :placeholder="t('workshopPublish.sourceDescriptionPlaceholder')"
            />
          </div>

          <div class="cogx-workshop-publish-source__actions flex flex-wrap items-center gap-2">
            <Button :loading="preparing" @click="generate">
              {{ t("workshopPublish.sourceGenerateAction") }}
            </Button>
            <Button variant="outline" :loading="testing" @click="testSource">
              {{ t("workshopPublish.sourceTestAction") }}
            </Button>
            <Button
              v-if="testResult !== null && !registered"
              :loading="registering"
              @click="registerSource"
            >
              {{ t("workshopPublish.sourceRegisterAction") }}
            </Button>
            <Button v-if="registered" variant="outline" @click="emit('go-publish')">
              {{ t("workshopPublish.goPublishPlugin") }}
            </Button>
          </div>

          <div
            v-if="generateError.length > 0"
            class="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/5 p-2"
          >
            <span class="text-xs font-medium text-destructive">
              {{ t("workshopPublish.sourceGenerateErrorTitle") }}
            </span>
            <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
              generateError
            }}</pre>
          </div>
          <div
            v-if="testError.length > 0"
            class="flex flex-col gap-1 rounded-md border border-destructive/40 bg-destructive/5 p-2"
          >
            <span class="text-xs font-medium text-destructive">
              {{ t("workshopPublish.sourceTestErrorTitle") }}
            </span>
            <pre class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive">{{
              testError
            }}</pre>
          </div>
          <div
            v-if="testResult !== null"
            class="cogx-workshop-publish-source__test-result flex flex-col gap-1 rounded-md border border-border/60 bg-muted/30 p-2 text-xs"
          >
            <span class="text-sm font-medium">{{ testResult.title }}</span>
            <span class="text-muted-foreground">
              {{
                t("workshopPublish.sourceTestDetail", {
                  id: testResult.source_id,
                  count: testResult.entry_count,
                  time: testResult.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
                })
              }}
            </span>
            <span v-if="!registered" class="text-muted-foreground">
              {{ t("workshopPublish.sourceRegisterHint") }}
            </span>
            <Badge v-else variant="secondary">{{ t("workshopPublish.sourceRegistered") }}</Badge>
            <pre
              v-if="registerError.length > 0"
              class="cogx-selectable whitespace-pre-wrap break-all text-xs text-destructive"
              >{{ registerError }}</pre>
          </div>

          <div
            v-if="prepareResult !== null"
            class="cogx-workshop-publish-source__result flex flex-col gap-2 border-t border-border/60 pt-3"
          >
            <span class="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
              <Badge variant="secondary">{{ prepareResult.source_id }}</Badge>
              <span>
                {{
                  prepareResult.has_existing
                    ? t("workshopPublish.sourceExisting")
                    : t("workshopPublish.sourceGenerated")
                }}
              </span>
            </span>
            <div class="flex items-center justify-between gap-2">
              <span class="cogx-selectable text-xs text-muted-foreground">
                {{ t("workshopPublish.sourceJsonLabel") }}
              </span>
              <Button variant="outline" size="sm" @click="copyText(prepareResult.source_json)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
            <pre
              class="cogx-selectable max-h-56 overflow-auto rounded-md border border-border bg-muted/40 p-2 text-xs"
              >{{ prepareResult.source_json }}</pre>
          </div>
        </div>
      </template>
    </SectionCard>
  </div>
</template>
