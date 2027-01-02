<script setup lang="ts">
// 工坊发布页 → 建立我的私有源：选择源类型，填写 GitHub 仓库信息，生成 source.json 并测试建立是否成功。

import { computed, ref } from "vue";
import { useI18n } from "vue-i18n";
import { errorMessage } from "@cogx/ui-api";
import type { WorkshopSourcePrepareResult } from "@cogx/shared/types/WorkshopSourcePrepareResult";
import type { WorkshopSourceTestResult } from "@cogx/shared/types/WorkshopSourceTestResult";
import { useControlStore } from "@src/control/context";
import { showToast } from "@src/control/toast";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();
const { api } = store.client;

const activeType = ref("github");
const futureNotice = ref("");
const repo = ref("");
const title = ref("");
const description = ref("");
const author = ref("");
const preparing = ref(false);
const testing = ref(false);
const prepareResult = ref<WorkshopSourcePrepareResult | null>(null);
const testResult = ref<WorkshopSourceTestResult | null>(null);

const sourceTypes = computed(() => [
  {
    key: "github",
    title: t("workshopPublish.sourceTypeGithub"),
    desc: t("workshopPublish.sourceTypeGithubDesc"),
  },
  {
    key: "object",
    title: t("workshopPublish.sourceTypeObject"),
    desc: t("workshopPublish.sourceTypeObjectDesc"),
  },
  {
    key: "server",
    title: t("workshopPublish.sourceTypeServer"),
    desc: t("workshopPublish.sourceTypeServerDesc"),
  },
  {
    key: "cloud",
    title: t("workshopPublish.sourceTypeCloud"),
    desc: t("workshopPublish.sourceTypeCloudDesc"),
  },
]);

// 选择源类型：非 GitHub 类型可点击，但只显示「后续支持」说明。
function chooseType(key: string): void {
  activeType.value = key;
  futureNotice.value = key === "github" ? "" : t("workshopPublish.sourceTypeFuture");
}

// 复制文本到剪贴板并提示。
async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
    showToast(t("workshopPublish.copied"), "success");
  } catch {
    showToast(t("workshopPublish.noticeCopyFailed"), "error");
  }
}

// 生成建源指引：Rust 会检测仓库是否已有 source.json，否则生成空清单模板。
async function generate(): Promise<void> {
  if (repo.value.trim().length === 0) {
    showToast(t("workshopPublish.noticeNoRepo"), "error");
    return;
  }
  if (preparing.value) {
    return;
  }
  preparing.value = true;
  testResult.value = null;
  try {
    prepareResult.value = await api.workshop.source_prepare({
      repo: repo.value.trim(),
      title: title.value.trim(),
      description: description.value.trim(),
      author: author.value.trim(),
    });
  } catch (error) {
    showToast(errorMessage(error), "error");
  } finally {
    preparing.value = false;
  }
}

// 测试建源：拉取仓库 source.json 并校验，成功后自动登记到工坊源列表。
async function testSource(): Promise<void> {
  if (repo.value.trim().length === 0) {
    showToast(t("workshopPublish.noticeNoRepo"), "error");
    return;
  }
  if (testing.value) {
    return;
  }
  testing.value = true;
  try {
    testResult.value = await api.workshop.source_test({ repo: repo.value.trim() });
    showToast(t("workshopPublish.sourceTestSuccess"), "success");
  } catch (error) {
    showToast(errorMessage(error), "error");
  } finally {
    testing.value = false;
  }
}
</script>

<template>
  <div class="cogx-workshop-publish-source flex flex-col gap-4">
    <SectionCard
      block="cogx-workshop-publish-source__type-card"
      :title="t('workshopPublish.sourceTypeTitle')"
    >
      <div class="cogx-workshop-publish-source__type-list grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <Card
          v-for="item in sourceTypes"
          :key="item.key"
          bem="cogx-workshop-publish-source__type-item"
          class="cursor-pointer gap-0 py-3"
          :class="
            activeType === item.key ? 'border-primary bg-primary/5' : 'border-border/60 bg-muted/20'
          "
          @click="chooseType(item.key)"
        >
          <CardContent class="flex flex-col gap-1 px-4">
            <span class="cogx-workshop-publish-source__type-title text-sm font-medium">
              {{ item.title }}
            </span>
            <span class="cogx-workshop-publish-source__type-desc text-xs text-muted-foreground">
              {{ item.desc }}
            </span>
          </CardContent>
        </Card>
      </div>
      <p
        v-if="futureNotice.length > 0"
        class="cogx-workshop-publish-source__future-notice text-xs text-muted-foreground"
      >
        {{ futureNotice }}
      </p>
    </SectionCard>

    <template v-if="activeType === 'github'">
      <SectionCard
        block="cogx-workshop-publish-source__form-card"
        :title="t('workshopPublish.sourceTypeGithub')"
      >
        <div class="cogx-workshop-publish-source__form flex flex-col gap-3">
          <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
            <span
              class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
            >
              {{ t("workshopPublish.sourceRepoLabel") }}
            </span>
            <Input
              v-model="repo"
              class="cogx-workshop-publish-source__repo-input"
              :placeholder="t('workshopPublish.sourceRepoPlaceholder')"
            />
            <span class="cogx-workshop-publish-source__hint text-xs text-muted-foreground">
              {{ t("workshopPublish.sourceRepoHint") }}
            </span>
          </div>
          <div class="cogx-workshop-publish-source__field-grid grid gap-3 sm:grid-cols-2">
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceTitleLabel") }}
              </span>
              <Input
                v-model="title"
                class="cogx-workshop-publish-source__title-input"
                :placeholder="t('workshopPublish.sourceTitlePlaceholder')"
              />
              <span class="cogx-workshop-publish-source__hint text-xs text-muted-foreground">
                {{ t("workshopPublish.sourceTitleDefaultHint") }}
              </span>
            </div>
            <div class="cogx-workshop-publish-source__field flex flex-col gap-1">
              <span
                class="cogx-workshop-publish-source__label text-xs font-medium text-muted-foreground"
              >
                {{ t("workshopPublish.sourceAuthorLabel") }}
              </span>
              <Input
                v-model="author"
                class="cogx-workshop-publish-source__author-input"
                :placeholder="t('workshopPublish.sourceAuthorPlaceholder')"
              />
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
              class="cogx-workshop-publish-source__desc-input"
              :placeholder="t('workshopPublish.sourceDescriptionPlaceholder')"
            />
          </div>
          <div class="cogx-workshop-publish-source__actions flex flex-wrap items-center gap-2">
            <Button
              bem="cogx-workshop-publish-source__generate-button"
              :loading="preparing"
              :disabled="repo.trim().length === 0"
              @click="generate"
            >
              {{ t("workshopPublish.sourceGenerateAction") }}
            </Button>
            <Button
              variant="outline"
              bem="cogx-workshop-publish-source__test-button"
              :loading="testing"
              :disabled="repo.trim().length === 0"
              @click="testSource"
            >
              {{ t("workshopPublish.sourceTestAction") }}
            </Button>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        v-if="prepareResult !== null"
        block="cogx-workshop-publish-source__result-card"
        :title="t('workshopPublish.sourceJsonLabel')"
      >
        <div class="cogx-workshop-publish-source__result flex flex-col gap-3">
          <span
            class="cogx-workshop-publish-source__result-meta flex flex-wrap items-center gap-2 text-xs text-muted-foreground"
          >
            <Badge variant="secondary">{{ prepareResult.source_id }}</Badge>
            <span>
              {{
                prepareResult.has_existing
                  ? t("workshopPublish.sourceExisting")
                  : t("workshopPublish.sourceGenerated")
              }}
            </span>
          </span>
          <div class="cogx-workshop-publish-source__json-block flex flex-col gap-1">
            <div
              class="cogx-workshop-publish-source__json-header flex items-center justify-between gap-2"
            >
              <span class="cogx-workshop-publish-source__label text-xs text-muted-foreground">
                {{ t("workshopPublish.sourceJsonLabel") }}
              </span>
              <Button variant="outline" size="sm" @click="copyText(prepareResult.source_json)">
                {{ t("workshopPublish.copyAction") }}
              </Button>
            </div>
            <pre
              class="cogx-workshop-publish-source__json max-h-64 overflow-auto rounded-md border border-border bg-muted/40 p-3 text-xs"
              >{{ prepareResult.source_json }}</pre>
          </div>
          <div class="cogx-workshop-publish-source__steps flex flex-col gap-1">
            <span class="cogx-workshop-publish-source__steps-title text-xs font-medium">
              {{ t("workshopPublish.sourceStepsTitle") }}
            </span>
            <span class="cogx-workshop-publish-source__step text-xs text-muted-foreground">
              1. {{ t("workshopPublish.sourceStepOne") }}
            </span>
            <span class="cogx-workshop-publish-source__step text-xs text-muted-foreground">
              2. {{ t("workshopPublish.sourceStepTwo") }}
            </span>
            <span class="cogx-workshop-publish-source__step text-xs text-muted-foreground">
              3. {{ t("workshopPublish.sourceStepThree") }}
            </span>
          </div>
        </div>
      </SectionCard>

      <SectionCard
        v-if="testResult !== null"
        block="cogx-workshop-publish-source__success-card"
        :title="t('workshopPublish.sourceTestSuccess')"
      >
        <div class="cogx-workshop-publish-source__success flex flex-col gap-1 text-xs">
          <span class="cogx-workshop-publish-source__success-title text-sm font-medium">
            {{ testResult.title }}
          </span>
          <span class="cogx-workshop-publish-source__success-detail text-muted-foreground">
            {{
              t("workshopPublish.sourceTestDetail", {
                id: testResult.source_id,
                count: testResult.entry_count,
                time: testResult.updated_at ?? t("workshopPublish.sourceUpdatedUnknown"),
              })
            }}
          </span>
        </div>
      </SectionCard>
    </template>
  </div>
</template>
