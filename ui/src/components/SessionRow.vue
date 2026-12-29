<script setup lang="ts">
// A session on one line: its name and project, what it does, on which account and for how long. In a narrow list what it
// does goes under the name and the account is its mark alone. One started by another stands under it, on thin lines. The
// list around it is the caller's, in a `now-list`.
import { MessageSquare } from '@lucide/vue';
import { computed } from 'vue';
import {
  isQuiet,
  runningFor,
  sessionName,
  shownState,
  STATE_LABEL,
  subagentsLabel,
  waitingFor,
  type TreeRow,
} from '../sessions';
import { accountLabel, store } from '../store';
import AccountIcon from './AccountIcon.vue';
import SessionTreeLines from './SessionTreeLines.vue';
import StateIcon from './StateIcon.vue';
import SubagentsBadge from './SubagentsBadge.vue';
import WTooltip from './WTooltip.vue';

/**
 * `bare`: without the inset of a card's rows. `waits`: while it waits for the user, for how long it has, in place of how
 * long it runs.
 */
const props = defineProps<{ row: TreeRow; bare?: boolean; waits?: boolean }>();
const s = computed(() => props.row.session);
const waited = computed(() => (props.waits ? waitingFor(s.value, store.now) : null));

/** Drawn faded: a parent shown only for the sessions under it, or a session that has ended or is not known. */
const dim = computed(() => props.row.faded || isQuiet(s.value));
const tone = computed(() =>
  dim.value ? 'text-tertiary' : s.value.state === 'waiting' ? 'font-medium text-text' : 'text-secondary',
);
const label = computed(() => accountLabel(store.state, s.value.accountId));
const signedIn = computed(() => (s.value.signedInAs ? `Signed in as ${s.value.signedInAs}` : null));
/** The whole of the line, for its tooltip: the columns may cut its texts short. */
const whole = computed(() =>
  [
    sessionName(s.value),
    s.value.project && `In ${s.value.project}`,
    s.value.doing,
    signedIn.value ?? `On ${label.value}`,
    `ID ${s.value.id.slice(-8)}`,
  ]
    .filter(Boolean)
    .join('\n'),
);
</script>

<template>
  <li
    :class="[
      'group relative grid min-h-11 grid-cols-now items-center gap-x-4 text-13',
      !props.bare && 'px-4',
      dim && 'icons-faded',
    ]"
    :data-now-row="s.id"
  >
    <span class="now-tree flex min-w-0 items-center self-stretch">
      <SessionTreeLines :depth="props.row.depth" :rails="props.row.rails" :last="props.row.last" />
      <span class="now-first flex min-w-0 items-center gap-2.5">
        <MessageSquare v-if="props.row.depth === 0" class="size-4 shrink-0 text-icon" aria-hidden="true" />
        <WTooltip :text="whole" as-child>
          <button
            type="button"
            :class="[
              '-my-1 block min-w-6 shrink cursor-default truncate rounded-sm py-1 text-left font-medium focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator',
              dim && 'text-tertiary',
            ]"
            data-session-name
          >
            {{ sessionName(s)
            }}<span v-if="props.row.parent" class="sr-only">. Started by {{ sessionName(props.row.parent) }}</span
            ><span v-if="props.row.faded" class="sr-only">. Shown only for the sessions under it</span>
          </button>
        </WTooltip>
        <span v-if="s.project && props.row.depth === 0" class="now-project truncate text-tertiary">{{
          s.project
        }}</span>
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
      <SubagentsBadge
        v-if="s.subagents.length"
        class="relative shrink-0"
        :label="subagentsLabel(s)"
        :count="s.subagents.length"
      />
    </span>

    <span class="now-first flex min-w-0 items-center gap-2 text-secondary">
      <AccountIcon :account="s" />
      <span
        :class="['now-account truncate', signedIn && !dim && 'font-medium text-attn']"
        :title="signedIn ?? undefined"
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
  </li>
</template>
