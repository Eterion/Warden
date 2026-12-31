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
  WorkTime,
  WorkWho,
} from './api';
import { dayText, exactTime, resetTime } from './format';
import type { WorkTab } from './route';
import { sessionName, shownState, waitsSince, type Shown } from './sessions';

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

/** The same while a chat of it waits for the user: it then stands among those under way, whatever its stage. */
export const listOf = (item: WorkItem, waits: boolean, now: number): WorkTab => (waits ? 'active' : tabOf(item, now));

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

const CHATS: [Shown, (n: number) => string][] = [
  ['waiting', (n) => (n === 1 ? 'needs you' : 'need you')],
  ['working', () => 'working'],
  ['idle', () => 'idle'],
  ['done', () => 'ended'],
  ['unknown', () => 'not known'],
];

/** So many chats of each state: "1 needs you, 2 working". */
export const chatsText = (chats: Session[]): string =>
  CHATS.map(([state, word]) => [chats.filter((s) => shownState(s) === state).length, word] as const)
    .flatMap(([n, word]) => (n ? `${n} ${word(n)}` : []))
    .join(', ');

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
  ['glitch', 'Glitches'],
  ['feature', 'Features'],
  ['story', 'Stories'],
  ['task', 'Tasks'],
  ['support', 'Support'],
  ['release', 'Releases'],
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
 * the top. By who, the user is next, then Claude and Codex, and no one is last. Without `by` only what needs the user.
 */
export function groupsOf(items: WorkItem[], by: GroupBy | null, has: (i: WorkItem) => Holder): WorkGroup[] {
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
  return [{ key: NEEDS, name: 'Needs you', items: needs }, ...(by ? groups[by]() : [])].filter((g) => g.items.length);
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
  const minutes = Math.max(1, Math.floor((now - at) / MINUTE));
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h`;
}

/** A wait worth noticing: ten days or more. */
export const isLong = (at: number, now: number): boolean => daysSince(at, now) >= 10;

/** An item in full, for its tooltip: what its row cuts short, and what it is in. */
export function whole(item: WorkItem, now: number, has: Holder, parent: WorkItem | null = null): string {
  const since = item.since === null ? '' : ` for ${howLong(item.since, now)}`;
  return [
    item.title,
    `${item.typeName} ${item.id}, ${item.state}${since}`,
    parent ? `In ${parent.typeName} ${parent.id}, ${parent.title}` : '',
    item.mine ? 'Assigned to you' : item.assignee ? `Assigned to ${item.assignee}` : 'Assigned to no one',
    item.tasks ? `${tasksText(item.tasks)} of yours` : '',
    item.pullsWaiting ? `${pullsText(item.pullsWaiting)} on it` : '',
    has.waits === null ? '' : `Waits for you for ${howLong(has.waits, now)}: ${holds(has)}`,
    has.works ? `${has.name}: ${holds(has)}` : '',
  ]
    .filter(Boolean)
    .join('\n');
}

/** An item in one line: "Bug 4120, Ready for Test: The bill is wrong". */
export const itemLine = (item: WorkItem): string => `${item.typeName} ${item.id}, ${item.state}: ${item.title}`;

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
export function stepText(s: WorkStep, opens: boolean): string {
  const time = hoursWords(stepHours(s)).replace(/^./, (c) => c.toUpperCase());
  return [s.title, `${s.typeName} ${s.id}, ${s.state}`, whoName(s), time, opens ? 'Opens in Azure DevOps' : '']
    .filter(Boolean)
    .join('\n');
}

// ---- Its time, in hours ----

export interface HoursView {
  estimate: number | null;
  worked: number | null;
  /** Hours from the estimate: minus under it, plus over it, 0 on it. Null while nobody can say. */
  off: number | null;
}

/** As shown, to a tenth, so a difference is that of the figures beside it. */
export const tenth = (h: number): number => Math.round(h * 10) / 10;
const HOUR = 60;
const sum = (all: (number | null)[]): number | null => {
  const some = all.filter((n) => n !== null);
  return some.length ? some.reduce((a, b) => a + b, 0) : null;
};

/** `done`: it is done and all of its time was counted. Over its estimate is known before that, under it is not. */
function hoursOf(time: Pick<WorkTime, 'estimate' | 'worked'>, done: boolean): HoursView {
  const estimate = time.estimate === null ? null : time.estimate / HOUR;
  const worked = time.worked === null ? null : time.worked / HOUR;
  const off = estimate === null || worked === null ? null : tenth(tenth(worked) - tenth(estimate));
  return { estimate, worked, off: off !== null && (done || off > 0) ? off : null };
}

/** Nothing of its time can be missing: Warden counted from its start, and one that is done has some. */
const counted = (s: WorkStep) => !s.time.partial && (s.progress !== 'done' || s.time.worked !== null);
const settled = (steps: WorkStep[]) => steps.every((s) => s.progress === 'done' && counted(s));

/** All steps together; without an estimate until each of them has one, since the two could not be compared. */
const together = (steps: WorkStep[]) => ({
  worked: sum(steps.map((s) => s.time.worked)),
  estimate: steps.every((s) => s.time.estimate !== null) ? sum(steps.map((s) => s.time.estimate)) : null,
});

export const stepHours = (s: WorkStep): HoursView => hoursOf(s.time, settled([s]));
export const stageHours = (stage: StageView): HoursView => hoursOf(together(stage.steps), settled(stage.steps));

export interface ItemHours extends HoursView {
  /** Worked on the item itself, where some is on its steps too. */
  itself: number | null;
  /** The estimate is that of only so many of its steps, and is not compared with. */
  part: { estimated: number; steps: number } | null;
  /** What is left of the estimate while it is under way. */
  left: number | null;
  /** Some of its time may be missing. */
  partial: boolean;
}

/** The whole item: its own estimate where it has one, else that of its steps, next to all the time worked on it. */
export function itemHours(item: OpenedItem): ItemHours {
  const { steps, time } = item;
  const all = together(steps);
  const estimated = steps.filter((s) => s.time.estimate !== null).length;
  const part = time.estimate === null && estimated > 0 && estimated < steps.length;
  const estimate = time.estimate ?? sum(steps.map((s) => s.time.estimate));
  const worked = sum([time.worked, all.worked]);
  const done = steps.length ? settled(steps) : item.stage === 'release';
  const whole = steps.every(counted) && !(time.estimate !== null && time.partial);
  const view = hoursOf({ estimate, worked }, done && whole);
  if (part) view.off = null;
  return {
    ...view,
    itself: all.worked === null || time.worked === null ? null : time.worked / HOUR,
    part: part ? { estimated, steps: steps.length } : null,
    left:
      !part && whole && view.off === null && view.estimate !== null && view.worked !== null
        ? tenth(tenth(view.estimate) - tenth(view.worked))
        : null,
    partial: steps.length ? steps.some((s) => s.time.partial) : time.partial,
  };
}

export interface TotalPart {
  /** A stage, the item itself, or what is left of the estimate. */
  key: WorkStage | 'itself' | 'left';
  name: string;
  hours: number;
}

/** An item's whole time as the lengths of a meter: what each stage took, what its own work did, and what is left. */
export function totalParts(total: ItemHours, stages: StageView[]): TotalPart[] {
  const parts: TotalPart[] = stages.map((s) => ({ key: s.key, name: s.name, hours: stageHours(s).worked ?? 0 }));
  const worked = total.worked ?? 0;
  const some = parts.some((p) => p.hours > 0);
  const itself = total.itself ?? (some ? 0 : worked);
  parts.push({ key: 'itself', name: some ? 'Outside its steps' : '', hours: tenth(itself) });
  // An estimate for only some of the steps says nothing of what is left of the whole.
  parts.push({ key: 'left', name: '', hours: total.part ? 0 : tenth((total.estimate ?? 0) - worked) });
  return parts.filter((p) => p.hours > 0);
}

export interface HoursPart {
  kind: 'actual' | 'under' | 'over' | 'estimate';
  hours: number;
}

/** The hours as the lengths of a bar: what it took, then what it stayed under the estimate or what is left of it, and what went over it. */
export function hoursParts(v: HoursView): HoursPart[] {
  const worked = tenth(v.worked ?? 0);
  const estimate = v.estimate === null ? worked : tenth(v.estimate);
  const parts: HoursPart[] = [
    { kind: 'actual', hours: Math.min(worked, estimate) },
    { kind: v.off === null ? 'estimate' : 'under', hours: tenth(estimate - worked) },
    { kind: 'over', hours: tenth(worked - estimate) },
  ];
  return parts.filter((p) => p.hours > 0);
}

/** "1.4 h", "12 h". */
export const hours = (h: number): string => (h > 0 && h < 0.05 ? '<0.1 h' : `${tenth(h)} h`);
/** What it took, and "of" its estimate while the two are not compared: "2.9 h", "0.6 of 2 h", "– of 2 h" where none was counted. */
export function hoursFigure(v: HoursView): [took: string, of: string] {
  const took = v.worked === null ? '–' : hours(v.worked);
  const alone = v.estimate === null || v.off !== null;
  return alone ? [took, ''] : [took.replace(' h', ''), ` of ${hours(v.estimate!)}`];
}
/** "−6.6 h", "+0.5 h". */
export const offText = (off: number): string => `${off < 0 ? '−' : '+'}${hours(Math.abs(off))}`;
/** "6.6 h under", "0.5 h over", "As estimated". */
export const offWords = (off: number): string =>
  off === 0 ? 'As estimated' : `${hours(Math.abs(off))} ${off < 0 ? 'under' : 'over'}`;

/** All of it in words, for a screen reader and a tooltip: "estimated 2 h, worked 1.5 h, 0.5 h under". */
export const hoursWords = (v: HoursView): string =>
  [
    v.estimate !== null && `estimated ${hours(v.estimate)}`,
    v.worked !== null && `worked ${hours(v.worked)}`,
    v.off !== null && offWords(v.off).toLowerCase(),
  ]
    .filter(Boolean)
    .join(', ');

/** A pull request's title without the item's number many start with, which the card already says. */
export const pullName = (p: Pick<WorkPull, 'title'>): string => p.title.replace(/^#\d+\s*[-–—:]?\s*/, '') || p.title;

/** All of a pull request, for its tooltip: the row cuts a long title and branch short, and leaves out when. */
export function pullTip(p: WorkPull, now: number): string {
  const when = p.at === null ? '' : `, ${p.state === 'merged' ? 'merged' : 'opened'} ${stamp(p.at, now)}`;
  return `${p.title}\n${p.repository}, into ${p.target}${when}`;
}

export const PULL_STATE: Record<WorkPull['state'], { name: string; tone: 'draft' | 'open' | 'merged' }> = {
  draft: { name: 'Draft', tone: 'draft' },
  review: { name: 'In review', tone: 'open' },
  approved: { name: 'Approved', tone: 'open' },
  changes: { name: 'Changes asked', tone: 'open' },
  merged: { name: 'Merged', tone: 'merged' },
};

/** A change and its pull requests, one for each branch it goes into. */
export interface Change {
  name: string;
  pulls: WorkPull[];
}

const letters = (t: string): string => t.toLowerCase().replace(/[^a-z0-9]/g, '');

/**
 * A pull request that carries a change on often has that branch in brackets behind the change's name: "(Staging)". Only
 * the branch's own name, or a whole part of it, counts: "(API)" is no branch "env/capital".
 */
function changeName(p: WorkPull): string {
  const name = pullName(p);
  const behind = /\s*[([]([^)\]]+)[)\]]$/.exec(name);
  const branch = behind ? letters(behind[1]!) : '';
  const its = [p.target, ...p.target.split('/')].map(letters);
  return behind?.index && branch && its.includes(branch) ? name.slice(0, behind.index) : name;
}

/** The way a change goes: a test environment, the branch it is made for, a release, staging, production. */
const WAY = [/^env\//i, /^(?!release|stag|prod)/i, /^release/i, /^stag/i, /^prod/i];
const wayOf = (p: WorkPull): number => WAY.findIndex((w) => w.test(p.target));

/** The pull requests by the change they carry, those with one still open first. */
export function changesOf(pulls: WorkPull[]): Change[] {
  const by = new Map<string, Change>();
  for (const p of pulls) {
    const name = changeName(p);
    const key = `${p.repository}\n${name}`;
    const change = by.get(key) ?? { name, pulls: [] };
    change.pulls.push(p);
    by.set(key, change);
  }
  const open = (c: Change) => Number(c.pulls.some((p) => p.state !== 'merged'));
  return [...by.values()]
    .map((c) => ({ ...c, pulls: c.pulls.sort((a, b) => wayOf(a) - wayOf(b)) }))
    .sort((a, b) => open(b) - open(a));
}

/** When something happened: "10:42" today, else "28 Dec", with the year when it is not this one. */
export const stamp = (at: number, now: number): string =>
  daysSince(at, now) === 0 ? resetTime(at, now) : dayText(at, now);

/** The same with only the month of another year: "24 Nov 2025" is "Nov 2025". */
export const monthStamp = (at: number, now: number): string => stamp(at, now).replace(/^\d+ (?=\w+ \d{4}$)/, '');

/** What happened, in a line: the state the item moved to, which stands out, and the words after it. */
export interface EventWords {
  state: string | null;
  text: string;
}

const eventName = (who: WorkWho): string => (who.mine ? 'you' : (who.name ?? 'no one'));

/** `pull`: the pull request it is about, while the item lists it. */
export function eventWords(e: WorkEvent, pull: WorkPull | null): EventWords {
  const said = (text: string, state: string | null = null): EventWords => ({ state, text });
  switch (e.kind) {
    case 'created':
      return said(e.by ? `Created by ${eventName(e.by)}` : 'Created');
    case 'step':
      return said(`${e.step ?? ''} ${(e.state ?? '').toLowerCase()}`.trim());
    case 'pullOpened':
      return said(pull ? `Pull request to ${pull.target}` : `Pull request ${e.pullRequest} opened`);
    case 'pullMerged':
      return said(pull ? `Merged into ${pull.target}` : `Pull request ${e.pullRequest} merged`);
    case 'changed': {
      const to = e.handedTo && eventName(e.handedTo);
      if (e.state) return said(to ? `, to ${to}` : '', e.state);
      return said(to && to !== 'no one' ? `Handed to ${to}` : 'No one has it');
    }
  }
}

/** The rest of it: the pull request's own name, who did it and when. */
export const eventMore = (e: WorkEvent, pull: WorkPull | null, now: number) => ({
  name: pull && pullName(pull),
  by: e.by && e.kind !== 'created' ? eventName(e.by) : null,
  when: exactTime(e.at, now),
});

/** All of it, for screen readers. */
export function eventText(e: WorkEvent, pull: WorkPull | null, now: number): string {
  const { state, text } = eventWords(e, pull);
  const { name, by, when } = eventMore(e, pull, now);
  return [(state ?? '') + text, name, by && `By ${by}`, when].filter(Boolean).join('\n');
}
