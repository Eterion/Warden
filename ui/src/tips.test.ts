import { describe, expect, it } from 'vitest';
import { limitView } from './format';
import { account, NOW, state } from './test/state';
import { chat, pull, step, time, workItem as item } from './test/work';
import {
  accountTip,
  actualTip,
  chatTip,
  idleTip,
  inFull,
  itemTip,
  pullCard,
  shareTip,
  skillTip,
  sparkTip,
  stepTip,
  subagentsTip,
  syncTip,
  weekTip,
  workTip,
  type ChatSeen,
  type ItemSeen,
  type Tip,
} from './tips';
import { holderOf } from './work';

const HOUR = 60 * 60_000;
const DAY = 24 * HOUR;
const ALL: ItemSeen = { title: true, state: true, who: true, parent: true, tasks: true, pulls: true };
const NONE: ItemSeen = { title: false, state: false, who: false, parent: false, tasks: false, pulls: false };
const LINE: ChatSeen = { name: true, item: true, doing: true, account: true };
const rows = (t: Tip | null) => (t?.rows ?? []).map((r) => [r.label, r.value, r.sub].filter(Boolean).join(' '));

describe("an item's card", () => {
  const free = holderOf(item(), []);

  it('is not there while its row shows everything', () => {
    expect(itemTip(item(), NOW, free, null, ALL)).toBeNull();
    expect(itemTip(item({ tasks: 2 }), NOW, free, null, ALL)).toBeNull();
  });

  it('says only what the row cuts short or leaves out', () => {
    const feature = item({ id: 9, kind: 'feature', typeName: 'Feature', title: 'Paying together' });
    const some = itemTip(item(), NOW, free, feature, { ...ALL, parent: false })!;
    expect(some.title).toBeUndefined();
    expect(some.over?.text).toBe('Bug 1');
    expect(rows(some)).toEqual(['In Paying together']);
    const all = itemTip(item({ tasks: 2, pullsWaiting: 1 }), NOW, free, feature, NONE)!;
    expect(all.title).toBe('The bill is wrong');
    expect(rows(all)).toEqual([
      'State Active for 1 min',
      'In Paying together',
      'Assigned You',
      'Your tasks 2 open',
      'On it 1 pull request waits',
    ]);
  });

  it('says first what goes on in it: the chat that works on it, or what one waits for', () => {
    const works = itemTip(item(), NOW, holderOf(item(), [chat()]), null, ALL)!;
    expect(works.now).toEqual({ state: 'working', text: 'Claude: editing files', since: '1 the bill, 30 min' });
    expect(works.rows).toEqual([]);
    const asks = chat({ state: 'waiting', doing: 'asks to run a command' });
    const waits = itemTip(item(), NOW, holderOf(item(), [asks]), null, ALL)!;
    expect(waits.now).toEqual({
      state: 'waiting',
      text: 'Asks to run a command',
      since: '1 the bill, waits 12 min',
    });
  });

  it('says whose it is while the row names the chat on it instead', () => {
    const theirs = item({ mine: false });
    expect(rows(itemTip(theirs, NOW, holderOf(theirs, [chat()]), null, ALL))).toEqual(['Assigned Tess Lund']);
  });
});

describe("a session's card", () => {
  const on = { label: 'Main', signedIn: null };

  it('is not there while its line shows everything', () => {
    expect(chatTip(chat(), [], on, LINE)).toBeNull();
    expect(chatTip(chat(), [], on, { ...LINE, item: false })).toBeNull();
    expect(chatTip(chat(), [item()], on, LINE)).toBeNull();
    // What its time counts is not in sight.
    const time = { label: 'Running for', value: '8m' };
    expect(chatTip(chat(), [], on, LINE, time)!.rows).toEqual([time]);
  });

  it('has its item, what the line cuts short, then where it runs and the end of its ID', () => {
    const tip = chatTip(chat({ id: '7f3c91d4-aaaa-bbbb' }), [item()], on, { ...LINE, item: false })!;
    expect([tip.over?.text, tip.over?.stage?.state, tip.title, tip.foot]).toEqual([
      'Bug 1',
      'Active',
      'The bill is wrong',
      'shop, ID aaa-bbbb',
    ]);
    expect(rows(tip)).toEqual([]);
    const cut = chatTip(chat(), [item()], on, { name: false, item: false, doing: false, account: false });
    expect(rows(cut)).toEqual(['Chat 1 the bill', 'Now Editing files', 'Account Main']);
  });

  it('names every one of several items, and a sign-in that is not the account in amber', () => {
    const two = chatTip(chat(), [item(), item({ id: 2, title: 'The tip is lost' })], on, LINE)!;
    expect(two.title).toBe('1 the bill');
    expect(rows(two)).toEqual(['For The bill is wrong', 'The tip is lost']);
    const other = { label: 'Main', signedIn: 'Signed in as x@example.com' };
    expect(chatTip(chat(), [], other, { ...LINE, account: false })!.rows).toEqual([
      { label: 'Account', provider: 'claude', value: 'Signed in as x@example.com', tone: 'attn' },
    ]);
  });
});

describe('who gets the work', () => {
  const two = () => {
    const st = state([account({ id: 'main', label: 'Main' }), account({ id: 's', label: 'Second' })]);
    st.delegation = {
      ...st.delegation,
      mainWorksItself: false,
      delegated: { accountId: 's' },
      why: 'soonest',
      order: [
        { accountId: 's', deadline: NOW + 2 * DAY, estimated: false, reset: false, canWork: true },
        { accountId: 'main', deadline: NOW + 4 * DAY, estimated: false, reset: false, canWork: true },
      ],
    };
    return st;
  };

  it("has Warden's order with the one that gets it marked, and what main keeps", () => {
    const tip = workTip(two(), NOW, true)!;
    expect(tip.title).toBeUndefined();
    expect(tip.order!.map((l) => [l.name, l.value, l.tag])).toEqual([
      ['Second', 'In 2 days', 'Gets work'],
      ['Main', 'In 4 days', undefined],
    ]);
    expect(tip.foot).toBe('Main keeps 25% of its week for you');
  });

  it('says it in words where nothing beside it does', () => {
    expect(workTip(two(), NOW, false)!.title).toBe('Work goes to Second: its week resets in 2 days');
  });

  it('marks a reset to use first in amber, beside the account that works meanwhile', () => {
    const st = two();
    st.delegation.order[1] = { ...st.delegation.order[1]!, deadline: NOW + DAY, reset: true, canWork: false };
    st.delegation.suggestedReset = { accountId: 'main', resetId: 'r', title: 'Full reset', expiresAt: NOW + DAY };
    expect(workTip(st, NOW, true)!.order!.map((l) => [l.value, l.tag, l.attn])).toEqual([
      ['In 2 days', 'Gets work', false],
      ['Reset ends tomorrow', 'Use first', true],
    ]);
  });

  it('says so when main cannot be read, keeps nothing, or no account has room', () => {
    const st = two();
    st.delegation.why = 'mainUnknown';
    st.delegation.order = [];
    st.delegation.reserve = { ...st.delegation.reserve, kept: 0 };
    const tip = workTip(st, NOW, true)!;
    expect(tip.text).toBe("Main's usage is unknown until Warden is signed in to it.");
    expect(tip.order).toBeUndefined();
    expect(tip.foot).toBe('Main keeps none of its week for you');
    st.delegation.why = 'soonest';
    st.delegation.reserve = { ...st.delegation.reserve, configured: 0 };
    const none = workTip(st, NOW, true)!;
    expect(none.text).toBe('No account has room in its week and 5-hour window now.');
    expect(none.foot).toBeUndefined();
  });
});

describe('the other cards', () => {
  const week = limitView({ usedPercent: 34, resetsAt: null }, NOW);

  it("draws an account's week with where it is heading, the earlier ones and what main keeps", () => {
    const pace = { end: 60, full: null };
    const main = weekTip({ label: 'Main', earlierWeeks: [72, 91] }, week, pace, 89, NOW);
    expect(main.text).toBe("At this week's pace it ends at about 60%.");
    expect(main.bar).toEqual({ used: 34, pace: 60, level: 'low', mark: 89, ends: ['34% used', '11% kept for you'] });
    expect(main.weeks).toEqual([72, 91]);
    expect(main.foot).toBe('Takes delegated work up to 89%');
    const second = weekTip({ label: 'Second', earlierWeeks: [] }, week, null, undefined, NOW);
    expect([second.text, second.bar!.pace, second.bar!.ends, second.foot]).toEqual([
      undefined,
      undefined,
      ['34% used', ''],
      undefined,
    ]);
    expect(idleTip('Read 3 h ago', [72]).weeks).toEqual([72]);
  });

  it("draws an account's week in the collapsed sidebar", () => {
    const idle = accountTip({ label: 'Second' }, week, true, true);
    expect([idle.title, idle.beside, idle.bar!.level]).toEqual(['Second', 'Working', 'idle']);
    expect(accountTip({ label: 'Second' }, null, false, false).text).toBe('Weekly limit not read yet');
  });

  it("compares a step's hours, and says a click opens it in DevOps only when it does", () => {
    const done = step({ progress: 'done', state: 'Closed', time: time(60, 42) });
    const tip = stepTip(done, true);
    expect(rows(tip)).toEqual(['State Closed', 'Assigned You', 'Estimate 1 h', 'Actual 0.7 h 0.3 h under']);
    expect(tip.rows!.at(-1)!.tone).toBe('ok');
    expect(tip.opens).toBe(true);
    expect(stepTip(step(), false).opens).toBe(false);
    expect(pullCard(pull(), NOW, true).over?.text).toMatch(/^Pull request \d+$/);
  });

  it('counts the subagents of each type', () => {
    const tip = subagentsTip({ subagents: [{ type: 'Explore' }, { type: 'Plan' }, { type: 'Explore' }] });
    expect(tip.title).toBe('3 subagents');
    expect(rows(tip)).toEqual(['Explore 2', 'Plan 1']);
  });

  it("sums up an account's last two hours", () => {
    const at = (working: number, waited = false) => ({ working, waited });
    expect(rows(sparkTip([at(0), at(3, true), at(1)]))).toEqual([
      'Working now 1',
      'Most at once 3',
      'Waited for you Once',
    ]);
    expect(sparkTip([at(0), at(0)]).text).toBe('Nothing worked');
  });

  it("splits a skill's description into what it does, when to use it and when not", () => {
    const tip = skillTip(
      'take',
      'Take an item',
      'Take a work item, e.g. a bug, to its end. It stops twice. Then more. Use when the user types /take <id>. Not for a question.',
      true,
    )!;
    expect(tip.title).toBe('/take');
    expect(tip.text).toBe('Take a work item, e.g. a bug, to its end. It stops twice.');
    expect(rows(tip)).toEqual(['Use when The user types /take <id>', 'Not for A question']);
    expect(rows(skillTip('log', '', 'Logs time. Use this skill for "log my time".', true))).toEqual([
      'Use for "log my time"',
    ]);
    expect(skillTip('bare', 'Only a line', '', false)!.text).toBe('Only a line');
    const long = `Takes ${'a very long way '.repeat(12)}round.`;
    expect(skillTip('long', '', `${long} Then stops.`, true)!.text).toBe(long);
  });

  it('has no card for a skill whose line says it all, unless that is cut short', () => {
    expect(skillTip('log', 'Logs time', 'Logs time.', true)).toBeNull();
    expect(skillTip('bare', 'Only a line', '', true)).toBeNull();
    expect(skillTip('log', 'Logs time', 'Logs time.', false)!.text).toBe('Logs time.');
    expect(skillTip('log', 'Logs time', 'Logs time. Asks first.', true)!.text).toBe('Logs time. Asks first.');
  });

  it('explains an idle login, the actual time and the share of the memory in a few words', () => {
    expect(idleTip('Read 2 h ago')).toEqual({
      title: 'Login is idle',
      beside: 'Read 2 h ago',
      text: 'The reading still counts. The login renews by itself when the account next works.',
    });
    expect(rows(actualTip())).toEqual([
      'Counts Time Claude and Codex worked, each chat on its own',
      'Leaves out Time they waited for you',
    ]);
    expect(shareTip()).toEqual({
      title: 'Can read a little high',
      text: 'When memory is short, Windows moves part of it to disk. Warden still counts that part.',
    });
  });

  it('gives each reason an account is not in step with main by what it is about, a shared one once', () => {
    const p = { removal: false, instructions: 'One.', skills: 'Two.', watch: 'Three.' };
    expect(rows(syncTip(p))).toEqual(['Instructions One.', 'Skills Two.', 'Watching Three.']);
    expect(rows(syncTip({ ...p, skills: 'One.', watch: null }))).toEqual(['Both One.']);
    expect(rows(syncTip({ ...p, instructions: null, watch: null }))).toEqual(['Skills Two.']);
  });
});

describe('inFull', () => {
  it('is false for what is hidden, cut short or not there', () => {
    const el = (offsetWidth: number, scrollWidth: number, clientWidth: number) =>
      Object.defineProperties(document.createElement('span'), {
        offsetWidth: { value: offsetWidth },
        scrollWidth: { value: scrollWidth },
        clientWidth: { value: clientWidth },
      });
    expect(inFull(el(80, 80, 80))).toBe(true);
    expect(inFull(el(80, 120, 80))).toBe(false);
    expect(inFull(el(0, 0, 0))).toBe(false);
    expect(inFull(null)).toBe(false);
  });
});
