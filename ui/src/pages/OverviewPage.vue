<script setup lang="ts">
// The Overview: the accounts in use as a list, then what goes on now (NowCard: the sessions). An account's row shows
// its limits (each bar drawn on, pale, to where the limit is heading, and main's hand-off point marked on its weekly
// one), the last 2 hours as a small chart, its sessions now and
// its extra usage while there is some; the one that gets the work now is tagged "Next in line". Clicking a row shows
// only its sessions below. Beside them (under them in a narrow window) are the user's skills, today's memory
// (MemoryCard, a link to the Memory page), then the limit resets the accounts can use, while there are any; one
// expiring within the warning days set in Settings › App in amber. The chips under their title (remembered) leave out
// accounts' resets, or all but each account's soonest, and the card says how many are hidden. Each has Use: confirmed
// in a modal, it is sent, and once used its row turns to dust and the list closes the gap (only a quick fade with
// reduced motion).
import { usePreferredReducedMotion } from '@vueuse/core';
import { Hourglass } from '@lucide/vue';
import { computed, nextTick, reactive, ref, shallowRef, useTemplateRef } from 'vue';
import { ApiError, api, type Account, type State } from '../api';
import AccountIcon from '../components/AccountIcon.vue';
import ActivitySparkline from '../components/ActivitySparkline.vue';
import NowChip from '../components/NowChip.vue';
import PageHeader from '../components/PageHeader.vue';
import ProviderMark from '../components/ProviderMark.vue';
import ToggleChip from '../components/ToggleChip.vue';
import UsageBar from '../components/UsageBar.vue';
import UseResetModal from '../components/UseResetModal.vue';
import WTag from '../components/WTag.vue';
import WTooltip from '../components/WTooltip.vue';
import { isGone, turnToDust, undoDust } from '../components/dust';
import { idleTip, weekTip, workTip } from '../tips';
import WButton from '../components/WButton.vue';
import WTable from '../components/WTable.vue';
import WTableRow from '../components/WTableRow.vue';
import WList from '../components/WList.vue';
import WListItem from '../components/WListItem.vue';
import WWidget from '../components/WWidget.vue';
import {
  IDLE_LOGIN,
  expectedSignIn,
  expiryText,
  markText,
  count,
  extraText,
  filterResets,
  limitView,
  mainTag,
  readingNote,
  resetRows,
  signedInAs,
  workGoesTo,
  type ResetRow,
} from '../format';
import { paceOf, paceText, weeksText } from '../pace';
import { go } from '../route';
import { sparkPoints, tally, type Point } from '../sessions';
import { apply, store, usedAccounts } from '../store';
import MemoryCard from './MemoryCard.vue';
import NowCard from './NowCard.vue';
import SkillsCard from './SkillsCard.vue';

const accounts = computed(() => usedAccounts(store.state));

// How many days before a reset expires its row warns: Settings › App.
const warnDays = computed(() => store.state?.settings.resetWarningDays ?? 3);
/** Every reset the state lists now, before the list's filter. */
const every = computed(() => resetRows(accounts.value, store.now, warnDays.value));
/**
 * The list's filter (remembered): accounts left out (switched-off ones' choices kept too), and only each account's
 * soonest. A choice shows at once; until every save of it has come back, the choices made here count, not the state's.
 */
interface ResetFilter {
  hidden: string[];
  soonestOnly: boolean;
}
const chosen = ref<ResetFilter | null>(null);
const resetFilter = computed<ResetFilter>(
  () =>
    chosen.value ?? {
      hidden: store.state?.settings.hiddenResetAccounts ?? [],
      soonestOnly: store.state?.settings.soonestResetOnly ?? false,
    },
);
const hiddenResets = computed(() => resetFilter.value.hidden);
const soonestOnly = computed(() => resetFilter.value.soonestOnly);
/** The resets the state lists now, after the filter. */
const live = computed(() => filterResets(every.value, hiddenResets.value, soonestOnly.value));
/** The accounts with a reset now, in the Overview's order: the filter's choices. */
const resetAccounts = computed(() => accounts.value.filter((a) => every.value.some((r) => r.account.id === a.id)));
/** How many resets the filter leaves out now. */
const hiddenCount = computed(() => every.value.length - live.value.length);
/** How many resets each account has now, before the filter: the filter's chips show it beside each account. */
const resetCounts = computed(() => {
  const counts = new Map<string, number>();
  for (const r of every.value) counts.set(r.account.id, (counts.get(r.account.id) ?? 0) + 1);
  return counts;
});
const resetsText = (n: number) => `${count(n)} ${n === 1 ? 'reset' : 'resets'}`;

/** Saves sent one after another, so the last choice is the one kept; the choices here count until they are all back. */
let saving: Promise<unknown> = Promise.resolve();
let saves = 0;

function chooseFilter(next: ResetFilter, patch: { hiddenResetAccounts?: string[]; soonestResetOnly?: boolean }): void {
  chosen.value = next;
  announceFilter();
  saves++;
  saving = saving.then(async () => {
    try {
      // Never an answer older than the state shown (a reset used meanwhile stays used).
      const state = await api.settings(patch);
      if (!store.state || state.revision >= store.state.revision) apply(state);
    } catch (e) {
      if (!(e instanceof ApiError)) store.connected = false;
    }
    if (--saves === 0) chosen.value = null;
  });
}

/** Says what the filter shows now, as focus stays on its chip. */
function announceFilter(): void {
  const shown = live.value.length;
  const left = hiddenCount.value;
  announced.value =
    shown === 0
      ? 'The filter leaves out every reset.'
      : left
        ? `${resetsText(shown)} shown, ${count(left)} hidden.`
        : `All ${resetsText(shown)} shown.`;
}

function showResetsOf(id: string, shown: boolean): void {
  const rest = hiddenResets.value.filter((x) => x !== id);
  const hidden = shown ? rest : [...rest, id];
  chooseFilter({ ...resetFilter.value, hidden }, { hiddenResetAccounts: hidden });
}

function setSoonestOnly(on: boolean): void {
  chooseFilter({ ...resetFilter.value, soonestOnly: on }, { soonestResetOnly: on });
}

/**
 * The resets as listed. While a use is sent and its row goes, the rows on screen hold still (`held`), so an update that
 * arrives meanwhile cannot take a row away under its animation; the state itself is always the newest. The filter
 * still applies to the held rows, all but those being used.
 */
const held = shallowRef<ResetRow[] | null>(null);
/** The keys of the rows being used now (sent, or turning to dust): the list holds still while there is one. */
const leaving = reactive(new Set<string>());
const resets = computed(() => {
  if (!held.value) return live.value;
  const rows = held.value;
  const kept = new Set(
    filterResets(
      rows.filter((r) => !leaving.has(r.key)),
      hiddenResets.value,
      soonestOnly.value,
    ).map((r) => r.key),
  );
  return rows.filter((r) => leaving.has(r.key) || kept.has(r.key));
});
/** How many resets the list shows: its rows, but for one being used (turning to dust). */
const shownCount = computed(() => resets.value.filter((r) => !leaving.has(r.key)).length);
/** The filter's chips: focus goes to the first when a reset is used and every one left is filtered out. */
const filterChips = useTemplateRef<HTMLElement>('filterChips');

const reduceMotion = usePreferredReducedMotion();
/** The reset the confirmation is open for. */
const using = ref<ResetRow | null>(null);
const confirming = ref(false);
/** Said to assistive technology once a reset is used. */
const announced = ref('');
const resetList = useTemplateRef<{ $el: HTMLElement }>('resetList');
/** The Overview's heading: where focus goes after a use when no Use button stays. */
const heading = ref<HTMLElement | null>(null);
/** The Limit resets heading: focus waits here while the last usable reset's row goes, so the list stays in view. */
const resetsWidget = useTemplateRef<InstanceType<typeof WWidget>>('resetsWidget');
const resetsHeading = computed(() => resetsWidget.value?.heading ?? null);
/** The reset just used, while its confirmation closes: focus then goes to a Use button that stays. */
let usedKey: string | null = null;

function askToUse(r: ResetRow): void {
  using.value = r;
  confirming.value = true;
}

/** A row of the list on screen, by its key. */
function rowOf(key: string): HTMLElement | null {
  return (
    [...(resetList.value?.$el.querySelectorAll<HTMLElement>('[data-reset-key]') ?? [])].find(
      (e) => e.dataset.resetKey === key,
    ) ?? null
  );
}

/**
 * The Use button nearest the row `key` in `rows` (the rows after it first, then those before it, closest first) whose
 * reset stays on the list, is not being used, and whose row is not gone (turning to dust, or collapsed until the list is
 * released); with `self`, the row's own first.
 */
function nearestUse(key: string, rows: ResetRow[], self: boolean): HTMLElement | null {
  const stays = new Set(live.value.filter((r) => r.id).map((r) => r.key));
  const at = rows.findIndex((x) => x.key === key);
  const order = at < 0 ? rows : [...(self ? [rows[at]!] : []), ...rows.slice(at + 1), ...rows.slice(0, at).reverse()];
  for (const x of order) {
    if (!stays.has(x.key) || leaving.has(x.key)) continue;
    const row = rowOf(x.key);
    if (!row || isGone(row)) continue;
    const button = row.querySelector<HTMLElement>('[data-use-reset]');
    if (button) return button;
  }
  return null;
}

/** Where the confirmation gives focus as it closes: after a use, a Use button that stays, else the Overview's heading. */
function returnTo(): HTMLElement | null {
  const key = usedKey;
  usedKey = null;
  return key === null ? null : (nearestUse(key, resets.value, false) ?? resetsHeading.value ?? heading.value);
}

/**
 * One row no longer being used. Once none is, the list shows the state as it is, and every gone row it kept (another of
 * the same grant's resets now shows in it) is back as it was; resolves once the list is drawn again.
 */
async function letGo(key: string): Promise<void> {
  leaving.delete(key);
  if (leaving.size > 0) return;
  held.value = null;
  await nextTick();
  // A row a newer use is already sending stays as it is.
  for (const e of resetList.value?.$el.querySelectorAll<HTMLElement>('[data-reset-key]') ?? []) {
    if (!leaving.has(e.dataset.resetKey ?? '')) undoDust(e);
  }
}

/** Sends the use of the reset the confirmation is open for; on success its row goes. Answers the error, or null. */
async function sendUse(): Promise<string | null> {
  const r = using.value;
  if (!r?.id || leaving.has(r.key)) return null;
  // Every row, the filter's left-out ones too: the filter then still applies to them all while this one goes.
  held.value ??= every.value;
  leaving.add(r.key);
  let next: State;
  try {
    next = await api.useReset(r.account.id, r.id);
  } catch (e) {
    void letGo(r.key);
    if (e instanceof ApiError) return e.message;
    store.connected = false;
    return 'Warden could not be reached.';
  }
  // The answer at once, unless a newer state already came: only the rows on screen wait for the animation.
  if (!store.state || next.revision >= store.state.revision) apply(next);
  announced.value = `${r.title} used on ${r.account.label}.`;
  usedKey = r.key;
  void leave(r);
  return null;
}

/**
 * The used reset's row turns to dust and the gap closes, then, once no other use is under way, the list shows the state
 * as it is. Focus, already on a Use button that stays (or the heading), moves only if it was left on the heading or
 * lost: to the nearest Use button now, else the first in the list as it is now (one the filter shows only now, say the
 * account's next reset), else the filter's first chip while it leaves out every reset left, else the Overview's heading.
 */
async function leave(r: ResetRow): Promise<void> {
  const rows = resets.value;
  const row = rowOf(r.key);
  if (row) await turnToDust(row, reduceMotion.value === 'reduce');
  await letGo(r.key);
  // Another use is under way (or began meanwhile): the last to finish releases the list and places focus.
  if (held.value) return;
  const focused = document.activeElement;
  if (focused && focused !== document.body && focused !== heading.value && focused !== resetsHeading.value) return;
  const filterEl =
    every.value.length > 0 && resets.value.length === 0 ? (filterChips.value?.querySelector('button') ?? null) : null;
  (nearestUse(r.key, rows, true) ?? nearestUse(r.key, resets.value, false) ?? filterEl ?? heading.value)?.focus();
}

/** The row of the limit reset Warden suggests using (the first of its grant's), if any. */
const suggestedKey = computed(() => {
  const s = store.state?.delegation.suggestedReset;
  return s ? `${s.accountId}:${s.resetId}:0` : null;
});

/** The account that gets the work now, and why (as the top strip says it). */
const nextId = computed(() => {
  const d = store.state?.delegation;
  if (!d) return null;
  return d.mainWorksItself ? 'main' : (d.delegated?.accountId ?? null);
});
const workReason = computed(() => (store.state ? (workGoesTo(store.state, store.now)?.tooltip ?? '') : ''));
const workCard = () => store.state && workTip(store.state, store.now, false);

/** What main's mark says: up to where it takes work, what it keeps and why. */
function markLabel(a: Account, at: number): string {
  const d = store.state?.delegation;
  return d ? markText(d.reserve, at, a.label, store.now) : '';
}

/** Main's hand-off point on its weekly bar, while it is below 100%. */
function mark(a: Account): number | undefined {
  const at = store.state?.delegation.handOffAt;
  return a.id === 'main' && at !== undefined && at < 100 ? at : undefined;
}

/** Accounts whose cards are pressed to filter the sessions; with none, all show. */
const checked = ref<string[]>([]);
const filter = computed(() => checked.value.filter((id) => accounts.value.some((a) => a.id === id)));

function toggle(id: string): void {
  checked.value = checked.value.includes(id) ? checked.value.filter((x) => x !== id) : [...checked.value, id];
}

const byId = computed(
  () =>
    new Map([...(store.state?.main ? [store.state.main] : []), ...(store.state?.accounts ?? [])].map((a) => [a.id, a])),
);

/** Sessions of accounts in use, before the filter. */
const allSessions = computed(() => {
  const used = new Set(accounts.value.map((a) => a.id));
  return (store.state?.sessions ?? []).filter((s) => used.has(s.accountId));
});

const points = computed(() => {
  const map = new Map<string, Point[]>();
  for (const a of accounts.value) {
    const bins = store.state?.activity.find((x) => x.accountId === a.id)?.bins ?? [];
    map.set(a.id, sparkPoints(bins, store.now));
  }
  return map;
});
/** One scale for all accounts. */
const most = computed(() => Math.max(1, ...[...points.value.values()].flat().map((p) => p.working)));

const cards = computed(() =>
  accounts.value.map((a) => {
    const u = a.usage;
    const five = u?.fiveHour ? limitView(u.fiveHour, store.now) : null;
    const week = u?.weekly ? limitView(u.weekly, store.now) : null;
    const note = readingNote(a, store.state?.settings.usageIntervalMin ?? 5, store.now);
    const idle = note?.idle ? `${note.age}. ${IDLE_LOGIN}` : null;
    const weeks = weeksText(a.earlierWeeks);
    const visibleNote = note?.idle ? null : note;
    const inlineAge = five || visibleNote?.problem ? null : visibleNote?.age;
    const handOff = mark(a);
    // Without a login of its own to read with, the last reading is an old one and says nothing about the pace now.
    const unread = ['loginExpired', 'signedOut', 'identityChanged'].includes(a.usageError?.kind ?? '');
    const pace = {
      five: unread ? null : paceOf(u?.fiveHour, 'five', store.now),
      week: unread ? null : paceOf(u?.weekly, 'week', store.now),
    };
    const weekSays = [
      pace.week && paceText(pace.week, 'week', store.now),
      weeks,
      handOff !== undefined && markLabel(a, handOff),
    ].filter(Boolean);
    return {
      a,
      row: {
        five: {
          name: '5-hour',
          value: five,
          pace: pace.five?.end,
          tip: idle ?? (pace.five && paceText(pace.five, 'five', store.now)),
          card: idle ? () => idleTip(note?.age ?? '') : undefined,
          label: idle ? 'Idle login' : undefined,
          handOff: undefined,
          hoverOnly: false,
        },
        week: {
          name: 'Week',
          value: week,
          pace: pace.week?.end,
          tip: idle
            ? [idle, weeks].filter(Boolean).join(' ')
            : weekSays.length
              ? `${a.label}'s week. ${weekSays.join(' ')}`
              : null,
          card: idle
            ? () => idleTip(note?.age ?? '', a.earlierWeeks)
            : () => week && weekTip(a, week, pace.week, handOff, store.now),
          label: idle ? (weeks ? 'Idle login and earlier weeks' : 'Idle login') : undefined,
          handOff,
          // The 5-hour bar has said it all, but for the earlier weeks.
          hoverOnly: !!idle && !!five && !weeks,
        },
        noFive: !!u && !u.fiveHour,
        extra: extraText(a.provider, u),
        idle: !!idle,
        inlineAge,
        noteBelow: inlineAge ? null : visibleNote,
        noteText: idle ?? (note ? `${[note.problem, note.age].filter(Boolean).join('. ')}.` : null),
        signedIn: signedInAs(a, store.state?.accounts ?? []),
        // Sessions signed in as someone else are shown, but count for no account.
        now: tally(allSessions.value.filter((s) => s.accountId === a.id && !s.signedInAs)),
      },
    };
  }),
);

/** The small text of an account's row: a shade darker on a chosen row, so it stays readable on its tint. */
const faint = (id: string) => (filter.value.includes(id) ? 'text-secondary' : 'text-tertiary');
/** Extra usage has a column only while some account has spent some. */
const showExtra = computed(() => cards.value.some((c) => c.row.extra));
</script>

<template>
  <div class="flex flex-col">
    <PageHeader>
      <h1
        ref="heading"
        tabindex="-1"
        class="rounded-xs text-20 font-semibold outline-none focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-indicator"
      >
        Overview
      </h1>
    </PageHeader>

    <p v-if="!store.state && !store.connected" class="text-14 text-secondary">
      Warden's core is not running. Start it, and this page fills in by itself.
    </p>

    <div v-else-if="store.state" class="flex flex-wrap items-start gap-4">
      <div class="flex min-w-0 grow-999 basis-233 flex-col gap-4">
        <WWidget title="Accounts" heading-id="accounts-heading">
          <div v-if="accounts.length === 0" class="flex flex-col items-start gap-3 px-4 pb-4">
            <p class="text-14 text-secondary">No accounts yet.</p>
            <WButton variant="primary" @click="go('settings/accounts/add')">Add account</WButton>
          </div>
          <WTable
            v-else
            bare
            on="panel"
            aria-labelledby="accounts-heading"
            :cols="`${showExtra ? 'grid-cols-accounts-extra' : 'grid-cols-accounts'} gap-x-6`"
            class="min-w-accounts"
          >
            <template #head>
              <span role="columnheader">Account</span>
              <span role="columnheader">5-hour limit</span>
              <span role="columnheader">Weekly limit</span>
              <span v-if="showExtra" role="columnheader">Extra usage</span>
              <span role="columnheader">Last 2 hours</span>
              <span role="columnheader">Now</span>
            </template>
            <!-- The whole row is the filter: a real button under its content for the keyboard and screen readers, and the
                 pointer's clicks from anywhere on it. -->
            <WTableRow
              v-for="{ a, row } in cards"
              :key="a.id"
              :class="[
                'group relative min-h-16 cursor-pointer py-2.5',
                filter.includes(a.id)
                  ? 'bg-chip-off hov:bg-press press:bg-press'
                  : 'hov:bg-row-hover press:bg-row-press',
              ]"
              data-account-card
              @click="toggle(a.id)"
            >
              <div role="cell" class="flex min-w-0 items-center gap-3">
                <button
                  type="button"
                  :aria-pressed="filter.includes(a.id)"
                  :aria-label="`Show only the sessions of ${a.label}`"
                  class="absolute inset-0 cursor-pointer focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-indicator"
                  @click.stop="toggle(a.id)"
                ></button>
                <AccountIcon :account="a" size="lg" class="relative" />
                <span class="relative flex min-w-0 flex-col items-start">
                  <!-- The tags go under a name that leaves them no room, and long texts wrap: nothing here is cut short. -->
                  <span class="flex max-w-full flex-wrap items-center gap-x-2">
                    <span class="min-w-0 text-14 font-semibold wrap-anywhere">{{ a.label }}</span>
                    <WTag v-if="mainTag(a)">{{ mainTag(a) }}</WTag>
                    <WTooltip
                      v-if="a.id === nextId"
                      :text="workReason"
                      :card="workCard"
                      class="-my-0.5 inline-flex h-6 items-center rounded-md"
                      data-next-in-line
                      @click="$event.detail === 0 && $event.stopPropagation()"
                      ><WTag look="accent" class="cursor-pointer">Next in line</WTag></WTooltip
                    >
                  </span>
                  <!-- A changed sign-in takes the email line's place; the expected email is in its tooltip. -->
                  <WTooltip
                    v-if="row.signedIn"
                    :text="expectedSignIn(a)"
                    class="max-w-full min-w-0 text-left text-12 font-medium wrap-anywhere text-attn"
                    @click.stop
                    >{{ row.signedIn }}</WTooltip
                  >
                  <span v-else-if="a.identity" :class="['max-w-full text-12 wrap-anywhere', faint(a.id)]">{{
                    a.identity.email
                  }}</span>
                </span>
              </div>

              <div
                v-for="({ name, value: limit, pace, tip, card, label, handOff, hoverOnly }, k) in [row.five, row.week]"
                :key="name"
                role="cell"
                class="relative flex min-w-0 flex-col justify-center gap-1"
                :data-limit="k === 0 ? 'five' : 'week'"
              >
                <span v-if="k === 0 && row.noteText" class="sr-only">{{ row.noteText }}</span>
                <template v-if="limit">
                  <span class="flex flex-wrap items-baseline justify-between gap-x-2">
                    <span
                      :class="['text-14 font-semibold tabular-nums', row.idle && 'text-secondary']"
                      :aria-label="limit.used"
                      role="img"
                      data-used
                      >{{ limit.percent }}%</span
                    >
                    <span :class="['text-12 first-letter:uppercase', faint(a.id)]">{{ limit.reset }}</span>
                  </span>
                  <!-- The row handles pointer clicks. Its own button handles the filter from the keyboard. What the bar
                       says opens under it: the figures over it stay in sight. -->
                  <WTooltip v-if="tip" :text="tip" :card="card" side="bottom" as-child>
                    <component
                      :is="hoverOnly ? 'span' : 'button'"
                      :type="hoverOnly ? undefined : 'button'"
                      :aria-hidden="hoverOnly || undefined"
                      :aria-label="hoverOnly ? undefined : (label ?? tip)"
                      class="-my-2 flex h-6 w-full cursor-pointer items-center"
                      :class="
                        !hoverOnly &&
                        'rounded-sm focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-indicator'
                      "
                      :data-hand-off-mark="handOff !== undefined ? '' : undefined"
                      @click="$event.detail === 0 && $event.stopPropagation()"
                    >
                      <UsageBar
                        class="flex-auto"
                        :percent="limit.percent"
                        :level="row.idle ? 'idle' : limit.level"
                        :mark="handOff"
                        :pace="pace"
                      />
                    </component>
                  </WTooltip>
                  <UsageBar v-else :percent="limit.percent" :level="limit.level" />
                </template>
                <template v-else>
                  <span class="text-13 text-secondary">
                    {{ k === 0 && row.noFive ? 'No 5-hour limit' : 'Not read yet' }}
                  </span>
                  <span v-if="k === 0 && row.inlineAge" aria-hidden="true" :class="['text-12', faint(a.id)]">
                    {{ row.inlineAge }}
                  </span>
                </template>
              </div>

              <span v-if="showExtra" role="cell" class="relative text-13 text-secondary tabular-nums" data-extra>{{
                row.extra
              }}</span>
              <div role="cell" class="relative min-w-0 text-icon">
                <ActivitySparkline :points="points.get(a.id) ?? []" :most="most" :name="a.label" />
              </div>
              <div role="cell" class="relative"><NowChip :tally="row.now" /></div>

              <!-- Amber problems and notes on a 5-hour bar go under both limits. Assistive technology hears the note with
                   the 5-hour limit regardless of where it appears. -->
              <p
                v-if="row.noteBelow"
                aria-hidden="true"
                class="relative col-span-2 col-start-2 mt-1.5 flex min-w-0 flex-wrap gap-x-2 text-12"
                data-note
              >
                <span v-if="row.noteBelow.problem" class="font-medium text-attn">{{ row.noteBelow.problem }}</span>
                <span v-if="row.noteBelow.age" :class="['', faint(a.id)]">{{ row.noteBelow.age }}</span>
              </p>
            </WTableRow>
          </WTable>
        </WWidget>

        <NowCard
          v-if="accounts.length"
          :sessions="allSessions"
          :accounts="byId"
          :chosen="filter"
          @drop="toggle"
          @clear="checked = []"
        />
      </div>

      <!-- The right column (under the rest in a narrow window): today's memory, then the limit resets while there are any. -->
      <div class="flex min-w-0 grow basis-84 flex-col gap-4">
        <SkillsCard />
        <MemoryCard />
        <WWidget
          v-if="resets.length || every.length"
          ref="resetsWidget"
          title="Limit resets"
          heading-id="resets-heading"
          focusable-heading
        >
          <template #title-after>
            <span class="ml-1 font-normal text-tertiary tabular-nums" data-resets-shown>{{ count(shownCount) }}</span>
          </template>
          <template #header>
            <span v-if="hiddenCount" class="ml-auto text-12 text-tertiary tabular-nums" data-resets-hidden
              >{{ count(hiddenCount) }} hidden</span
            >
          </template>
          <!-- The filter: which accounts' resets show, and only each one's soonest; remembered. -->
          <template v-if="every.length" #subheader>
            <div
              ref="filterChips"
              role="group"
              aria-label="Filter limit resets"
              class="flex flex-wrap gap-1.5"
              data-reset-filter
            >
              <ToggleChip
                v-for="a in resetAccounts"
                :key="a.id"
                look="filter"
                :pressed="!hiddenResets.includes(a.id)"
                @click="showResetsOf(a.id, hiddenResets.includes(a.id))"
              >
                <template #mark
                  ><ProviderMark :provider="a.provider" size="xs" :muted="hiddenResets.includes(a.id)"
                /></template>
                {{ a.label }}
                <template #end>
                  <span aria-hidden="true" class="tabular-nums" data-reset-count>{{
                    count(resetCounts.get(a.id) ?? 0)
                  }}</span>
                  <span class="sr-only">, {{ resetsText(resetCounts.get(a.id) ?? 0) }}</span>
                </template>
              </ToggleChip>
              <ToggleChip look="filter" :pressed="soonestOnly" @click="setSoonestOnly(!soonestOnly)"
                >Soonest only</ToggleChip
              >
            </div>
          </template>
          <WList ref="resetList" bare>
            <WListItem v-if="!resets.length" class="text-14 text-tertiary" data-resets-all-hidden>
              The filter leaves out every reset.
            </WListItem>
            <WListItem v-for="r in resets" :key="r.key" :data-reset-key="r.key">
              <AccountIcon :account="r.account" size="lg" />
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="truncate font-semibold">{{ r.account.label }}</span>
                <span class="flex flex-wrap items-center gap-x-1.5 gap-y-0.5">
                  <span class="text-12 text-secondary">{{ r.title }}</span>
                  <WTag v-if="r.key === suggestedKey" data-suggested>Warden's suggestion</WTag>
                </span>
                <span v-if="r.soon" class="flex items-center gap-1 text-12 font-medium text-attn" data-expires-soon>
                  <Hourglass aria-hidden="true" class="size-3.5 shrink-0 text-attn-icon" />
                  {{ expiryText(r.expiresAt, store.now, warnDays) }}
                </span>
                <span v-else class="text-12 text-tertiary">{{ expiryText(r.expiresAt, store.now, warnDays) }}</span>
              </span>
              <WButton
                v-if="r.id"
                size="sm"
                data-use-reset
                :aria-label="`Use ${r.title} on ${r.account.label}`"
                @click="askToUse(r)"
                >Use</WButton
              >
            </WListItem>
          </WList>
        </WWidget>
      </div>
      <p role="status" class="sr-only">{{ announced }}</p>
    </div>
    <UseResetModal v-model:open="confirming" :reset="using" :send="sendUse" :return-to="returnTo" />
  </div>
</template>
