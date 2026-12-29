import { describe, expect, it } from 'vitest';
import { NOW } from './test/state';
import { workItem as item } from './test/work';
import { groupsOf, howLong, isLong, matches, sorted, tabOf, whole } from './work';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;

describe('work', () => {
  it('puts an item in one list: by its stage, and quiet once nothing changed for 30 days', () => {
    expect(tabOf(item({ stage: 'notStarted' }), NOW)).toBe('not-started');
    expect(tabOf(item({ stage: 'release' }), NOW)).toBe('release');
    expect(tabOf(item({ stage: 'test', changedAt: NOW - 29 * DAY }), NOW)).toBe('active');
    expect(tabOf(item({ stage: 'test', changedAt: NOW - 30 * DAY }), NOW)).toBe('quiet');
    // A backlog and a release are not chased, and an unknown time is not old.
    expect(tabOf(item({ stage: 'notStarted', changedAt: NOW - 90 * DAY }), NOW)).toBe('not-started');
    expect(tabOf(item({ stage: 'release', changedAt: NOW - 90 * DAY }), NOW)).toBe('release');
    expect(tabOf(item({ stage: 'plan', changedAt: null }), NOW)).toBe('active');
  });

  it("lists the user's own first and the longest wait on top, and a backlog by what changed last", () => {
    const items = [
      item({ id: 1, mine: false, since: NOW - 9 * DAY, changedAt: NOW - 3 * DAY }),
      item({ id: 2, since: NOW - DAY, changedAt: NOW - DAY }),
      item({ id: 3, since: NOW - 5 * DAY, changedAt: NOW - 2 * DAY }),
    ];
    expect(sorted(items, 'active').map((i) => i.id)).toEqual([3, 2, 1]);
    expect(sorted(items, 'not-started').map((i) => i.id)).toEqual([2, 3, 1]);
  });

  it('groups by stage, by kind and by who, leaving out the empty groups', () => {
    const items = [
      item({ id: 1, stage: 'test', kind: 'bug', mine: false, assignee: 'Tess Lund' }),
      item({ id: 2, stage: 'plan', kind: 'feature' }),
      item({ id: 3, stage: 'test', kind: 'bug', mine: false, assignee: null }),
      item({ id: 4, stage: 'build', kind: 'other', mine: false, assignee: 'Milan Ode' }),
    ];
    const by = (g: 'stage' | 'kind' | 'who') => groupsOf(items, g).map((x) => [x.name, x.items.map((i) => i.id)]);
    expect(by('stage')).toEqual([
      ['Plan', [2]],
      ['Build', [4]],
      ['Test', [1, 3]],
    ]);
    expect(by('kind')).toEqual([
      ['Bugs', [1, 3]],
      ['Features', [2]],
      ['Other', [4]],
    ]);
    expect(by('who')).toEqual([
      ['You', [2]],
      ['Milan Ode', [4]],
      ['Tess Lund', [1]],
      ['No one', [3]],
    ]);
  });

  it('finds an item by every word, in its number, title, type, state or who has it', () => {
    const it = item({ id: 4110, title: 'The bill is wrong', typeName: 'Bug', state: 'Active' });
    for (const q of ['4110', 'BILL', 'bug wrong', 'active you']) expect(matches(q, it), q).toBe(true);
    for (const q of ['4111', 'bill tess']) expect(matches(q, it), q).toBe(false);
  });

  it('says how long in minutes and hours today, then in calendar days, firm from ten', () => {
    const noon = new Date(2026, 11, 29, 12).getTime();
    expect(howLong(noon - 10_000, noon)).toBe('1 min');
    expect(howLong(noon - 48 * MIN, noon)).toBe('48 min');
    expect(howLong(noon - 3.9 * HOUR, noon)).toBe('3 h');
    expect(howLong(new Date(2026, 11, 28, 23).getTime(), noon)).toBe('1 day');
    expect(howLong(new Date(2026, 11, 24, 8).getTime(), noon)).toBe('5 days');
    expect(isLong(new Date(2026, 11, 20, 8).getTime(), noon)).toBe(false);
    expect(isLong(new Date(2026, 11, 19, 23).getTime(), noon)).toBe(true);
  });

  it('says an item in full, and that it opens only where it does', () => {
    const it = item({ id: 7, title: 'Tip', typeName: 'Bug', state: 'Active', tasks: 2, since: null });
    expect(whole(it, NOW, true).split('\n')).toEqual([
      'Tip',
      'Bug 7, Active',
      'Assigned to you',
      '2 open tasks of yours',
      'Opens in Azure DevOps',
    ]);
    expect(whole(item({ mine: false, assignee: null }), NOW, false)).toMatch(/Assigned to no one$/);
  });
});
