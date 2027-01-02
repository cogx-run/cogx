<script setup lang="ts">
// CogX 工坊首页：综合搜索与分类入口的丰富占位页，当前标记为开发中。

import { computed } from "vue";
import { useI18n } from "vue-i18n";
import {
  PhGlobe,
  PhHardDrives,
  PhPackage,
  PhSquaresFour,
  PhStar,
  PhTrendUp,
} from "@phosphor-icons/vue";
import { Badge } from "@src/components/ui/badge";
import { Button } from "@src/components/ui/button";
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import { useControlStore } from "@src/control/context";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();
const store = useControlStore();

// 打开发布我的插件页面：位于工坊首页底部的常驻入口。
function openPublish(): void {
  store.selectMenu("publish");
}
// 本地化标签串按 `|` 分隔，避免在模板里写死文案。
const heroTags = computed(() => t("workshopHome.heroTags").split("|"));

const categories = [
  { key: "local", icon: PhHardDrives, labelKey: "workshopNav.local" },
  { key: "github", icon: PhGlobe, labelKey: "workshopNav.github" },
  { key: "steam", icon: PhPackage, labelKey: "workshopNav.steam" },
  { key: "custom", icon: PhSquaresFour, labelKey: "workshopNav.custom" },
];

const featured = [
  "workshopHome.featuredOne",
  "workshopHome.featuredTwo",
  "workshopHome.featuredThree",
  "workshopHome.featuredFour",
  "workshopHome.featuredFive",
  "workshopHome.featuredSix",
];
</script>

<template>
  <PageShell
    block="cogx-page-workshop-home"
    :title="t('workshopHome.title')"
    :description="t('workshopHome.desc')"
  >
    <SectionCard block="cogx-page-workshop-home__hero-card">
      <div
        class="cogx-page-workshop-home__hero flex flex-col gap-3 rounded-xl border border-primary/20 bg-gradient-to-br from-primary/10 via-card to-card p-5"
      >
        <div class="cogx-page-workshop-home__hero-header flex flex-wrap items-center gap-2">
          <h2 class="cogx-page-workshop-home__hero-title text-base font-semibold text-foreground">
            {{ t("workshopHome.heroTitle") }}
          </h2>
          <Badge variant="secondary">{{ t("workshopPlaceholder.badge") }}</Badge>
        </div>
        <p class="cogx-page-workshop-home__hero-desc text-sm text-muted-foreground">
          {{ t("workshopHome.heroDesc") }}
        </p>
        <Input
          disabled
          class="max-w-xl bg-background/70"
          :placeholder="t('workshopHome.searchPlaceholder')"
        />
        <div class="cogx-page-workshop-home__hero-tags flex flex-wrap gap-2">
          <span
            v-for="tag in heroTags"
            :key="tag"
            class="cogx-page-workshop-home__hero-tag rounded-full border border-border/60 bg-background/60 px-2.5 py-0.5 text-xs text-muted-foreground"
          >
            {{ tag }}
          </span>
        </div>
      </div>
    </SectionCard>
    <SectionCard
      block="cogx-page-workshop-home__categories-card"
      :title="t('workshopHome.categoriesTitle')"
    >
      <div class="cogx-page-workshop-home__category-list grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <Card
          v-for="category in categories"
          :key="category.key"
          bem="cogx-page-workshop-home__category-card"
          class="gap-0 py-4"
        >
          <CardContent class="flex items-center gap-3 px-4">
            <span
              class="cogx-page-workshop-home__category-icon flex size-9 items-center justify-center rounded-lg bg-primary/10 text-primary"
            >
              <component :is="category.icon" class="size-5" aria-hidden="true" />
            </span>
            <span class="cogx-page-workshop-home__category-body flex min-w-0 flex-col">
              <span
                class="cogx-page-workshop-home__category-title truncate text-sm font-medium text-foreground"
              >
                {{ t(category.labelKey) }}
              </span>
              <span class="cogx-page-workshop-home__category-meta text-xs text-muted-foreground">
                {{ t("workshopHome.comingSoon") }}
              </span>
            </span>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
    <SectionCard
      block="cogx-page-workshop-home__featured-card"
      :title="t('workshopHome.featuredTitle')"
    >
      <div class="cogx-page-workshop-home__featured-list grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
        <Card
          v-for="(key, index) in featured"
          :key="key"
          bem="cogx-page-workshop-home__featured-item"
          class="gap-0 border-border/60 bg-card/70 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div class="cogx-page-workshop-home__featured-item-header flex items-center gap-2">
              <span
                class="cogx-page-workshop-home__featured-item-icon flex size-8 items-center justify-center rounded-md bg-muted text-muted-foreground"
              >
                <PhStar v-if="index % 2 === 0" class="size-4" aria-hidden="true" />
                <PhTrendUp v-else class="size-4" aria-hidden="true" />
              </span>
              <span
                class="cogx-page-workshop-home__featured-item-title truncate text-sm font-medium text-foreground"
              >
                {{ t(key) }}
              </span>
            </div>
            <p class="cogx-page-workshop-home__featured-item-desc text-xs text-muted-foreground">
              {{ t("workshopHome.cardPlaceholder") }}
            </p>
            <span class="cogx-page-workshop-home__featured-item-meta text-xs text-muted-foreground">
              {{ t("workshopHome.comingSoon") }}
            </span>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
    <SectionCard block="cogx-page-workshop-home__publish-card">
      <Button
        variant="outline"
        bem="cogx-page-workshop-home__publish-entry"
        class="h-auto w-full justify-start gap-3 py-4 text-left"
        @click="openPublish"
      >
        <span
          class="cogx-page-workshop-home__publish-icon flex size-9 items-center justify-center rounded-lg bg-primary/10 text-primary"
        >
          <PhPackage class="size-5" aria-hidden="true" />
        </span>
        <span class="cogx-page-workshop-home__publish-body flex flex-col items-start gap-1">
          <span class="cogx-page-workshop-home__publish-title text-sm font-medium">
            {{ t("workshopNav.publish") }}
          </span>
          <span class="cogx-page-workshop-home__publish-desc text-xs text-muted-foreground">
            {{ t("workshopPublish.desc") }}
          </span>
        </span>
      </Button>
    </SectionCard>
  </PageShell>
</template>
