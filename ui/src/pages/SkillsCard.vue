<script setup lang="ts">
// The Overview's Skills widget: the user's own skills, each with its slash name and one line of what it is, and in the
// tooltip what it does and when to use it. Nothing while there are none.
import { computed, useTemplateRef, type ComponentPublicInstance } from 'vue';
import WList from '../components/WList.vue';
import WListItem from '../components/WListItem.vue';
import WTooltip from '../components/WTooltip.vue';
import WWidget from '../components/WWidget.vue';
import { store } from '../store';
import type { Skill } from '../api';
import { inFull, skillTip } from '../tips';

const skills = computed(() => store.state?.skills ?? []);

const widget = useTemplateRef<ComponentPublicInstance>('widget');
function card(s: Skill) {
  const said = (widget.value?.$el as HTMLElement | undefined)?.querySelector(`[data-skill="${CSS.escape(s.name)}"]`);
  return skillTip(s.name, s.line, s.description, !!said && [...said.children].every(inFull));
}
</script>

<template>
  <WWidget v-if="skills.length" ref="widget" title="Skills" heading-id="skills-heading">
    <template #title-after>
      <span class="ml-1 font-normal text-tertiary tabular-nums">{{ skills.length }}</span>
    </template>
    <WList bare>
      <WListItem v-for="s in skills" :key="s.name" plain>
        <WTooltip
          :text="s.description || s.line"
          :card="() => card(s)"
          :disabled="!s.description && !s.line"
          side="left"
          as-child
        >
          <button
            type="button"
            :data-skill="s.name"
            class="flex w-full cursor-default flex-col px-4 py-2.5 text-left hov:bg-row-hover press:bg-row-press focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
          >
            <span class="max-w-full truncate text-13 font-semibold">/{{ s.name }}</span>
            <span v-if="s.line" class="max-w-full truncate text-12 text-secondary">{{ s.line }}</span>
          </button>
        </WTooltip>
      </WListItem>
    </WList>
  </WWidget>
</template>
