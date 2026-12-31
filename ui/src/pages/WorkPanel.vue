<script setup lang="ts">
// The work item opened beside the DevOps page's list: who has it, its chats and its steps, and in a grey column beside
// them (one after another in a narrow panel) its state, its time, its pull requests and what happened to it.
// What it is in stands before it, as a link that opens that here.
// Until it is read it shows what the list already knows. A step, a pull request and the item itself open in DevOps (desktop app only).
import { ChevronRight, ExternalLink, Hand, X } from '@lucide/vue';
import { computed, ref, useTemplateRef } from 'vue';
import { api, type DevOpsItem, type Session, type WorkItem } from '../api';
import KindMark from '../components/KindMark.vue';
import StagePill from '../components/StagePill.vue';
import WButton from '../components/WButton.vue';
import WhoMark from '../components/WhoMark.vue';
import WIconButton from '../components/WIconButton.vue';
import WorkLog from '../components/WorkLog.vue';
import WTooltip from '../components/WTooltip.vue';
import { dayText } from '../format';
import { workPath, type WorkTab } from '../route';
import { shownState } from '../sessions';
import { nameTip } from '../tips';
import { act, store } from '../store';
import { chatsText, holderOf, holds, howLong, itemHours, pullsText, stagesOf, tasksText } from '../work';
import WorkChats from './WorkChats.vue';
import WorkPulls from './WorkPulls.vue';
import WorkSection from './WorkSection.vue';
import WorkSteps from './WorkSteps.vue';
import WorkTotal from './WorkTotal.vue';

const props = defineProps<{
  id: number;
  /** Its row in the list; none once it has left it. */
  row: WorkItem | null;
  /** It is a task in an item of the list, whose card has its time. */
  isStep: boolean;
  /** What it is in. */
  parent: WorkItem | null;
  tab: WorkTab;
  /** The chats for it. */
  chats: Session[];
  view: DevOpsItem | null;
  /** Why Warden itself could not answer. */
  error: string | null;
}>();
const emit = defineEmits<{ close: [] }>();
const body = useTemplateRef<HTMLElement>('body');
defineExpose({ focus: () => body.value?.focus({ preventScroll: true }) });

const item = computed(() => props.view?.item ?? null);
const about = computed(() => item.value ?? props.row);
const canOpen = computed(() => !!store.state?.desktop);
const waiting = computed(() => props.row?.pullsWaiting ?? 0);
const stages = computed(() => (item.value ? stagesOf(item.value, waiting.value) : []));
const has = computed(() => about.value && holderOf(about.value, props.chats));
/** Since when they have it: a chat's wait, else as long as it has been in its state; how long one works is on its line. */
const since = computed(() => (has.value?.works ? null : (has.value?.waits ?? about.value?.since ?? null)));
/** Beside who has it: the chat that says so, who DevOps says then, and what the list knows of it. */
const beside = computed(() =>
  [
    has.value ? holds(has.value) : '',
    about.value && has.value?.chat && !(has.value.you && about.value.mine)
      ? `Assigned to ${about.value.mine ? 'you' : (about.value.assignee ?? 'no one')}.`
      : '',
    props.row?.tasks ? `You have ${tasksText(props.row.tasks)} in it.` : '',
    waiting.value ? `It is closed, but ${pullsText(waiting.value)}.` : '',
  ]
    .filter(Boolean)
    .join(' '),
);
/** Nothing here needs the user: what does is said above the list. */
const problem = computed(() => props.error ?? props.view?.problem?.message ?? null);

/** Its hours in all, once there are any; a task in an item has its time in that item's panel. */
const total = computed(() => {
  const all = item.value && !props.isStep ? itemHours(item.value) : null;
  return all && (all.estimate !== null || all.worked !== null) ? all : null;
});

/** What goes on in its chats, else how many there are. */
const chatsNote = computed(() => {
  const busy = props.chats.filter((s) => ['waiting', 'working'].includes(shownState(s)));
  return chatsText(busy) || String(props.chats.length);
});
const stepsNote = computed(() => {
  const steps = item.value?.steps ?? [];
  return steps.length ? `${steps.filter((s) => s.progress === 'done').length} of ${steps.length} done` : '';
});
/** DevOps gave only the newest of them: then nothing is said of all. */
const pullsNote = computed(() => {
  const pulls = item.value?.pullRequests ?? [];
  const open = pulls.filter((p) => p.state !== 'merged').length;
  if (open) return `${open} open`;
  return pulls.length && !item.value?.morePullRequests ? 'all merged' : '';
});

const openError = ref<string | null>(null);
async function open(what: { item: number } | { pullRequest: number }): Promise<void> {
  openError.value = await act(() => api.openDevOps(what));
}
</script>

<template>
  <section class="work-piece card flex min-w-0 flex-auto flex-col overflow-hidden" aria-label="Work item" data-panel>
    <header class="flex h-13 shrink-0 items-center gap-2.5 border-b border-divider pr-3 pl-6 text-13">
      <template v-if="props.parent">
        <WTooltip
          :text="`${props.parent.typeName} ${props.parent.id}, ${props.parent.title}`"
          :card="() => nameTip(props.parent!)"
          as-child
        >
          <a
            :href="`#/${workPath(props.tab, props.parent.id)}`"
            class="-ml-2 flex h-7 min-w-0 items-center gap-2 rounded-lg px-2 text-secondary hov:bg-chip-off hov:text-text press:bg-press press:text-text focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
            data-parent
          >
            <KindMark :kind="props.parent.kind" :name="props.parent.typeName" />
            <span class="truncate">{{ props.parent.title }}</span>
          </a>
        </WTooltip>
        <ChevronRight class="-mx-2 size-3.5 shrink-0 text-icon" aria-hidden="true" />
      </template>
      <KindMark v-if="about" :kind="about.kind" />
      <span class="font-medium whitespace-nowrap text-secondary tabular-nums"
        >{{ about?.typeName ?? 'Work item' }} {{ props.id }}</span
      >
      <span class="ml-auto flex shrink-0 items-center gap-1.5">
        <WButton v-if="canOpen && about" size="sm" :icon="ExternalLink" data-open-item @click="open({ item: props.id })"
          >Open in DevOps</WButton
        >
        <WIconButton
          size="sm"
          :icon="X"
          label="Close the item"
          tip="Close"
          keys="Esc"
          data-close
          @click="emit('close')"
        />
      </span>
    </header>

    <div
      ref="body"
      tabindex="0"
      role="group"
      :aria-label="about?.title ?? `Work item ${props.id}`"
      class="relative min-h-0 flex-auto overflow-y-auto focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
      data-panel-body
    >
      <p v-if="openError" role="alert" class="border-b border-divider px-6 py-2.5 text-13 font-medium text-attn">
        {{ openError }}
      </p>
      <p
        v-if="problem"
        role="status"
        class="border-b border-divider px-6 py-2.5 text-13 text-secondary"
        data-item-problem
      >
        {{ problem }}
      </p>
      <div v-if="about" class="work-body min-h-full">
        <div class="work-column">
          <div class="order-first px-6 pt-5 pb-6">
            <h2 class="text-20 font-semibold text-pretty wrap-break-word">{{ about.title }}</h2>

            <div class="flex items-start gap-3 rounded-xl border border-outline-border p-4 mt-4" data-who>
              <span v-if="has?.waits != null" class="inline-flex size-5 shrink-0 items-center justify-center"
                ><Hand class="size-4 text-attn-icon" aria-hidden="true"
              /></span>
              <WhoMark v-else :name="about.assignee" :you="has?.you" :works="has?.works" />
              <div class="flex min-w-0 flex-auto flex-col">
                <p class="flex flex-wrap items-baseline gap-x-2 text-14 font-semibold">
                  {{ has?.name }}
                  <span v-if="since !== null" class="text-13 font-normal text-tertiary">{{
                    `for ${howLong(since, store.now)}`
                  }}</span>
                </p>
                <p v-if="beside" class="text-13 text-pretty text-secondary">{{ beside }}</p>
              </div>
            </div>
          </div>

          <WorkSection v-if="props.chats.length" id="chats" title="Chats" :note="chatsNote" data-chats>
            <WorkChats :chats="props.chats" @refused="openError = $event" />
          </WorkSection>

          <!-- A task is a step itself: only one with tasks of its own has any. -->
          <WorkSection v-if="about.kind !== 'task' || stages.length" id="steps" title="Steps" :note="stepsNote">
            <p v-if="!item" role="status" class="text-tertiary" data-reading>
              {{ problem ? 'Not read yet.' : 'Reading its steps, pull requests and activity…' }}
            </p>
            <p v-else-if="!stages.length" class="text-tertiary" data-no-steps>It has no tasks in DevOps.</p>
            <WorkSteps v-else :stages="stages" :opens="canOpen" @open="open({ item: $event })" />
          </WorkSection>
        </div>

        <div class="work-column-side" data-side>
          <!-- In one column it stands under who has it. -->
          <WorkSection id="status" side title="Status" class="-order-1">
            <dl class="grid grid-cols-work-facts items-center gap-x-3 gap-y-2">
              <dt class="text-tertiary">State</dt>
              <dd class="max-w-44 min-w-0"><StagePill :stage="about.stage" :state="about.state" /></dd>
              <template v-if="about.since !== null">
                <dt class="text-tertiary">Since</dt>
                <dd class="min-w-0">
                  {{ dayText(about.since, store.now, true) }}
                  <span class="ml-1 text-tertiary">{{ howLong(about.since, store.now) }}</span>
                </dd>
              </template>
            </dl>
          </WorkSection>

          <WorkSection v-if="total" id="time" side title="Total time">
            <WorkTotal :total="total" :stages="stages" :since="props.view?.countedSince ?? null" />
          </WorkSection>

          <WorkSection
            v-if="item && (item.pullRequests.length || item.pullRequestsRefused)"
            id="pulls"
            side
            title="Pull requests"
            :note="pullsNote"
          >
            <p v-if="item.pullRequestsRefused" class="text-tertiary">The token may not read pull requests.</p>
            <WorkPulls :pulls="item.pullRequests" :opens="canOpen" @open="open({ pullRequest: $event })" />
            <p v-if="item.morePullRequests" class="pt-2 text-12 text-tertiary">
              {{ `The newest ${item.pullRequests.length} are shown.` }}
            </p>
          </WorkSection>

          <WorkSection v-if="item?.activity.length" id="activity" side title="Activity">
            <WorkLog
              :events="item.activity"
              :pulls="item.pullRequests"
              :opens="canOpen"
              @open="open({ pullRequest: $event })"
            />
          </WorkSection>
        </div>
      </div>
    </div>
  </section>
</template>
