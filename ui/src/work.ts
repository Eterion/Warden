// What the DevOps page says about the work items, worked out from `GET /api/devops`, and about the open one. Pure
// functions, so they are unit tested; the page only draws them.

import type {
  OpenedItem,
  Provider,
  Session,
  WorkEvent,
  WorkItem,
  WorkKind,
  WorkPull,
  WorkStage,
  WorkStep,
  WorkWho,
} from './api';
import { dayText, resetTime } from './format';
import type { WorkTab } from './route';
import { sessionName, shownState, waitsSince } from './sessions';

const MINUTE = 60_000;
const DAY = 24 * 60 * MINUTE;

// ---- The lists ----

/** Untouched for this long, an item under way has gone quiet. */
const QUIET_DAYS = 30;

/** Which of the page's lists an item is in. Only one under way goes quiet: a backlog and a release are left alone. */
export function tabOf(item: WorkItem, now: number): WorkTab {
  if (item.stage === 'notStarted') return 'not-started';
  if (item.stage === 'release') return 'release';
  return item.changedAt !== null && now - item.changedAt >= QUIET_DAYS * DAY ? 'quiet' : 'active';
}

/** Under way and waiting for a release: the user's own first, then the longest wait. The others: changed last first. */
export function sorted(items: WorkItem[], tab: WorkTab): WorkItem[] {
  if (tab === 'not-started' || tab === 'quiet')
    return [...items].sort((a, b) => (b.changedAt ?? 0) - (a.changedAt ?? 0));
  return [...items].sort((a, b) => Number(b.mine) - Number(a.mine) || (a.since ?? 0) - (b.since ?? 0));
}

/** What a search looks in: an item's number, title, type, state and who has it. */
export const saidOf = (item: WorkItem, has: Holder): (string | number)[] => [
  item.id,
  item.title,
  item.typeName,
  item.state,
  whoName(item),
  has.name,
];

/** Whether every word of the search is somewhere in what is said. */
export function matches(query: string, said: (string | number | null)[]): boolean {
  const all = said.join(' ').toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((word) => all.includes(word));
}

// ---- Who has it ----

/** Who an item waits on now: the user while a chat of it waits, Claude or Codex while one works, else who DevOps says. */
export interface Holder {
  name: string;
  you: boolean;
  /** Whose chat works on it. */
  works: Provider | null;
  /** The chat that waits or works. */
  chat: Session | null;
  /** Since when the user is waited for. */
  waits: number | null;
}

/** `chats`: those for this item. The chat that has waited longest counts, else the one working longest. */
export function holderOf(item: Pick<WorkItem, 'mine' | 'assignee'>, chats: Session[]): Holder {
  const longest = (since: (s: Session) => number | null) =>
    chats
      .flatMap((chat) => ({ chat, at: since(chat) }))
      .filter((c): c is { chat: Session; at: number } => c.at !== null)
      .sort((a, b) => a.at - b.at)[0];
  const waiting = longest(waitsSince);
  if (waiting) return { name: 'You', you: true, works: null, chat: waiting.chat, waits: waiting.at };
  const working = longest((s) => (shownState(s) === 'working' ? s.startedAt : null))?.chat;
  if (working) {
    const name = working.provider === 'claude' ? 'Claude' : 'Codex';
    return { name, you: false, works: working.provider, chat: working, waits: null };
  }
  return { name: whoName(item), you: item.mine, works: null, chat: null, waits: null };
}

/** What the chat has to do with it: "“Split the bill” asks to run a command." */
export function holds(has: Holder): string {
  if (!has.chat) return '';
  const name = `“${sessionName(has.chat)}”`;
  return has.waits === null
    ? `Works on it in ${name}.`
    : `${name} ${has.chat.doing.replace(/^./, (c) => c.toLowerCase())}.`;
}

/** How many of the DevOps page's items need the user: those with a chat that waits. */
export const needYou = (sessions: Session[]): number =>
  new Set(sessions.filter((s) => shownState(s) === 'waiting').flatMap((s) => s.workItems)).size;

// ---- Groups ----

export type GroupBy = 'stage' | 'kind' | 'who';

export const whoName = (item: Pick<WorkItem, 'mine' | 'assignee'>): string =>
  item.mine ? 'You' : (item.assignee ?? 'No one');

const STAGES: [WorkStage, string][] = [
  ['plan', 'Plan'],
  ['build', 'Build'],
  ['test', 'Test'],
];
const KINDS: [WorkKind, string][] = [
  ['bug', 'Bugs'],
  ['feature', 'Features'],
  ['story', 'Stories'],
  ['task', 'Tasks'],
  ['other', 'Other'],
];

/** The key of the group of what needs the user. */
export const NEEDS = 'needs-you';

export interface WorkGroup {
  key: string;
  name: string;
  items: WorkItem[];
}

/**
 * The items under way in groups, none empty. What needs the user comes first, whatever the groups: the longest wait at
 * the top. By who, the user is next, then Claude and Codex, and no one is last.
 */
export function groupsOf(items: WorkItem[], by: GroupBy, has: (i: WorkItem) => Holder): WorkGroup[] {
  const waits = (i: WorkItem) => has(i).waits;
  const needs = items.filter((i) => waits(i) !== null).sort((a, b) => waits(a)! - waits(b)!);
  const list = sorted(
    items.filter((i) => waits(i) === null),
    'active',
  );
  const group = (key: string, name: string, of: (i: WorkItem) => boolean) => ({ key, name, items: list.filter(of) });
  const groups = {
    stage: () => STAGES.map(([key, name]) => group(key, name, (i) => i.stage === key)),
    kind: () => KINDS.map(([key, name]) => group(key, name, (i) => i.kind === key)),
    who: () => {
      const idle = (i: WorkItem) => !has(i).works;
      const others = list.filter((i) => idle(i) && !i.mine).flatMap((i) => i.assignee ?? []);
      const names = [...new Set(others)].sort((a, b) => a.localeCompare(b, 'en'));
      return [
        group('you', 'You', (i) => idle(i) && i.mine),
        group('claude', 'Claude', (i) => has(i).works === 'claude'),
        group('codex', 'Codex', (i) => has(i).works === 'codex'),
        ...names.map((name) => group(`who:${name}`, name, (i) => idle(i) && !i.mine && i.assignee === name)),
        group('no-one', 'No one', (i) => idle(i) && !i.mine && i.assignee === null),
      ];
    },
  };
  return [{ key: NEEDS, name: 'Needs you', items: needs }, ...groups[by]()].filter((g) => g.items.length);
}

// ---- Times ----

/** Local calendar days from `at` to `now`. */
function daysSince(at: number, now: number): number {
  const midnight = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);
  // Rounded: a day across a change of summer time is 23 or 25 hours.
  return Math.round((midnight(now) - midnight(at)) / DAY);
}

/** How long it has been so: "48 min", "3 h" today, then whole days as the calendar counts them, "5 days". */
export function howLong(at: number, now: number): string {
  const days = daysSince(at, now);
  if (days > 0) return days === 1 ? '1 day' : `${days} days`;
  const minutes = Math.max(1, Math.round((now - at) / MINUTE));
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h`;
}

/** A wait worth noticing: ten days or more. */
export const isLong = (at: number, now: number): boolean => daysSince(at, now) >= 10;

/** An item in full, for its tooltip: what its row cuts short. */
export function whole(item: WorkItem, now: number, has: Holder): string {
  const since = item.since === null ? '' : ` for ${howLong(item.since, now)}`;
  return [
    item.title,
    `${item.typeName} ${item.id}, ${item.state}${since}`,
    item.mine ? 'Assigned to you' : item.assignee ? `Assigned to ${item.assignee}` : 'Assigned to no one',
    item.tasks ? `${tasksText(item.tasks)} of yours` : '',
    item.pullsWaiting ? `${pullsText(item.pullsWaiting)} on it` : '',
    has.waits === null ? '' : `Waits for you for ${howLong(has.waits, now)}: ${holds(has)}`,
    has.works ? `${has.name}: ${holds(has)}` : '',
  ]
    .filter(Boolean)
    .join('\n');
}

/** "1 open task", "2 open tasks". */
export const tasksText = (n: number): string => (n === 1 ? '1 open task' : `${n} open tasks`);

/** "1 pull request waits", "2 pull requests wait". */
export const pullsText = (n: number): string => (n === 1 ? '1 pull request waits' : `${n} pull requests wait`);

// ---- The open item ----

/** What a mark says to screen readers, before the step's name. */
export const SAID: Record<WorkStep['progress'], string> = { done: 'Done: ', now: 'Now: ', todo: 'To do: ' };

export interface StageView {
  key: WorkStage;
  name: string;
  state: WorkStep['progress'];
  steps: WorkStep[];
  /** The step the whole stage is: its only one, and of the same name. */
  one: WorkStep | null;
  /** Said beside its name. */
  beside: string;
}

const ALL_STAGES: [WorkStage, string][] = [...STAGES, ['release', 'Release']];

/** The stages to list, none for an item without steps. One behind the item without a step has nothing to say. */
export function stagesOf(item: OpenedItem, pullsWaiting: number): StageView[] {
  if (!item.steps.length) return [];
  const at = ALL_STAGES.findIndex(([key]) => key === item.stage);
  return ALL_STAGES.flatMap(([key, name], i) => {
    const steps = item.steps.filter((s) => s.stage === key);
    if (!steps.length) {
      if (i < at) return [];
      const waits = pullsWaiting ? pullsText(pullsWaiting) : 'Waiting for the release';
      const beside = i > at ? 'Nothing planned yet' : key === 'release' ? waits : 'No task of its own';
      return [{ key, name, steps, one: null, beside, state: i === at ? 'now' : 'todo' }];
    }
    const done = steps.filter((s) => s.progress === 'done').length;
    const begun = steps.some((s) => s.progress !== 'todo');
    return [
      {
        key,
        name,
        steps,
        one: steps.length === 1 && steps[0]!.name === name ? steps[0]! : null,
        beside: steps.length > 1 ? `${done} of ${steps.length}` : '',
        state: done === steps.length ? 'done' : begun ? 'now' : 'todo',
      },
    ];
  });
}

/** A step in full, for its tooltip. */
export const stepText = (s: WorkStep, opens: boolean): string =>
  [s.title, `${s.typeName} ${s.id}, ${s.state}`, whoName(s), opens ? 'Opens in Azure DevOps' : '']
    .filter(Boolean)
    .join('\n');

/** A pull request's title without the item's number many start with, which the card already says. */
export const pullName = (p: Pick<WorkPull, 'title'>): string => p.title.replace(/^#\d+\s*[-–—:]?\s*/, '') || p.title;

/** All of a pull request, for its tooltip: the row cuts a long title and branch short, and leaves out when. */
export function pullTip(p: WorkPull, now: number): string {
  const when = p.at === null ? '' : `, ${p.state === 'merged' ? 'merged' : 'opened'} ${stamp(p.at, now)}`;
  return `${p.title}\n${p.repository}, into ${p.target}${when}`;
}

export const PULL_STATE: Record<WorkPull['state'], { name: string; look: 'quiet' | 'open' | 'done' }> = {
  draft: { name: 'Draft', look: 'quiet' },
  review: { name: 'In review', look: 'open' },
  approved: { name: 'Approved', look: 'open' },
  changes: { name: 'Changes asked', look: 'open' },
  merged: { name: 'Merged', look: 'done' },
};

/** When something happened: "10:42" today, else "28 Dec", with the year when it is not this one. */
export const stamp = (at: number, now: number): string =>
  daysSince(at, now) === 0 ? resetTime(at, now) : dayText(at, now);

/** What happened, in a few words: "Ready for test, handed to Tess Lund". */
export function eventText(e: WorkEvent): string {
  const name = (who: WorkWho) => (who.mine ? 'you' : (who.name ?? 'no one'));
  switch (e.kind) {
    case 'created':
      return e.by ? `Created by ${name(e.by)}` : 'Created';
    case 'step':
      return `${e.step}: ${e.state}`;
    case 'pullOpened':
      return `Pull request ${e.pullRequest} opened`;
    case 'pullMerged':
      return `Pull request ${e.pullRequest} merged`;
    case 'changed': {
      const handed =
        e.handedTo && (e.handedTo.name || e.handedTo.mine ? `handed to ${name(e.handedTo)}` : 'no one has it');
      if (!e.state) return handed ? handed.replace(/^./, (c) => c.toUpperCase()) : '';
      return `${e.state}${handed ? `, ${handed}` : e.by ? `, ${name(e.by)}` : ''}`;
    }
  }
}
