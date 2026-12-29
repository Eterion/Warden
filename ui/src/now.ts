// The Overview's Now list: the sessions, grouped by what is most urgent among them. Pure functions, so they are unit
// tested; NowCard only draws them.
import type { WorkItem } from './api';
import { shownState, type TreeRow } from './sessions';

export type NowKey = 'you' | 'working' | 'idle' | 'quiet';

export interface NowGroup {
  key: NowKey;
  name: string;
  /** Each session in its place under the one that started it. */
  rows: TreeRow[];
  /** What its heading counts: the sessions no other here started. */
  count: number;
}

const NAME: Record<NowKey, string> = {
  you: 'Needs you',
  working: 'Working',
  idle: 'Idle',
  quiet: 'Ended and not known',
};

/** The work items a session's line names: those it is for, unless the line of the one that started it says them. */
export function itemsOf(row: TreeRow, items: Map<number, WorkItem>): WorkItem[] {
  const { workItems } = row.session;
  if (row.parent && workItems.every((id) => row.parent!.workItems.includes(id))) return [];
  return workItems.flatMap((id) => items.get(id) ?? []);
}

/** The group a session and all under it belong to: whatever is most urgent among them. */
function groupOf(tree: TreeRow[]): NowKey {
  const states = tree.filter((r) => !r.faded).map((r) => shownState(r.session));
  if (states.includes('waiting')) return 'you';
  if (states.includes('working')) return 'working';
  return states.includes('idle') ? 'idle' : 'quiet';
}

/** The sessions in groups, each tree whole in one of them, none empty. */
export function nowGroups(rows: TreeRow[]): NowGroup[] {
  const groups = new Map<NowKey, TreeRow[]>((['you', 'working', 'idle', 'quiet'] as const).map((k) => [k, []]));
  for (let from = 0; from < rows.length;) {
    let to = from + 1;
    while (to < rows.length && rows[to]!.depth > 0) to++;
    const tree = rows.slice(from, to);
    groups.get(groupOf(tree))!.push(...tree);
    from = to;
  }
  return [...groups]
    .filter(([, list]) => list.length)
    .map(([key, list]) => ({
      key,
      name: NAME[key],
      rows: list,
      count: list.filter((r) => r.depth === 0).length,
    }));
}
