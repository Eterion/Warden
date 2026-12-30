// The DevOps page's lists as trees: each item under what it is in, whatever type that is and as deep as DevOps has it.
// Pure functions, so they are unit tested; the page only draws them.

import type { DevOps, WorkItem } from './api';
import { WORK_TABS, type WorkTab } from './route';

/** What an item has in the other lists: "2 not started", and where that is. */
export interface Elsewhere {
  tab: WorkTab;
  text: string;
  /** To open there: the first that needs the user. */
  item?: number;
}

/** A line of a tree. */
export interface WorkLine {
  item: WorkItem;
  depth: number;
  /** For each level above its own, whether that one's line goes on below. */
  rails: boolean[];
  /** The last one under its parent. */
  last: boolean;
  /** It is in no list, or in another one, and stands here only for what is under it. */
  quiet: boolean;
  /** How many of the list's items are under it, at any depth. */
  under: number;
  /** Something is under it: items, tasks, or the line that says what it has elsewhere. */
  holds: boolean;
  /** Only tasks are under it. A feature and a release start open with them, anything else folded. */
  tasksOnly: boolean;
  /** A task in an item, not an item of its own. */
  step: boolean;
  /** This line says what its item has elsewhere, and is not the item itself. */
  elsewhere: Elsewhere[] | null;
}

export interface WorkTree {
  head: number;
  /** Nothing is over or under it but its own tasks. */
  alone: boolean;
  lines: WorkLine[];
}

/** Which list an item is in, or that it needs the user, wherever it would be. */
export type Where = (i: WorkItem) => WorkTab | 'needs-you';

/** What the page knows of the items: those in its lists, what they are in, and the tasks in them. */
export type Known = Pick<DevOps, 'items' | 'parents' | 'tasks'>;

const SAY: Record<WorkTab, string> = {
  active: 'active',
  'not-started': 'not started',
  release: 'waiting for release',
  quiet: 'gone quiet',
  chats: '',
};

function push<K, V>(all: Map<K, V[]>, key: K, value: V): void {
  const list = all.get(key);
  if (list) list.push(value);
  else all.set(key, [value]);
}

interface Index {
  all: Map<number, WorkItem>;
  /** The item each task is in, however deep. */
  owner: Map<number, WorkItem>;
  /** The tasks in an item, however deep. */
  tasksOf: Map<number, WorkItem[]>;
}
/** A reading is never changed, so what is looked up in it is worked out once. */
const indexes = new WeakMap<Known, Index>();
function indexOf(known: Known): Index {
  const made = indexes.get(known);
  if (made) return made;
  const all = new Map([...known.items, ...known.parents, ...known.tasks].map((i) => [i.id, i]));
  const index: Index = { all, owner: new Map(), tasksOf: new Map() };
  indexes.set(known, index);
  const items = new Set(known.items);
  for (const t of known.tasks) {
    const item = above(known, t).find((i) => items.has(i));
    if (!item) continue;
    index.owner.set(t.id, item);
    push(index.tasksOf, item.id, t);
  }
  return index;
}

/**
 * The trees of a list, given in its own order: a tree stands where the first of its items does, and so do siblings.
 * Tasks come last under theirs. Without `where` nothing is said of the other lists.
 */
export const treesOf = (list: WorkItem[], known: Known, where: Where | null): WorkTree[] =>
  grow(list, known, where, true);

/** One item with only its tasks, out of what it is in. */
export const branchOf = (item: WorkItem, known: Known): WorkLine[] => grow([item], known, null, false)[0]!.lines;

function grow(list: WorkItem[], known: Known, where: Where | null, climbs: boolean): WorkTree[] {
  const { all, owner, tasksOf } = indexOf(known);
  const order = new Map(list.map((i, n) => [i.id, n]));
  // The items and what they are in. DevOps lets nothing be inside itself; should it, the circle is cut, so nothing is lost.
  const up = new Map<number, number | null>();
  for (const i of list) {
    const chain = new Set<number>();
    for (let at: WorkItem | undefined = i; at && !up.has(at.id);) {
      chain.add(at.id);
      const over: WorkItem | undefined = climbs ? all.get(at.parent ?? -1) : undefined;
      up.set(at.id, over && !chain.has(over.id) ? over.id : null);
      at = over;
    }
  }
  const kids = new Map<number | null, WorkItem[]>();
  for (const [id, over] of up) push(kids, over, all.get(id)!);
  // The tasks of the list's own items, each under the nearest that is drawn; one that an item is in is there already.
  const tasks = new Map<number, WorkItem[]>();
  for (const t of list.flatMap((i) => tasksOf.get(i.id) ?? [])) {
    const over = up.has(t.id) ? undefined : above(known, t).find((p) => up.has(p.id) || owner.has(p.id));
    if (over) push(tasks, over.id, t);
  }
  // What stands elsewhere is said on the nearest item over it here, however deep it is there.
  const others = new Map<number, WorkItem[]>();
  if (where)
    for (const i of known.items) {
      const over = up.has(i.id) ? undefined : above(known, i).find((p) => up.has(p.id));
      if (over) push(others, over.id, i);
    }

  const place = (i: WorkItem): number =>
    Math.min(order.get(i.id) ?? Infinity, ...(kids.get(i.id) ?? []).map((k) => place(k)));
  const inOrder = (items: WorkItem[]) => [...items].sort((a, b) => place(a) - place(b));
  const count = (i: WorkItem): number =>
    (kids.get(i.id) ?? []).reduce((n, k) => n + Number(order.has(k.id)) + count(k), 0);

  function elsewhereOf(id: number): Elsewhere[] {
    const here = others.get(id) ?? [];
    if (!where || !here.length) return [];
    const needs = here.filter((i) => where(i) === 'needs-you');
    const says = WORK_TABS.flatMap((tab) => {
      const n = here.filter((i) => where(i) === tab).length;
      return n ? [{ tab, text: `${n} ${SAY[tab]}` }] : [];
    });
    if (!needs.length) return says;
    const text = needs.length === 1 ? '1 needs you' : `${needs.length} need you`;
    return [{ tab: 'active', text, item: needs[0]!.id }, ...says];
  }

  function linesOf(item: WorkItem, depth: number, rails: boolean[], last: boolean): WorkLine[] {
    const step = owner.has(item.id);
    const items = inOrder(kids.get(item.id) ?? []);
    const own = tasks.get(item.id) ?? [];
    const elsewhere = elsewhereOf(item.id);
    const below = depth ? [...rails, !last] : [];
    const end = items.length + own.length + Number(elsewhere.length > 0) - 1;
    const line: WorkLine = {
      item,
      depth,
      rails,
      last,
      quiet: !step && !order.has(item.id),
      under: count(item),
      holds: end >= 0,
      tasksOnly: own.length > 0 && !items.length && !elsewhere.length,
      step,
      elsewhere: null,
    };
    const lines = [
      line,
      ...items.flatMap((k, n) => linesOf(k, depth + 1, below, n === end)),
      ...own.flatMap((k, n) => linesOf(k, depth + 1, below, items.length + n === end)),
    ];
    if (elsewhere.length)
      lines.push({ ...line, depth: depth + 1, rails: below, last: true, under: 0, holds: false, elsewhere });
    return lines;
  }
  return inOrder(kids.get(null) ?? []).map((root) => {
    const lines = linesOf(root, 0, [], true);
    return { head: root.id, alone: !lines[0]!.holds || lines[0]!.tasksOnly, lines };
  });
}

/** Whether a line starts folded: its tasks are steps, and the page is about the items; a feature's are its own plan. */
export const startsFolded = (l: WorkLine): boolean =>
  l.tasksOnly && l.item.kind !== 'feature' && l.item.kind !== 'release';

/** The lines to draw: without those under a folded one. */
export function openLines(lines: WorkLine[], folded: (l: WorkLine) => boolean): WorkLine[] {
  let below = Infinity;
  return lines.filter((l) => {
    if (l.depth > below) return false;
    below = l.holds && folded(l) ? l.depth : Infinity;
    return true;
  });
}

/** The lines over an item, the nearest first; null when it has no line here. */
export function pathTo(lines: WorkLine[], id: number): WorkLine[] | null {
  let n = lines.findIndex((l) => l.item.id === id && !l.elsewhere);
  if (n < 0) return null;
  const path: WorkLine[] = [];
  for (let depth = lines[n]!.depth; n >= 0 && depth > 0; n--)
    if (lines[n]!.depth < depth) {
      path.push(lines[n]!);
      depth = lines[n]!.depth;
    }
  return path;
}

/** The item a task is in, however deep; the item itself for anything else, null when the page does not have it. */
export function itemOf(known: Known, id: number): WorkItem | null {
  const { all, owner } = indexOf(known);
  return owner.get(id) ?? all.get(id) ?? null;
}

/** The tasks a task is in, and the item all of them are in. */
export function wayTo(known: Known, task: WorkItem): WorkItem[] {
  const over = above(known, task);
  const item = itemOf(known, task.id);
  return over.slice(0, item ? over.indexOf(item) + 1 : 0);
}

/** What an item is in, the nearest first, as far as the page has it. */
export function above(known: Known, item: WorkItem): WorkItem[] {
  const { all } = indexOf(known);
  const found = new Set<WorkItem>();
  for (let at = all.get(item.parent ?? -1); at && at.id !== item.id && !found.has(at); at = all.get(at.parent ?? -1))
    found.add(at);
  return [...found];
}

/** The item whose list to show with one opened from elsewhere: its own, that of the item a task is in, or of one under it. */
export function listedFor(known: Known, id: number): WorkItem | null {
  const item = itemOf(known, id);
  if (!item || known.items.includes(item)) return item;
  return known.items.find((i) => above(known, i).includes(item)) ?? item;
}
