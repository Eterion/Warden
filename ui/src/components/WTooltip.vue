<script setup lang="ts">
// A short explanation shown on hover and on keyboard focus. The slot is the trigger: drawn as a plain button so it
// can take focus, styled by the caller through its classes; or, with `as-child`, the caller's own element. That can
// be a focusable control or a hover-only trigger hidden from assistive technology, such as a second idle usage bar.
//
// A name or a line is a small dark label, a shortcut (`keys`) as its keys. Anything with more to say has a `card`
// (TipCard.vue), which waits a little longer, so none flicker by while the pointer crosses a list. A card says only
// what is not in sight, so `text` is still all of it, for screen readers.
//
// The explanation is drawn into the modal the trigger sits in, if any, so it stays inside that dialog's landmark.
import { TooltipContent, TooltipPortal, TooltipProvider, TooltipRoot, TooltipTrigger } from 'reka-ui';
import { computed, useTemplateRef } from 'vue';
import type { Tip } from '../tips';
import TipCard from './TipCard.vue';
import { usePortalTarget } from './portal';

defineOptions({ inheritAttrs: false });
/**
 * `short`: fewer words for the eye than `text` has for screen readers. `keys`: its shortcut, such as "Ctrl+F". `card`: what its card says, asked each time it opens; null draws nothing.
 * `disabled`: nothing shows (its trigger stays as it is, so a control that only sometimes explains itself keeps its focus).
 * `side`: where it is drawn while there is room (above, unless said). A line break in the text starts a new line.
 */
const props = defineProps<{
  text: string;
  short?: string;
  keys?: string;
  card?: () => Tip | null;
  asChild?: boolean;
  disabled?: boolean;
  side?: 'top' | 'bottom' | 'left' | 'right';
}>();
const LABEL_WAIT = 300;
const CARD_WAIT = 500;

const spoken = computed(() => (props.keys ? `${props.text}, ${props.keys}` : props.text));
const trigger = useTemplateRef<{ $el: Node | null }>('trigger');
const to = usePortalTarget(trigger);
</script>

<template>
  <TooltipProvider :delay-duration="props.card ? CARD_WAIT : LABEL_WAIT">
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
        <TooltipContent :side="props.side" :side-offset="6" :collision-padding="8" :aria-label="spoken" class="z-50">
          <TipCard v-if="props.card" :says="props.card" />
          <span
            v-else
            class="flex max-w-80 items-center gap-2 rounded-lg bg-tip px-2.5 py-1.5 text-12 wrap-anywhere whitespace-pre-line text-on-tip shadow-tip"
          >
            {{ props.short ?? props.text }}
            <span v-if="props.keys" class="flex shrink-0 gap-1">
              <kbd
                v-for="k in props.keys.split('+')"
                :key="k"
                class="min-w-4.5 rounded-sm bg-tip-key px-1 text-center font-sans text-11"
                >{{ k }}</kbd
              >
            </span>
          </span>
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  </TooltipProvider>
</template>
