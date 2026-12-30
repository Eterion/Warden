import { describe, expect, it } from 'vitest';
import type { WorkItem } from './api';
import { workItem } from './test/work';
import {
  above,
  branchOf,
  itemOf,
  listedFor,
  openLines,
  pathTo,
  startsFolded,
  treesOf,
  wayTo,
  type Known,
  type Where,
  type WorkLine,
} from './tree';

const item = (id: number, parent: number | null = null, over: Partial<WorkItem> = {}) =>
  workItem({ id, parent, title: `Item ${id}`, ...over });
const task = (id: number, parent: number) => item(id, parent, { kind: 'task', typeName: 'Task' });
const known = (items: WorkItem[], parents: WorkItem[] = [], tasks: WorkItem[] = []): Known => ({
  items,
  parents,
  tasks,
});
/** Each line as its depth and number, a quiet one in brackets, and what an item has elsewhere in words. */
const drawn = (lines: WorkLine[]) =>
  lines.map((l) => {
    const indent = '.'.repeat(l.depth);
    if (l.elsewhere) return `${indent}${l.elsewhere.map((e) => e.text).join(', ')}`;
    return indent + (l.quiet ? `(${l.item.id})` : l.item.id);
  });

describe('treesOf', () => {
  it('puts each item under what it is in, whatever type and however deep, in the order of the list', () => {
    const all = known(
      [item(1, 10), item(2), item(3, 11), item(4, 10), item(5, 3)],
      [item(10, 12), item(11, 12), item(12)],
      [task(20, 1), task(21, 2)],
    );
    const trees = treesOf([all.items[2]!, all.items[1]!, all.items[4]!, all.items[0]!, all.items[3]!], all, null);
    expect(trees.map((t) => [t.head, t.alone])).toEqual([
      [12, false],
      [2, true],
    ]);
    expect(drawn(trees[0]!.lines)).toEqual(['(12)', '.(11)', '..3', '...5', '.(10)', '..1', '...20', '..4']);
    expect(drawn(trees[1]!.lines)).toEqual(['2', '.21']);
    const [head, , , , ten, one] = trees[0]!.lines;
    expect([head!.under, ten!.under, one!.under]).toEqual([4, 2, 0]);
    expect([head!.tasksOnly, one!.tasksOnly, one!.holds]).toEqual([false, true, true]);
    // The lines beside a row go on only where something of that level is still to come.
    const last = trees[0]!.lines.at(-1)!;
    expect([last.rails, last.last]).toEqual([[false], true]);
    expect(trees[0]!.lines[3]).toMatchObject({ rails: [true, false], last: true });
  });

  it('nests a task in a task, last under theirs, and leaves out those of a parent that is not in the list', () => {
    const all = known([item(1, 9), item(2, 1)], [item(9)], [task(20, 1), task(21, 20), task(22, 9)]);
    expect(drawn(treesOf(all.items, all, null)[0]!.lines)).toEqual(['(9)', '.1', '..2', '..20', '...21']);
  });

  it('says what an item has in the other lists, and a parent of nothing else is no tree', () => {
    const all = known([item(1, 9), item(2, 9), item(3, 9), item(4, 9), item(5, 1), item(6, 8)], [item(9), item(8)]);
    const where: Where = (i) => (i.id === 1 ? 'active' : i.id === 4 ? 'needs-you' : i.id === 5 ? 'quiet' : 'release');
    const trees = treesOf([all.items[0]!], all, where);
    expect(trees).toHaveLength(1);
    expect(drawn(trees[0]!.lines)).toEqual(['(9)', '.1', '..1 gone quiet', '.1 needs you, 2 waiting for release']);
    expect(trees[0]!.lines.at(-1)!.elsewhere).toEqual([
      { tab: 'active', text: '1 needs you', item: 4 },
      { tab: 'release', text: '2 waiting for release' },
    ]);
  });

  it('says it on the nearest line over them, however deep they are there', () => {
    // 9 is a release with 1 under way in it; 2 is in somebody else's feature there, 3 in 2, and 4 in a task of 1.
    const all = known([item(1, 9), item(2, 8), item(3, 2), item(4, 20)], [item(9), item(8, 9)], [task(20, 1)]);
    const where: Where = (i) => (i.id === 1 ? 'active' : i.id === 3 ? 'release' : 'not-started');
    const lines = treesOf([all.items[0]!], all, where)[0]!.lines;
    expect(drawn(lines)).toEqual(['(9)', '.1', '..20', '..1 not started', '.1 not started, 1 waiting for release']);
  });

  it('puts an item under the task it is in, among the items, with the other tasks after it', () => {
    const all = known([item(1), item(2, 21), item(3, 1)], [], [task(20, 1), task(21, 1), task(22, 21)]);
    const [tree] = treesOf(all.items, all, null);
    expect(drawn(tree!.lines)).toEqual(['1', '.21', '..2', '..22', '.3', '.20']);
    expect(tree!.lines.filter((l) => l.step).map((l) => l.item.id)).toEqual([21, 22, 20]);
    expect(tree!.lines.slice(0, 2).map((l) => [l.under, l.tasksOnly])).toEqual([
      [2, false],
      [1, false],
    ]);
    // Without the item in the list, the task still leads to what is in it, and its other tasks stay away.
    expect(drawn(treesOf([all.items[1]!], all, null)[0]!.lines)).toEqual(['(1)', '.21', '..2']);
    expect(drawn(branchOf(all.items[1]!, all))).toEqual(['2']);
    expect(drawn(branchOf(all.items[0]!, all))).toEqual(['1', '.20', '.21', '..22']);
  });

  it('keeps a task beside the item that shares its parent, a task that is done, or under theirs without it', () => {
    const done = task(12, 1);
    const all = known([item(1), item(2, 12)], [done], [task(20, 12), task(21, 1)]);
    expect(drawn(treesOf(all.items, all, null)[0]!.lines)).toEqual(['1', '.(12)', '..2', '..20', '.21']);
    expect(drawn(treesOf([all.items[0]!], all, null)[0]!.lines)).toEqual(['1', '.20', '.21']);
    expect(itemOf(all, 20)?.id).toBe(1);
  });

  it('loses nothing when items are inside each other', () => {
    const all = known([item(1, 2), item(2, 3), item(3, 1), item(4, 4)]);
    const lines = treesOf(all.items, all, null).flatMap((t) => t.lines);
    expect(lines.map((l) => l.item.id).sort()).toEqual([1, 2, 3, 4]);
    expect(above(all, all.items[0]!).map((i) => i.id)).toEqual([2, 3]);
  });
});

describe('the lines of a tree', () => {
  const all = known([item(1, 9), item(2, 1), item(3, 9)], [item(9)], [task(20, 3)]);
  const lines = treesOf(all.items, all, null)[0]!.lines;

  it('hides what is under a folded one', () => {
    const open = (...folded: number[]) => drawn(openLines(lines, (l) => folded.includes(l.item.id)));
    expect(open()).toEqual(['(9)', '.1', '..2', '.3', '..20']);
    expect(open(1)).toEqual(['(9)', '.1', '.3', '..20']);
    expect(open(9, 1)).toEqual(['(9)']);
  });

  it('starts folded only over tasks, and not under a feature or a release', () => {
    expect(lines.filter(startsFolded).map((l) => l.item.id)).toEqual([3]);
    for (const kind of ['feature', 'release'] as const) {
      const one = known([item(1, null, { kind })], [], [task(20, 1)]);
      expect(startsFolded(treesOf(one.items, one, null)[0]!.lines[0]!)).toBe(false);
    }
  });

  it('knows the way to an item, which item a task is in, and whose list to show', () => {
    expect(pathTo(lines, 2)!.map((l) => l.item.id)).toEqual([1, 9]);
    expect(pathTo(lines, 9)).toEqual([]);
    expect(pathTo(lines, 77)).toBeNull();
    expect(itemOf(all, 20)?.id).toBe(3);
    expect(itemOf(all, 2)?.id).toBe(2);
    expect(itemOf(all, 77)).toBeNull();
    expect([20, 9, 1].map((id) => listedFor(all, id)?.id)).toEqual([3, 1, 1]);
    const deep = known([item(1, 9)], [item(9)], [task(20, 1), task(21, 20)]);
    expect(wayTo(deep, deep.tasks[1]!).map((i) => i.id)).toEqual([20, 1]);
  });
});
