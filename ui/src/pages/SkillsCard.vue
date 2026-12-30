<script setup lang="ts">
// The Overview's Skills widget: the user's own skills, each with its slash name and one line of what it is, and in the
// tooltip what it does and when to use it. Nothing while there are none.
import { computed } from 'vue';
import WList from '../components/WList.vue';
import WListItem from '../components/WListItem.vue';
import WTooltip from '../components/WTooltip.vue';
import WWidget from '../components/WWidget.vue';
import { store } from '../store';
import { skillTip } from '../tips';

const skills = computed(() => store.state?.skills ?? []);
</script>

<template>
  <WWidget v-if="skills.length" title="Skills" heading-id="skills-heading">
    <template #title-after>
      <span class="ml-1 font-normal text-tertiary tabular-nums">{{ skills.length }}</span>
    </template>
    <WList bare>
      <WListItem v-for="s in skills" :key="s.name" plain>
        <WTooltip
          :text="s.description || s.line"
          :card="() => skillTip(s.name, s.line, s.description)"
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
