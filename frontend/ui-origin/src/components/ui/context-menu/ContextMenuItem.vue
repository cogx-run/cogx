<script setup lang="ts">
import type { ContextMenuItemProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import { reactiveOmit } from "@vueuse/core";
import { cn } from "cn";
import { ContextMenuItem, useForwardProps } from "reka-ui";

const props = withDefaults(
  defineProps<
    ContextMenuItemProps & {
      class?: HTMLAttributes["class"];
      variant?: "default" | "destructive";
    }
  >(),
  { variant: "default" },
);

const delegatedProps = reactiveOmit(props, "variant", "class");
const forwardedProps = useForwardProps(delegatedProps);
</script>

<template>
  <ContextMenuItem
    data-slot="context-menu-item"
    :data-variant="variant"
    v-bind="forwardedProps"
    :class="
      cn(
        `cogx-hover cogx-hover--subtle relative flex cursor-default items-center gap-2 rounded-sm px-2 py-1.5 text-sm outline-hidden select-none data-[disabled]:pointer-events-none data-[disabled]:opacity-50 data-[variant=destructive]:text-destructive [&_svg]:pointer-events-none [&_svg]:shrink-0 [&_svg:not([class*='size-'])]:size-4 [&_svg:not([class*='text-'])]:text-muted-foreground`,
        props.class,
      )
    "
  >
    <slot />
  </ContextMenuItem>
</template>
