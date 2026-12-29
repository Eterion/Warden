<script setup lang="ts">
// A short explanation shown on hover and on keyboard focus. The slot is the trigger: drawn as a plain button so it
// can take focus, styled by the caller through its classes; or, with `as-child`, the caller's own element. That can
// be a focusable control or a hover-only trigger hidden from assistive technology, such as a second idle usage bar.
//
// The explanation is drawn into the modal the trigger sits in, if any, so it stays inside that dialog's landmark.
import { TooltipContent, TooltipPortal, TooltipProvider, TooltipRoot, TooltipTrigger } from 'reka-ui';
import { useTemplateRef } from 'vue';
import { usePortalTarget } from './portal';

defineOptions({ inheritAttrs: false });
/**
 * `disabled`: nothing shows (its trigger stays as it is, so a control that only sometimes explains itself keeps its focus).
 * `side`: where it is drawn while there is room (above, unless said). A line break in the text starts a new line.
 */
const props = defineProps<{ text: string; asChild?: boolean; disabled?: boolean; side?: 'top' | 'left' | 'right' }>();

const trigger = useTemplateRef<{ $el: Node | null }>('trigger');
const to = usePortalTarget(trigger);
</script>

<template>
  <TooltipProvider :delay-duration="300">
    <TooltipRoot :disabled="props.disabled">
      <TooltipTrigger v-if="props.asChild" ref="trigger" v-bind="$attrs" as-child>
        <slot />
      </TooltipTrigger>
      <TooltipTrigger
        v-else
        ref="trigger"
        v-bind="$attrs"
        type="button"
        class="cursor-default rounded-sm hov:bg-row-hover press:bg-row-press focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
      >
        <slot />
      </TooltipTrigger>
      <TooltipPortal :to="to">
        <TooltipContent
          :side="props.side"
          :side-offset="6"
          class="z-50 max-w-80 rounded-lg bg-tip px-2.5 py-1.5 text-12 whitespace-pre-line text-on-tip shadow-tip"
        >
          {{ props.text }}
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  </TooltipProvider>
</template>
