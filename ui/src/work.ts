// What the DevOps page says about the work items, worked out from `GET /api/devops`. Pure functions, so they are unit
// tested; the page only draws them.

import type { WorkItem, WorkKind, WorkStage } from './api';
import type { WorkTab } from './route';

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

/** Whether every word of the search is somewhere in the item: its number, title, type, state or who has it. */
export function matches(query: string, item: WorkItem): boolean {
  const all = [item.id, item.title, item.typeName, item.state, whoName(item)].join(' ').toLowerCase();
  return query
    .toLowerCase()
    .split(/\s+/)
    .every((word) => all.includes(word));
}

// ---- Groups ----

export type GroupBy = 'stage' | 'kind' | 'who';

export const whoName = (item: WorkItem): string => (item.mine ? 'You' : (item.assignee ?? 'No one'));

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

export interface WorkGroup {
  key: string;
  name: string;
  items: WorkItem[];
}

/** The items under way in groups, none empty. By who, the user comes first and no one last. */
export function groupsOf(items: WorkItem[], by: GroupBy): WorkGroup[] {
  const list = sorted(items, 'active');
  const group = (key: string, name: string, of: (i: WorkItem) => boolean) => ({ key, name, items: list.filter(of) });
  const groups = {
    stage: () => STAGES.map(([key, name]) => group(key, name, (i) => i.stage === key)),
    kind: () => KINDS.map(([key, name]) => group(key, name, (i) => i.kind === key)),
    who: () => {
      const others = list.filter((i) => !i.mine).flatMap((i) => i.assignee ?? []);
      const names = [...new Set(others)].sort((a, b) => a.localeCompare(b, 'en'));
      return [
        group('you', 'You', (i) => i.mine),
        ...names.map((name) => group(`who:${name}`, name, (i) => !i.mine && i.assignee === name)),
        group('no-one', 'No one', (i) => !i.mine && i.assignee === null),
      ];
    },
  };
  return groups[by]().filter((g) => g.items.length);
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

/** An item in full, for its tooltip: what its row cuts short, and what a click does where one `opens` it. */
export function whole(item: WorkItem, now: number, opens: boolean): string {
  const since = item.since === null ? '' : ` for ${howLong(item.since, now)}`;
  return [
    item.title,
    `${item.typeName} ${item.id}, ${item.state}${since}`,
    item.mine ? 'Assigned to you' : item.assignee ? `Assigned to ${item.assignee}` : 'Assigned to no one',
    item.tasks ? `${tasksText(item.tasks)} of yours` : '',
    opens ? 'Opens in Azure DevOps' : '',
  ]
    .filter(Boolean)
    .join('\n');
}

/** "1 open task", "2 open tasks". */
export const tasksText = (n: number): string => (n === 1 ? '1 open task' : `${n} open tasks`);
