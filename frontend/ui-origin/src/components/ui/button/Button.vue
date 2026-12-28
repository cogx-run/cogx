<script setup lang="ts">
import type { PrimitiveProps } from "reka-ui";
import type { HTMLAttributes } from "vue";
import type { ButtonVariants } from ".";
import { cn } from "cn";
import { Primitive } from "reka-ui";
import { Spinner } from "@src/components/ui/spinner";
import { buttonVariants } from ".";

interface Props extends PrimitiveProps {
  variant?: ButtonVariants["variant"];
  size?: ButtonVariants["size"];
  class?: HTMLAttributes["class"];
  bem?: HTMLAttributes["class"];
  disabled?: boolean;
  loading?: boolean;
}

const props = withDefaults(defineProps<Props>(), {
  as: "button",
  disabled: false,
  loading: false,
});
</script>

<template>
  <Primitive
    data-slot="button"
    :data-variant="variant"
    :data-size="size"
    :as="as"
    :as-child="asChild"
    :disabled="props.disabled || props.loading"
    :aria-busy="props.loading ? 'true' : undefined"
    :class="cn(props.bem, 'relative', buttonVariants({ variant, size }), props.class)"
  >
    <Spinner
      v-if="props.loading"
      class="absolute left-1/2 top-1/2 size-4 -translate-x-1/2 -translate-y-1/2"
    />
    <span class="contents" :class="{ invisible: props.loading }">
      <slot />
    </span>
  </Primitive>
</template>
