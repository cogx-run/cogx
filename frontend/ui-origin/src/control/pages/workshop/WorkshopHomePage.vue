<script setup lang="ts">
// CogX 工坊首页：综合搜索与分类入口的丰富占位页，当前标记为开发中。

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
import { Card, CardContent } from "@src/components/ui/card";
import { Input } from "@src/components/ui/input";
import PageShell from "@src/components/common/PageShell.vue";
import SectionCard from "@src/components/common/SectionCard.vue";

const { t } = useI18n();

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
  <PageShell :title="t('workshopHome.title')" :description="t('workshopHome.desc')">
    <SectionCard>
      <div
        class="flex flex-col gap-3 rounded-xl border border-primary/20 bg-gradient-to-br from-primary/10 via-card to-card p-5"
      >
        <div class="flex flex-wrap items-center gap-2">
          <h2 class="text-base font-semibold text-foreground">{{ t("workshopHome.heroTitle") }}</h2>
          <Badge variant="secondary">{{ t("workshopPlaceholder.badge") }}</Badge>
        </div>
        <p class="text-sm text-muted-foreground">{{ t("workshopHome.heroDesc") }}</p>
        <Input
          disabled
          class="max-w-xl bg-background/70"
          :placeholder="t('workshopHome.searchPlaceholder')"
        />
        <div class="flex flex-wrap gap-2">
          <span
            v-for="tag in ['UI', '效率', '小工具', '主题', '游戏', '自动化']"
            :key="tag"
            class="rounded-full border border-border/60 bg-background/60 px-2.5 py-0.5 text-xs text-muted-foreground"
          >
            {{ tag }}
          </span>
        </div>
      </div>
    </SectionCard>
    <SectionCard :title="t('workshopHome.categoriesTitle')">
      <div class="grid gap-2 sm:grid-cols-2 lg:grid-cols-4">
        <Card v-for="category in categories" :key="category.key" class="gap-0 py-4">
          <CardContent class="flex items-center gap-3 px-4">
            <span
              class="flex size-9 items-center justify-center rounded-lg bg-primary/10 text-primary"
            >
              <component :is="category.icon" class="size-5" aria-hidden="true" />
            </span>
            <span class="flex min-w-0 flex-col">
              <span class="truncate text-sm font-medium text-foreground">
                {{ t(category.labelKey) }}
              </span>
              <span class="text-xs text-muted-foreground">{{ t("workshopHome.comingSoon") }}</span>
            </span>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
    <SectionCard :title="t('workshopHome.featuredTitle')">
      <div class="grid gap-2 sm:grid-cols-2 lg:grid-cols-3">
        <Card
          v-for="(key, index) in featured"
          :key="key"
          class="gap-0 border-border/60 bg-card/70 py-4"
        >
          <CardContent class="flex flex-col gap-2 px-4">
            <div class="flex items-center gap-2">
              <span
                class="flex size-8 items-center justify-center rounded-md bg-muted text-muted-foreground"
              >
                <PhStar v-if="index % 2 === 0" class="size-4" aria-hidden="true" />
                <PhTrendUp v-else class="size-4" aria-hidden="true" />
              </span>
              <span class="truncate text-sm font-medium text-foreground">{{ t(key) }}</span>
            </div>
            <p class="text-xs text-muted-foreground">{{ t("workshopHome.cardPlaceholder") }}</p>
            <span class="text-xs text-muted-foreground">{{ t("workshopHome.comingSoon") }}</span>
          </CardContent>
        </Card>
      </div>
    </SectionCard>
  </PageShell>
</template>
