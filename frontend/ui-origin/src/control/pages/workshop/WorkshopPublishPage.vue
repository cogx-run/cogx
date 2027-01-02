<script setup lang="ts">
// CogX 工坊 → 发布我的插件：顶部两枚横向标签，分别承载「发布本地插件」与「建立我的插件源」。

import { ref } from "vue";
import { useI18n } from "vue-i18n";
import { Button } from "@src/components/ui/button";
import PageShell from "@src/components/common/PageShell.vue";
import WorkshopPublishPluginPanel from "@src/control/components/WorkshopPublishPluginPanel.vue";
import WorkshopPublishSourcePanel from "@src/control/components/WorkshopPublishSourcePanel.vue";
import { useControlStore } from "@src/control/context";

const { t } = useI18n();
const store = useControlStore();
const activeTab = ref<"plugin" | "source">("plugin");

// 候选为空时的「开发一个插件」入口：跳转到插件开发占位页。
function openDevelop(): void {
  store.selectMenu("develop");
}
</script>

<template>
  <PageShell
    block="cogx-page-workshop-publish"
    :title="t('workshopPublish.title')"
    :description="t('workshopPublish.desc')"
  >
    <div class="cogx-page-workshop-publish__tabs flex flex-wrap gap-1 border-b border-border pb-2">
      <Button
        variant="ghost"
        bem="cogx-page-workshop-publish__tab"
        :class="activeTab === 'plugin' ? 'bg-primary/10 text-primary' : ''"
        :aria-pressed="activeTab === 'plugin'"
        @click="activeTab = 'plugin'"
      >
        {{ t("workshopPublish.tabPublishPlugin") }}
      </Button>
      <Button
        variant="ghost"
        bem="cogx-page-workshop-publish__tab"
        :class="activeTab === 'source' ? 'bg-primary/10 text-primary' : ''"
        :aria-pressed="activeTab === 'source'"
        @click="activeTab = 'source'"
      >
        {{ t("workshopPublish.tabCreateSource") }}
      </Button>
    </div>
    <WorkshopPublishPluginPanel
      v-if="activeTab === 'plugin'"
      @go-source="activeTab = 'source'"
      @go-develop="openDevelop"
    />
    <WorkshopPublishSourcePanel v-else @go-publish="activeTab = 'plugin'" />
  </PageShell>
</template>
