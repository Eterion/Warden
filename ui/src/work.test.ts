import { describe, expect, it } from 'vitest';
import type { Session, WorkEvent, WorkItem, WorkStage } from './api';
import { NOW } from './test/state';
import { chat, event, openedItem, pull, step, time, workItem as item } from './test/work';
import {
  eventWords,
  groupsOf,
  holderOf,
  holds,
  hoursParts,
  hoursWords,
  howLong,
  isLong,
  itemHours,
  matches,
  needYou,
  pullName,
  pullTip,
  saidOf,
  sorted,
  stageHours,
  stagesOf,
  stamp,
  stepHours,
  stepText,
  tabOf,
  whole,
} from './work';

const MIN = 60_000;
const HOUR = 60 * MIN;
const DAY = 24 * HOUR;
/** Who has an item, with these chats about. */
const among =
  (chats: Session[] = []) =>
  (i: WorkItem) =>
    holderOf(
      i,
      chats.filter((s) => s.workItems.includes(i.id)),
    );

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
    const by = (g: 'stage' | 'kind' | 'who') =>
      groupsOf(items, g, among()).map((x) => [x.name, x.items.map((i) => i.id)]);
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

  it('puts what needs the user first however it is grouped, the longest wait on top', () => {
    const items = [
      item({ id: 1, stage: 'build' }),
      item({ id: 2, stage: 'test', mine: false }),
      item({ id: 3, stage: 'notStarted', mine: false, assignee: null }),
      item({ id: 4, stage: 'build', mine: false }),
      item({ id: 5, stage: 'test' }),
    ];
    const chats = [
      chat({ workItems: [2], state: 'waiting', waitingSince: NOW - 5 * MIN }),
      // One works on it too, and another waits longer.
      chat({ workItems: [3], state: 'working' }),
      chat({ workItems: [3], state: 'waiting', waitingSince: NOW - 9 * MIN }),
      chat({ workItems: [4], state: 'working' }),
      chat({ workItems: [5], state: 'working', provider: 'codex' }),
      // It has done its turn: the item is the user's own again.
      chat({ workItems: [1], state: 'idle' }),
      chat({ workItems: [1], state: 'working', source: 'list' }),
    ];
    const by = (g: 'stage' | 'who') => groupsOf(items, g, among(chats)).map((x) => [x.name, x.items.map((i) => i.id)]);
    expect(by('stage')).toEqual([
      ['Needs you', [3, 2]],
      ['Build', [1, 4]],
      ['Test', [5]],
    ]);
    expect(by('who')).toEqual([
      ['Needs you', [3, 2]],
      ['You', [1]],
      ['Claude', [4]],
      ['Codex', [5]],
    ]);
    expect(needYou(chats)).toBe(2);
    expect(needYou([])).toBe(0);
  });

  it('says who has an item now, and why', () => {
    const tess = item({ mine: false });
    expect(holderOf(tess, [])).toMatchObject({ name: 'Tess Lund', you: false, works: null, waits: null });
    expect(holds(holderOf(tess, []))).toBe('');
    const works = holderOf(tess, [chat({ provider: 'codex', name: '1 fix' })]);
    expect(works).toMatchObject({ name: 'Codex', you: false, works: 'codex', waits: null });
    expect(holds(works)).toBe('Works on it in “1 fix”.');
    const waits = holderOf(tess, [chat(), chat({ state: 'waiting', name: '1 fix', doing: 'Asks to run a command' })]);
    expect(waits).toMatchObject({ name: 'You', you: true, works: null, waits: NOW - 12 * MIN });
    expect(holds(waits)).toBe('“1 fix” asks to run a command.');
    const said = (h: typeof waits) => whole(tess, NOW, h).split('\n').slice(2);
    expect(said(waits)).toEqual(['Assigned to Tess Lund', 'Waits for you for 12 min: “1 fix” asks to run a command.']);
    expect(said(works)).toEqual(['Assigned to Tess Lund', 'Codex: Works on it in “1 fix”.']);
  });

  it('finds an item by every word, in its number, title, type, state or who has it', () => {
    const it = item({ id: 4110, title: 'The bill is wrong', typeName: 'Bug', state: 'Active' });
    for (const q of ['4110', 'BILL', 'bug wrong', 'active you'])
      expect(matches(q, saidOf(it, among()(it))), q).toBe(true);
    for (const q of ['4111', 'bill tess']) expect(matches(q, saidOf(it, among()(it))), q).toBe(false);
    // Claude works on it, and it is still the user's.
    const works = saidOf(it, holderOf(it, [chat()]));
    expect(matches('claude', works) && matches('you', works)).toBe(true);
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
    expect(whole(it, NOW, among()(it)).split('\n')).toEqual([
      'Tip',
      'Bug 7, Active',
      'Assigned to you',
      '2 open tasks of yours',
    ]);
    const nobody = item({ mine: false, assignee: null });
    expect(whole(nobody, NOW, among()(nobody))).toMatch(/Assigned to no one$/);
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

  it('compares a step with its estimate once it is done, and says at once when it goes over', () => {
    const view = (over: Parameters<typeof step>[0]) => stepHours(step(over));
    const done = { progress: 'done' as const };
    expect(view({ ...done, time: time(120, 90) })).toEqual({ estimate: 2, worked: 1.5, off: -0.5 });
    // Worked out from the figures shown: 1.4 h (84 min) of 2 h (118 min) is 0.6 h under.
    expect(view({ ...done, time: time(118, 84) }).off).toBe(-0.6);
    expect(view({ ...done, time: time(60, 61) }).off).toBe(0);
    expect(view({ time: time(120, 90) }).off).toBeNull();
    expect(view({ time: time(120, 171) }).off).toBe(0.9);
    // Some of its time may be missing: over is still over, under is not known.
    expect(view({ ...done, time: time(120, 90, true) }).off).toBeNull();
    expect(view({ ...done, time: time(120, 171, true) }).off).toBe(0.9);
    expect(view({ ...done, time: time(120) }).off).toBeNull();
    expect(view({ ...done, time: time(null, 90) })).toEqual({ estimate: null, worked: 1.5, off: null });
  });

  it('draws the hours as the parts of a bar, and says them in words', () => {
    const drawn = (estimate: number | null, worked: number | null, progress: 'done' | 'now' = 'done') => {
      const v = stepHours(step({ progress, time: time(estimate, worked) }));
      return [hoursParts(v).map((p) => `${p.kind} ${p.hours}`), hoursWords(v)];
    };
    expect(drawn(120, 90)).toEqual([['actual 1.5', 'under 0.5'], 'estimated 2 h, worked 1.5 h, 0.5 h under']);
    expect(drawn(120, 171)).toEqual([['actual 2', 'over 0.9'], 'estimated 2 h, worked 2.9 h, 0.9 h over']);
    expect(drawn(60, 60)).toEqual([['actual 1'], 'estimated 1 h, worked 1 h, as estimated']);
    expect(drawn(90, 35, 'now')).toEqual([['actual 0.6', 'estimate 0.9'], 'estimated 1.5 h, worked 0.6 h']);
    expect(drawn(60, null, 'now')).toEqual([['estimate 1'], 'estimated 1 h']);
    expect(drawn(null, 1, 'now')).toEqual([[], 'worked <0.1 h']);
    expect(drawn(null, null)).toEqual([[], '']);
    expect(stepText(step({ time: time(60, 30) }), true)).toBe(
      'Fix\nTask 2, Active\nYou\nEstimated 1 h, worked 0.5 h\nOpens in Azure DevOps',
    );
    expect(stepText(step(), false)).toBe('Fix\nTask 2, Active\nYou');
  });

  it("adds up an item's hours, comparing them only when every step has an estimate and all time was counted", () => {
    const done = { progress: 'done' as const };
    const plan = step({ ...done, id: 2, name: 'Analysis', stage: 'plan', time: time(60, 42) });
    const fix = step({ ...done, id: 3, time: time(120, 171) });
    const test = step({ ...done, id: 4, name: 'Test', stage: 'test', time: time(60, 30) });
    const of = (...steps: ReturnType<typeof step>[]) => itemHours(openedItem({ steps }));
    expect(of(plan, fix, test)).toMatchObject({ estimate: 4, off: 0.1, left: null, part: null, partial: false });
    // Under way: what is left, or by how much it is over already.
    const now = { ...test, progress: 'now' as const };
    expect(of(plan, now)).toMatchObject({ estimate: 2, off: null, left: 0.8 });
    expect(of(fix, { ...now, time: time(30) })).toMatchObject({ estimate: 2.5, off: 0.4, left: null });
    // One step without an estimate: the two cannot be compared.
    expect(of(plan, fix, { ...test, time: time(null, 30) })).toMatchObject({
      estimate: 3,
      off: null,
      left: null,
      part: { estimated: 2, steps: 3 },
    });
    // Some time may be missing: neither under nor left.
    expect(of({ ...plan, time: time(60, 42, true) })).toMatchObject({ off: null, left: null, partial: true });
    expect(of(plan, { ...test, time: time(60) })).toMatchObject({ off: null, left: null, partial: false });
    // The time on the item itself counts, and its own estimate goes before those of its steps.
    const own = openedItem({ steps: [plan], time: time(null, 30) });
    expect(itemHours(own)).toMatchObject({ estimate: 1, worked: 1.2, itself: 0.5, off: 0.2 });
    expect(itemHours({ ...own, time: time(180, 30) })).toMatchObject({ estimate: 3, off: -1.8, part: null });
    // Without steps it is done once it is released.
    const alone = openedItem({ time: time(120, 60) });
    expect(itemHours(alone)).toMatchObject({ worked: 1, itself: null, off: null, left: 1 });
    expect(itemHours({ ...alone, stage: 'release' })).toMatchObject({ off: -1, left: null });
    expect(itemHours(openedItem())).toMatchObject({ estimate: null, worked: null, partial: false });
    // A stage is its steps together.
    const two = stagesOf(openedItem({ steps: [fix, { ...fix, id: 5, time: time(60, 30) }] }), 0)[0]!;
    expect(stageHours(two)).toMatchObject({ estimate: 3, off: 0.4 });
  });

  it('says what happened in a few words', () => {
    const you = { name: 'Ada Berg', mine: true };
    const tess = { name: 'Tess Lund', mine: false };
    const no = { name: null, mine: false };
    const said: [Partial<WorkEvent>, string, string, string][] = [
      [{ kind: 'created', by: tess }, 'Created', 'by Tess Lund', ''],
      [{ kind: 'created' }, 'Created', '', ''],
      [{ state: 'Ready for test', handedTo: tess, by: you }, 'Ready for test', '', 'Handed to Tess Lund'],
      [{ state: 'Active', by: you }, 'Active', '', 'By you'],
      [{ state: 'Active' }, 'Active', '', ''],
      [{ handedTo: you, by: tess }, 'Handed to you', '', ''],
      [{ handedTo: no }, 'No one has it', '', ''],
      [{ kind: 'step', step: 'Fix', state: 'Implemented' }, 'Fix', 'implemented', ''],
      [{ kind: 'pullOpened', pullRequest: 709 }, 'Pull request 709', 'opened', ''],
      [{ kind: 'pullMerged', pullRequest: 705 }, 'Pull request 705', 'merged', ''],
    ];
    for (const [e, what, how, more] of said) expect(eventWords(event(e))).toEqual({ what, how, more });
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
