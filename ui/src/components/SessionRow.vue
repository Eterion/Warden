<script setup lang="ts">
// A session on one line: its name and project, what it does, on which account and for how long. In a narrow list what it
// does goes under the name and the account is its mark alone. One started by another stands under it, on thin lines. The
// work item it is for, when the caller gives one, stands under its name, and the whole line then opens it; of several
// each is a link of its own. A chat of the Claude app has a button at the end that opens it there. The list around it is
// the caller's, in a `now-list`.
import { ExternalLink, MessageSquare } from '@lucide/vue';
import { computed, nextTick, useTemplateRef, watch } from 'vue';
import { api, type WorkItem } from '../api';
import { isQuiet, runningFor, sessionName, shownState, STATE_LABEL, waitingFor, type TreeRow } from '../sessions';
import { accountLabel, act, store } from '../store';
import { chatTip, inFull, nameTip } from '../tips';
import { itemLine } from '../work';
import AccountIcon from './AccountIcon.vue';
import KindMark from './KindMark.vue';
import SessionTreeLines from './SessionTreeLines.vue';
import StagePill from './StagePill.vue';
import StateIcon from './StateIcon.vue';
import SubagentsBadge from './SubagentsBadge.vue';
import WIconButton from './WIconButton.vue';
import WTooltip from './WTooltip.vue';

/**
 * `bare`: without the inset of a card's rows. `waits`: while it waits for the user, for how long it has, in place of how
 * long it runs. `work`: the work items it is for, with where each opens. `stages`: the list has a column for their stage.
 * `opens`: it has one for the button that opens a chat (`chatsOpen`); `refused` says why one could not be opened.
 */
const props = defineProps<{
  row: TreeRow;
  bare?: boolean;
  waits?: boolean;
  work?: { item: WorkItem; href: string }[];
  stages?: boolean;
  opens?: boolean;
}>();
const emit = defineEmits<{ refused: [why: string | null] }>();
const s = computed(() => props.row.session);
const waited = computed(() => (props.waits ? waitingFor(s.value, store.now) : null));

const work = computed(() => props.work ?? []);
/** So many of several items fit under a name; the line's tooltip has them all. */
const LINKS = 3;
/** The one item it is for, which its line opens. */
const only = computed(() => (work.value.length === 1 ? work.value[0]! : null));
/** Its name says the item's number already. */
const numbered = computed(() => !!only.value && sessionName(s.value).split(/\D+/).includes(String(only.value.item.id)));

// Once its item is known the name turns from a button into a link, and back: the focus goes with it.
const line = useTemplateRef<HTMLElement>('line');
const nameElement = () => line.value?.querySelector<HTMLElement>('[data-session-name]');
watch(
  () => !!only.value,
  async () => {
    if (!line.value || nameElement() !== document.activeElement) return;
    await nextTick();
    nameElement()?.focus();
  },
);

/** Drawn faded: a parent shown only for the sessions under it, or a session that has ended or is not known. */
const dim = computed(() => props.row.faded || isQuiet(s.value));
const tone = computed(() =>
  dim.value ? 'text-tertiary' : s.value.state === 'waiting' ? 'font-medium text-text' : 'text-secondary',
);
const label = computed(() => accountLabel(store.state, s.value.accountId));
const signedIn = computed(() => (s.value.signedInAs ? `Signed in as ${s.value.signedInAs}` : null));
/** The whole of the line, for screen readers. */
const whole = computed(() =>
  [
    sessionName(s.value),
    ...work.value.map((w) => itemLine(w.item)),
    s.value.project && `In ${s.value.project}`,
    s.value.doing,
    signedIn.value ?? `On ${label.value}`,
    `ID ${s.value.id.slice(-8)}`,
  ]
    .filter(Boolean)
    .join('\n'),
);

/** What the columns cut short, for its tooltip. */
function card() {
  const seen = (what: string) => inFull(line.value?.querySelector(what));
  return chatTip(
    s.value,
    work.value.map((w) => w.item),
    { label: label.value, signedIn: signedIn.value },
    {
      name: inFull(nameElement()),
      item: seen('[data-item-title]'),
      doing: seen('[data-doing]'),
      account: seen('[data-account]'),
    },
  );
}

async function open(): Promise<void> {
  emit('refused', await act(() => api.openSession(s.value.id)));
}
</script>

<template>
  <li
    ref="line"
    :class="[
      'group relative grid items-center gap-x-4 text-13',
      props.stages ? 'grid-cols-now-stages' : 'grid-cols-now',
      props.opens && 'now-opens',
      work.length ? 'now-two-lines' : 'min-h-11',
      // Not under the button's own pointer: it opens something else than the line does.
      only &&
        '[&:not(:has([data-open-chat]:hover))]:hov:bg-row-hover [&:not(:has([data-open-chat]:hover))]:press:bg-row-press',
      !props.bare && 'px-4',
      dim && 'icons-faded',
    ]"
    :data-now-row="s.id"
  >
    <span class="now-tree flex min-w-0 items-center self-stretch">
      <SessionTreeLines :depth="props.row.depth" :rails="props.row.rails" :last="props.row.last" />
      <span class="now-first flex min-w-0 items-center gap-2.5">
        <MessageSquare
          v-if="props.row.depth === 0"
          class="mt-0.5 size-4 shrink-0 self-start text-icon"
          aria-hidden="true"
        />
        <span class="flex min-w-0 flex-col">
          <span class="flex min-w-0 items-center gap-2.5">
            <!-- The item can arrive later, and the button then becomes a link: a new tooltip for a new element. -->
            <WTooltip :key="only ? 'link' : 'name'" :text="whole" :card="card" as-child>
              <component
                :is="only ? 'a' : 'button'"
                :type="only ? undefined : 'button'"
                :href="only?.href"
                :class="[
                  '-my-1 block min-w-6 shrink truncate rounded-sm py-1 text-left font-medium focus-visible:outline-2 focus-visible:outline-indicator',
                  only
                    ? 'after:absolute after:inset-0 focus-visible:outline-none focus-visible:after:outline-2 focus-visible:after:-outline-offset-2 focus-visible:after:outline-indicator'
                    : 'cursor-default focus-visible:outline-offset-2',
                  dim && 'text-tertiary',
                ]"
                data-session-name
              >
                {{ sessionName(s)
                }}<span v-if="props.row.parent" class="sr-only">. Started by {{ sessionName(props.row.parent) }}</span
                ><span v-if="props.row.faded" class="sr-only">. Shown only for the sessions under it</span
                ><span v-if="only" class="sr-only">. Opens {{ itemLine(only.item) }}</span>
              </component>
            </WTooltip>
            <span v-if="s.project && props.row.depth === 0" class="now-project truncate text-tertiary">{{
              s.project
            }}</span>
          </span>
          <!-- The link above says it to screen readers. -->
          <span
            v-if="only"
            aria-hidden="true"
            :class="['flex h-5 min-w-0 items-center gap-1.5 text-12', dim ? 'text-tertiary' : 'text-secondary']"
            :data-session-item="only.item.id"
          >
            <KindMark :kind="only.item.kind" />
            <span v-if="!numbered" class="shrink-0 tabular-nums">{{ only.item.id }}</span>
            <span class="truncate" data-item-title>{{ only.item.title }}</span>
          </span>
          <span
            v-else-if="work.length"
            :class="['flex min-w-0 items-center gap-3 text-12', dim ? 'text-tertiary' : 'text-secondary']"
          >
            <WTooltip
              v-for="w in work.slice(0, LINKS)"
              :key="w.item.id"
              :text="itemLine(w.item)"
              :card="() => nameTip(w.item)"
              as-child
            >
              <a
                :href="w.href"
                class="-my-0.5 inline-flex h-6 shrink-0 items-center gap-1.5 rounded-sm tabular-nums hov:text-text hov:underline press:text-text focus-visible:outline-2 focus-visible:outline-indicator"
                :data-session-item="w.item.id"
              >
                <KindMark :kind="w.item.kind" :name="w.item.typeName" />{{ w.item.id
                }}<span class="sr-only">, {{ w.item.state }}: {{ w.item.title }}</span>
              </a>
            </WTooltip>
            <span v-if="work.length > LINKS">+{{ work.length - LINKS }}</span>
          </span>
        </span>
      </span>
    </span>

    <span class="now-doing flex min-w-0 items-center gap-2">
      <!-- The state stands before what is done, so a glance down the column says it all. -->
      <span
        role="img"
        :aria-label="STATE_LABEL[shownState(s)]"
        :title="STATE_LABEL[shownState(s)]"
        class="inline-flex shrink-0"
        ><StateIcon :state="shownState(s)"
      /></span>
      <span :class="['truncate', tone]" data-doing>{{ s.doing }}</span>
      <SubagentsBadge v-if="s.subagents.length" class="relative shrink-0" :session="s" />
    </span>

    <!-- Out of the pointer's way: the line's link lies under it. -->
    <span v-if="props.stages" class="now-first pointer-events-none min-w-0">
      <StagePill v-if="only && !dim" short :stage="only.item.stage" :state="only.item.state" />
    </span>

    <span class="now-first flex min-w-0 items-center gap-2 text-secondary">
      <AccountIcon :account="s" />
      <span
        :class="['now-account truncate', signedIn && !dim && 'font-medium text-attn']"
        :title="signedIn ?? undefined"
        data-account
        >{{ signedIn ?? label }}</span
      >
    </span>

    <span
      :class="[
        'now-first text-right whitespace-nowrap tabular-nums',
        waited !== null && !dim ? 'font-medium text-text' : 'text-tertiary',
      ]"
      :title="waited === null ? 'Running for' : 'Waiting for you for'"
      data-how-long
      >{{ waited ?? runningFor(s, store.now) }}</span
    >

    <span v-if="props.opens && s.inApp" class="now-open relative flex">
      <WIconButton
        size="row"
        :icon="ExternalLink"
        :label="`Open chat ${sessionName(s)}`"
        tip="Open chat"
        data-open-chat
        @click="open"
      />
    </span>
  </li>
</template>
