<script setup lang="ts">
// The work item opened beside the DevOps page's list: who has it, its steps under their stages, each a task of its own
// in DevOps, and beside them (below in a narrow panel) its state, its chats, its pull requests and what happened to it.
// What it is in stands before it, as a link that opens that here.
// Until it is read it shows what the list already knows. A step, a pull request and the item itself open in DevOps (desktop app only).
import { ChevronRight, ExternalLink, Hand, X } from '@lucide/vue';
import { computed, ref, useTemplateRef } from 'vue';
import { api, type DevOpsItem, type Session, type WorkItem, type WorkStep } from '../api';
import HoursBar from '../components/HoursBar.vue';
import KindMark from '../components/KindMark.vue';
import PullMark from '../components/PullMark.vue';
import SessionRow from '../components/SessionRow.vue';
import StagePill from '../components/StagePill.vue';
import StepMark from '../components/StepMark.vue';
import WButton from '../components/WButton.vue';
import WhoMark from '../components/WhoMark.vue';
import WIconButton from '../components/WIconButton.vue';
import WorkHours from '../components/WorkHours.vue';
import WorkLog from '../components/WorkLog.vue';
import WTag from '../components/WTag.vue';
import WTooltip from '../components/WTooltip.vue';
import { dayText } from '../format';
import { workPath, type WorkTab } from '../route';
import { chatsOpen, sessionTree } from '../sessions';
import { actualTip, nameTip, pullCard, stepTip } from '../tips';
import { act, store } from '../store';
import {
  holderOf,
  holds,
  hours,
  hoursParts,
  howLong,
  itemHours,
  offWords,
  PULL_STATE,
  pullName,
  pullTip,
  pullsText,
  SAID,
  stageHours,
  stagesOf,
  stepHours,
  stepText,
  tasksText,
  whoName,
  type StageView,
} from '../work';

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
const chatRows = computed(() => sessionTree(props.chats));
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

/** Its hours in all, and the parts of its steps' bars, all on the scale of the longest. */
const total = computed(() => item.value && itemHours(item.value));
const bars = computed(() => (item.value?.steps ?? []).map((s) => hoursParts(stepHours(s))));
const scale = computed(
  () => Math.max(...bars.value.map((b) => b.reduce((all, p) => all + p.hours, 0)), 0) || undefined,
);
const LEGEND = [
  { kind: 'actual', name: 'Actual', fill: 'bg-bar-idle' },
  { kind: 'under', name: 'Under', fill: 'bg-bar-low' },
  { kind: 'over', name: 'Over', fill: 'bg-bar-high' },
  { kind: 'estimate', name: 'Estimate', fill: 'bg-hours-estimate' },
];
const legend = computed(() => LEGEND.filter((l) => bars.value.some((b) => b.some((p) => p.kind === l.kind))));
const ACTUAL =
  'The time Claude and Codex worked on it, without the time they waited for you. Chats working at the same time add up.';

const openError = ref<string | null>(null);
async function open(what: { item: number } | { pullRequest: number }): Promise<void> {
  openError.value = await act(() => api.openDevOps(what));
}

/** Who has it, while it is still to do. */
const whoOf = (s: WorkStep) => (s.progress === 'done' ? null : whoName(s));
/** A line of the steps: its cells stand in the columns of the whole list. */
const ROW = 'col-span-full grid grid-cols-subgrid items-baseline rounded-lg px-2.5 py-1.5 text-left';
const ACTS =
  'cursor-pointer hov:bg-row-hover press:bg-row-press focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator';
const NAME = { done: 'text-secondary', now: 'font-semibold text-text', todo: 'text-text' };
const NUMBER = 'work-cell work-number col-start-3 text-12 text-tertiary tabular-nums';
const WHO = 'work-cell col-start-4 max-w-32 truncate';
const HEADING = 'mb-1 flex items-baseline gap-2 text-13 font-semibold';
/** One stage's line is a button only when it is a step itself. */
const opens = (s: StageView) => canOpen.value && !!s.one;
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
      <div v-if="about" class="grid min-h-full grid-cols-work-piece">
        <div class="flex min-w-0 flex-col gap-6 pt-5 pr-5 pb-8 pl-6">
          <h2 class="text-20 font-semibold text-balance wrap-break-word">{{ about.title }}</h2>

          <div class="flex items-start gap-3 rounded-xl border border-outline-border p-4" data-who>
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

          <!-- A task is a step itself: only one with tasks of its own has any. -->
          <section
            v-if="about.kind !== 'task' || stages.length"
            aria-labelledby="steps-heading"
            class="-mx-2.5 grid grid-cols-work-steps gap-y-2 text-13"
          >
            <div class="col-span-full flex items-baseline justify-between gap-3 px-2.5">
              <h3 id="steps-heading" class="font-semibold">Steps</h3>
              <span v-if="legend.length" aria-hidden="true" class="flex gap-3 text-12 text-tertiary" data-hours-legend>
                <span v-for="l in legend" :key="l.kind" class="flex items-center gap-1.5"
                  ><span :class="['size-2 rounded-xs', l.fill]"></span>{{ l.name }}</span
                >
              </span>
            </div>
            <p v-if="!item" role="status" class="col-span-full px-2.5 text-tertiary" data-reading>
              {{ problem ? 'Not read yet.' : 'Reading its steps, pull requests and activity…' }}
            </p>
            <p v-else-if="!stages.length" class="col-span-full px-2.5 text-tertiary" data-no-steps>
              It has no tasks in DevOps.
            </p>
            <div v-for="s in stages" :key="s.key" class="col-span-full grid grid-cols-subgrid" :data-stage="s.key">
              <!-- A stage that is one step of its own name is that step. -->
              <WTooltip
                :text="s.one ? stepText(s.one, canOpen) : ''"
                :card="() => (s.one ? stepTip(s.one, canOpen) : null)"
                :disabled="!opens(s)"
                as-child
              >
                <component
                  :is="opens(s) ? 'button' : 'div'"
                  :type="opens(s) ? 'button' : undefined"
                  :class="[ROW, 'bg-row-off', opens(s) && ACTS]"
                  :data-step="s.one?.id"
                  @click="s.one && canOpen && open({ item: s.one.id })"
                >
                  <StepMark size="stage" :stage="s.key" :state="s.state" class="self-center" />
                  <!-- Without steps the line has no cells to share, so what it says takes their room. -->
                  <span :class="['flex min-w-0 items-baseline gap-2', !s.steps.length && 'col-start-2 -col-end-1']">
                    <span v-if="s.steps.length" class="sr-only">{{ SAID[s.state] }}</span>
                    <span class="font-semibold">{{ s.name }}</span>
                    <span class="min-w-0 truncate text-tertiary tabular-nums">{{ s.beside }}</span>
                  </span>
                  <span v-if="s.one" :class="NUMBER">{{ s.one.id }}</span>
                  <span
                    v-if="s.one && whoOf(s.one)"
                    :class="[WHO, s.one.mine ? 'font-medium text-text' : 'text-secondary']"
                    >{{ whoOf(s.one) }}</span
                  >
                  <!-- One step's hours are its own. -->
                  <WorkHours
                    v-if="s.one || s.steps.length > 1"
                    :value="stageHours(s)"
                    :scale="s.one ? scale : undefined"
                    total
                  />
                </component>
              </WTooltip>
              <ul v-if="s.steps.length && !s.one" class="col-span-full grid grid-cols-subgrid pt-1">
                <li v-for="step in s.steps" :key="step.id" class="col-span-full grid grid-cols-subgrid">
                  <WTooltip
                    :text="stepText(step, canOpen)"
                    :card="() => stepTip(step, canOpen)"
                    :disabled="!canOpen"
                    as-child
                  >
                    <component
                      :is="canOpen ? 'button' : 'div'"
                      :type="canOpen ? 'button' : undefined"
                      :class="[ROW, canOpen && ACTS]"
                      :data-step="step.id"
                      @click="canOpen && open({ item: step.id })"
                    >
                      <span class="flex h-5 self-start"
                        ><StepMark size="step" :stage="s.key" :state="step.progress" class="self-center"
                      /></span>
                      <span :class="['min-w-0 text-pretty wrap-break-word', NAME[step.progress]]"
                        ><span class="sr-only">{{ SAID[step.progress] }}</span
                        >{{ step.name }}</span
                      >
                      <span :class="NUMBER">{{ step.id }}</span>
                      <span v-if="whoOf(step)" :class="[WHO, step.mine ? 'font-medium text-text' : 'text-secondary']">{{
                        whoOf(step)
                      }}</span>
                      <WorkHours :value="stepHours(step)" :scale="scale" />
                    </component>
                  </WTooltip>
                </li>
              </ul>
            </div>
          </section>
        </div>

        <div class="work-side flex min-w-0 flex-col gap-7 px-6 pt-5 pb-8 text-13" data-side>
          <dl class="grid grid-cols-work-facts items-center gap-x-3 gap-y-2">
            <dt class="text-tertiary">Status</dt>
            <dd class="max-w-44 min-w-0"><StagePill :stage="about.stage" :state="about.state" /></dd>
            <template v-if="about.since !== null">
              <dt class="text-tertiary">Since</dt>
              <dd class="min-w-0">{{ dayText(about.since, store.now, true) }}</dd>
            </template>
          </dl>

          <!-- The whole item: what it was to take, what it took so far, and how the two compare. -->
          <section
            v-if="total && !props.isStep && (total.estimate !== null || total.worked !== null)"
            aria-labelledby="time-heading"
            data-time
          >
            <h3 id="time-heading" :class="HEADING">Time</h3>
            <HoursBar
              v-if="total.estimate !== null && !total.part"
              class="mt-2 mb-3 block"
              :value="total"
              :scale="Math.max(total.estimate, total.worked ?? 0)"
            />
            <dl class="grid grid-cols-work-facts gap-x-3 gap-y-2 tabular-nums">
              <template v-if="total.estimate !== null">
                <dt class="text-tertiary">Estimate</dt>
                <dd>
                  {{ hours(total.estimate) }}
                  <span v-if="total.part" class="block text-12 text-tertiary">{{
                    `For ${total.part.estimated} of ${total.part.steps} steps`
                  }}</span>
                </dd>
              </template>
              <dt class="text-tertiary">Actual</dt>
              <dd>
                <WTooltip :text="ACTUAL" :card="actualTip" class="font-medium" data-actual>{{
                  total.worked === null ? 'None yet' : hours(total.worked)
                }}</WTooltip>
                <span v-if="total.itself !== null" class="block text-12 text-tertiary">{{
                  `${hours(total.itself)} outside its steps`
                }}</span>
                <span v-if="total.partial && props.view?.countedSince" class="block text-12 text-tertiary" data-since>{{
                  `Counted since ${dayText(props.view.countedSince, store.now)}`
                }}</span>
              </dd>
              <template v-if="total.off !== null">
                <dt class="text-tertiary">Difference</dt>
                <dd :class="['font-medium', total.off > 0 ? 'text-danger' : total.off < 0 && 'text-ok']" data-off>
                  {{ offWords(total.off) }}
                </dd>
              </template>
              <template v-else-if="total.left !== null">
                <dt class="text-tertiary">Left</dt>
                <dd data-left>{{ hours(total.left) }}</dd>
              </template>
            </dl>
          </section>

          <section v-if="chatRows.length" aria-labelledby="chats-heading" data-chats>
            <h3 id="chats-heading" :class="HEADING">
              Chats
              <span class="font-normal text-tertiary tabular-nums">{{
                chatRows.filter((r) => r.depth === 0).length
              }}</span>
            </h3>
            <ul class="now-list">
              <SessionRow
                v-for="r in chatRows"
                :key="`${r.session.provider}:${r.session.id}`"
                :row="r"
                bare
                waits
                :opens="chatsOpen(chatRows, store.state)"
                @refused="openError = $event"
              />
            </ul>
          </section>

          <section
            v-if="item && (item.pullRequests.length || item.pullRequestsRefused)"
            aria-labelledby="pulls-heading"
          >
            <h3 id="pulls-heading" :class="HEADING">
              Pull requests
              <span v-if="item.pullRequests.length" class="font-normal text-tertiary tabular-nums">{{
                item.pullRequests.length + item.morePullRequests
              }}</span>
            </h3>
            <p v-if="item.pullRequestsRefused" class="text-tertiary">The token may not read pull requests.</p>
            <ul>
              <li v-for="p in item.pullRequests" :key="p.id">
                <WTooltip
                  :text="pullTip(p, store.now) + (canOpen ? '\nOpens in Azure DevOps' : '')"
                  :card="() => pullCard(p, store.now, canOpen)"
                  :disabled="!canOpen"
                  as-child
                >
                  <component
                    :is="canOpen ? 'button' : 'div'"
                    :type="canOpen ? 'button' : undefined"
                    :class="['-mx-2 flex w-full items-start gap-2.5 rounded-lg px-2 py-1.5 text-left', canOpen && ACTS]"
                    :data-pull="p.id"
                    @click="canOpen && open({ pullRequest: p.id })"
                  >
                    <span class="flex h-5 items-center"><PullMark :state="p.state" /></span>
                    <span class="flex min-w-0 flex-auto flex-col">
                      <span :class="['truncate', p.state === 'merged' && 'text-secondary']">{{ pullName(p) }}</span>
                      <span class="mt-1 flex items-center gap-2 text-12 whitespace-nowrap text-tertiary tabular-nums">
                        <WTag :look="PULL_STATE[p.state].look">{{ PULL_STATE[p.state].name }}</WTag>
                        <span class="min-w-0 truncate">{{ p.target }}</span>
                        <span>{{ p.id }}</span>
                      </span>
                    </span>
                  </component>
                </WTooltip>
              </li>
            </ul>
            <p v-if="item.morePullRequests" class="pt-1 text-12 text-tertiary">
              {{ `The newest ${item.pullRequests.length} are shown.` }}
            </p>
          </section>

          <section v-if="item?.activity.length" aria-labelledby="activity-heading">
            <h3 id="activity-heading" :class="HEADING">Activity</h3>
            <WorkLog :events="item.activity" class="pt-1" />
          </section>
        </div>
      </div>
    </div>
  </section>
</template>
