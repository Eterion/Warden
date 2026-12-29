import { describe, expect, it } from 'vitest';
import type { WorkEvent, WorkStage } from './api';
import { NOW } from './test/state';
import { event, openedItem, pull, step, workItem as item } from './test/work';
import {
  eventText,
  groupsOf,
  howLong,
  isLong,
  matches,
  pullName,
  pullTip,
  sorted,
  stagesOf,
  stamp,
  tabOf,
  whole,
} from './work';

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

  it('says an item in full', () => {
    const it = item({ id: 7, title: 'Tip', typeName: 'Bug', state: 'Active', tasks: 2, since: null });
    expect(whole(it, NOW).split('\n')).toEqual(['Tip', 'Bug 7, Active', 'Assigned to you', '2 open tasks of yours']);
    expect(whole(item({ mine: false, assignee: null }), NOW)).toMatch(/Assigned to no one$/);
  });

  it('lists the stages from the first with a step to the release, each as far as its steps are', () => {
    const steps = [
      step({ id: 2, name: 'Analysis', stage: 'plan', progress: 'done' }),
      step({ id: 3, name: 'Test', stage: 'test', progress: 'done' }),
      step({ id: 4, name: 'Look at the print', stage: 'test', progress: 'todo' }),
    ];
    const said = (at: WorkStage, waits = 0) =>
      stagesOf(openedItem({ stage: at, steps }), waits).map((s) => [s.key, s.state, s.beside]);
    // Nothing to build in a task of its own: the item itself is there, later it has nothing to say.
    expect(said('build')).toEqual([
      ['plan', 'done', ''],
      ['build', 'now', 'No task of its own'],
      ['test', 'now', '1 of 2'],
      ['release', 'todo', 'Nothing planned yet'],
    ]);
    expect(said('test').map((s) => s[0])).toEqual(['plan', 'test', 'release']);
    expect(said('release').at(-1)).toEqual(['release', 'now', 'Waiting for the release']);
    expect(said('release', 1).at(-1)).toEqual(['release', 'now', '1 pull request waits']);
    expect(stagesOf(openedItem(), 0)).toEqual([]);
  });

  it('makes a stage of one step of its own name that step', () => {
    const [test] = stagesOf(openedItem({ stage: 'test', steps: [step({ name: 'Test', stage: 'test' })] }), 0);
    expect(test).toMatchObject({ key: 'test', state: 'now', one: { name: 'Test' } });
    const [plan] = stagesOf(openedItem({ stage: 'plan', steps: [step({ name: 'Analysis', stage: 'plan' })] }), 0);
    expect(plan!.one).toBeNull();
  });

  it('says what happened in a few words', () => {
    const you = { name: 'Ada Berg', mine: true };
    const tess = { name: 'Tess Lund', mine: false };
    const no = { name: null, mine: false };
    const said: [Partial<WorkEvent>, string][] = [
      [{ kind: 'created', by: tess }, 'Created by Tess Lund'],
      [{ kind: 'created' }, 'Created'],
      [{ state: 'Ready for test', handedTo: tess, by: you }, 'Ready for test, handed to Tess Lund'],
      [{ state: 'Active', by: you }, 'Active, you'],
      [{ state: 'Active' }, 'Active'],
      [{ handedTo: you, by: tess }, 'Handed to you'],
      [{ handedTo: no }, 'No one has it'],
      [{ kind: 'step', step: 'Fix', state: 'Implemented' }, 'Fix: Implemented'],
      [{ kind: 'pullOpened', pullRequest: 709 }, 'Pull request 709 opened'],
      [{ kind: 'pullMerged', pullRequest: 705 }, 'Pull request 705 merged'],
    ];
    for (const [e, text] of said) expect(eventText(event(e))).toBe(text);
  });

  it("drops the number a pull request's title starts with", () => {
    for (const [title, name] of [
      ['#57595 Say who has no supervisor', 'Say who has no supervisor'],
      ['#57595 - Activation check', 'Activation check'],
      ['Fix #57595', 'Fix #57595'],
      ['#57595', '#57595'],
    ])
      expect(pullName({ title: title! })).toBe(name);
  });

  it('says all of a pull request in its tooltip, with when', () => {
    const p = pull({ state: 'merged', title: '#11 Fix the hours', target: 'release/1.2' });
    expect(pullTip({ ...p, at: null }, 0)).toBe('#11 Fix the hours\nShop front, into release/1.2');
    expect(pullTip({ ...p, at: 0 }, 0)).toMatch(/release\/1\.2, merged \d\d:\d\d$/);
    expect(pullTip({ ...p, state: 'draft', at: 0 }, 0)).toMatch(/, opened \d\d:\d\d$/);
  });

  it('says when: the time today, the day before that', () => {
    const noon = new Date(2026, 11, 29, 12).getTime();
    expect(stamp(new Date(2026, 11, 29, 8, 5).getTime(), noon)).toBe('08:05');
    expect(stamp(new Date(2026, 11, 28, 23, 50).getTime(), noon)).toBe('28 Dec');
    expect(stamp(new Date(2025, 10, 24, 9).getTime(), noon)).toBe('24 Nov 2025');
  });
});
