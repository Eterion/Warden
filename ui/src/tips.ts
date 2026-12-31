// What the tooltips' cards say, as parts for TipCard.vue to lay out. A card says only what is not in sight where it
// opens, what goes on first; null says there is nothing to add, and nothing is drawn. Screen readers hear the tooltip's
// whole text instead (WTooltip.vue).
import type {
  Account,
  Provider,
  Session,
  State,
  WorkEvent,
  WorkItem,
  WorkKind,
  WorkPull,
  WorkStage,
  WorkStep,
} from './api';
import { distance, whenText, workGoesTo, type Level, type LimitView } from './format';
import { paceText, type Pace } from './pace';
import { sessionName, shownState, type Point, type Shown } from './sessions';
import {
  PULL_STATE,
  eventMore,
  eventWords,
  hours,
  howLong,
  offWords,
  pullName,
  pullsText,
  stamp,
  stepHours,
  whoName,
  type Holder,
} from './work';

interface Stage {
  stage: WorkStage;
  state: string;
}

/** A name before a value, with what draws the value: a mark, a stage's dot, a tone; `sub` follows it. */
export interface TipRow {
  label: string;
  value: string;
  sub?: string;
  kind?: WorkKind;
  provider?: Provider;
  stage?: WorkStage;
  who?: { name: string | null; you: boolean };
  state?: Shown;
  tone?: 'attn' | 'ok' | 'danger';
}

/** An account in Warden's order. */
export interface TipLine {
  provider: Provider;
  name: string;
  value: string;
  tag?: string;
  attn?: boolean;
  strong?: boolean;
}

export interface Tip {
  /** Above the title: what it is, by its mark and number, and where it stands. */
  over?: { kind?: WorkKind; pull?: WorkPull['state']; text: string; stage?: Stage };
  title?: string;
  /** Beside the title, at its right. */
  beside?: string;
  /** What goes on in it now. */
  now?: { state: Shown; text: string; since: string };
  text?: string;
  /** `pace`: up to where it is heading, drawn pale. */
  bar?: { used: number; pace?: number; level: Level | 'idle'; mark?: number; ends: [string, string] };
  /** How full the earlier weeks were, oldest first. */
  weeks?: number[];
  order?: TipLine[];
  rows?: TipRow[];
  foot?: string;
  /** A click opens it in Azure DevOps. */
  opens?: boolean;
}

/** Whether an element shows all it says: it is drawn, and nothing of it is cut short. */
export function inFull(el: Element | null | undefined): boolean {
  return el instanceof HTMLElement && el.offsetWidth > 0 && el.scrollWidth <= el.clientWidth;
}

const cap = (t: string) => t.replace(/^./, (c) => c.toUpperCase());
const lower = (t: string) => t.replace(/^./, (c) => c.toLowerCase());

/**
 * Who gets the work: Warden's order, with the account that has it now and a reset to use first marked, then what main
 * keeps. `said`: where it opens already says who gets it and why.
 */
export function workTip(
  state: Pick<State, 'delegation' | 'main' | 'accounts'>,
  now: number,
  said: boolean,
): Tip | null {
  const goes = workGoesTo(state, now);
  if (!goes) return null;
  const { delegation: d, main } = state;
  const working = d.mainWorksItself ? 'main' : d.delegated?.accountId;
  const order = d.order.flatMap((r): TipLine[] => {
    const a = r.accountId === 'main' ? main : state.accounts.find((x) => x.id === r.accountId);
    if (!a) return [];
    const first = d.suggestedReset?.accountId === r.accountId;
    let value: string;
    if (r.reset) value = r.deadline === null ? 'A limit reset' : `Reset ends ${whenText(r.deadline, now)}`;
    else if (r.deadline === null) value = 'No weekly limit';
    else value = r.estimated ? 'Not known yet' : `In ${distance(r.deadline, now)}`;
    const strong = r.accountId === working;
    return [
      {
        provider: a.provider,
        name: a.label,
        value,
        tag: first ? 'Use first' : strong ? 'Gets work' : undefined,
        attn: first,
        strong,
      },
    ];
  });
  const { configured, kept } = d.reserve;
  let text: string | undefined;
  if (d.why === 'mainUnknown' && main) text = `${main.label}'s usage is unknown until Warden is signed in to it.`;
  else if (!order.length) text = 'No account has room in its week and 5-hour window now.';
  return {
    title: said ? undefined : `${goes.lead} ${goes.account.label}${goes.rest}`,
    text,
    order: order.length ? order : undefined,
    foot: main && configured ? `${main.label} keeps ${kept ? `${kept}%` : 'none'} of its week for you` : undefined,
  };
}

/** An account's week: where it is heading, how full the earlier ones were, and what main keeps of its for the user. */
export function weekTip(
  a: Pick<Account, 'label' | 'earlierWeeks'>,
  week: LimitView,
  pace: Pace | null,
  handOffAt: number | undefined,
  now: number,
): Tip {
  return {
    title: `${a.label}'s week`,
    beside: cap(week.reset),
    text: pace ? paceText(pace, 'week', now) : undefined,
    bar: {
      used: week.percent,
      pace: pace?.end,
      level: week.level,
      mark: handOffAt,
      ends: [week.used, handOffAt === undefined ? '' : `${100 - handOffAt}% kept for you`],
    },
    weeks: a.earlierWeeks,
    foot: handOffAt === undefined ? undefined : `Takes delegated work up to ${handOffAt}%`,
  };
}

/** An account in the collapsed sidebar, where it is only its mark. */
export function accountTip(a: Pick<Account, 'label'>, week: LimitView | null, idle: boolean, busy: boolean): Tip {
  return {
    title: a.label,
    beside: busy ? 'Working' : undefined,
    text: week ? undefined : 'Weekly limit not read yet',
    bar: week
      ? { used: week.percent, level: idle ? 'idle' : week.level, ends: [week.used, cap(week.reset)] }
      : undefined,
  };
}

/** A login that has expired, with its last reading's age; on its weekly bar, how full the earlier weeks were too. */
export const idleTip = (age: string, weeks?: number[]): Tip => ({
  title: 'Login is idle',
  beside: age,
  text: 'The reading still counts. The login renews by itself when the account next works.',
  weeks,
});

/** An item by its type, number, title and state. */
export const nameTip = (item: Pick<WorkItem, 'kind' | 'typeName' | 'id' | 'title'> & Partial<Stage>): Tip => ({
  over: {
    kind: item.kind,
    text: `${item.typeName} ${item.id}`,
    stage: item.stage && item.state ? { stage: item.stage, state: item.state } : undefined,
  },
  title: item.title,
});

/** What an item's row shows in full. */
export interface ItemSeen {
  title: boolean;
  state: boolean;
  who: boolean;
  /** What it is in; it stands above it in a tree. */
  parent: boolean;
  tasks: boolean;
  pulls: boolean;
}

/** An item in a list: what goes on in it now, then what its row cuts short or leaves out. */
export function itemTip(item: WorkItem, now: number, has: Holder, parent: WorkItem | null, seen: ItemSeen): Tip | null {
  const { chat, waits } = has;
  const rows: TipRow[] = [];
  if (!seen.state) {
    const sub = item.since === null ? undefined : `for ${howLong(item.since, now)}`;
    rows.push({ label: 'State', value: item.state, stage: item.stage, sub });
  }
  if (parent && !seen.parent) rows.push({ label: 'In', kind: parent.kind, value: parent.title });
  // While a chat has it, the row names who the chat waits for or whose it is, not whose item it is.
  if (!seen.who || (chat && !item.mine))
    rows.push({ label: 'Assigned', who: { name: item.assignee, you: item.mine }, value: whoName(item) });
  if (item.tasks && !seen.tasks) rows.push({ label: 'Your tasks', value: `${item.tasks} open` });
  if (item.pullsWaiting && !seen.pulls) rows.push({ label: 'On it', value: pullsText(item.pullsWaiting) });
  if (seen.title && !chat && !rows.length) return null;
  return {
    over: { kind: item.kind, text: `${item.typeName} ${item.id}` },
    title: seen.title ? undefined : item.title,
    now: chat
      ? {
          state: shownState(chat),
          text: waits === null ? `${has.name}: ${lower(chat.doing)}` : cap(chat.doing),
          since: `${sessionName(chat)}, ${waits === null ? howLong(chat.startedAt, now) : `waits ${howLong(waits, now)}`}`,
        }
      : undefined,
    rows,
  };
}

/** What a session's line shows in full. */
export interface ChatSeen {
  name: boolean;
  item: boolean;
  doing: boolean;
  account: boolean;
}

/** A session in a list: the item it is for, what its line cuts short, and the end of its ID. `time`: what its time says. */
export function chatTip(
  s: Session,
  items: WorkItem[],
  account: { label: string; signedIn: string | null },
  seen: ChatSeen,
  time: { label: string; value: string } | null = null,
): Tip | null {
  const one = items.length === 1 ? items[0]! : null;
  const doing = seen.doing || !s.doing;
  if (items.length < 2 && seen.name && doing && seen.account && (!one || seen.item) && !time) return null;
  const rows: TipRow[] = [];
  if (one && !seen.name) rows.push({ label: 'Chat', value: sessionName(s) });
  if (!doing) rows.push({ label: 'Now', state: shownState(s), value: cap(s.doing) });
  if (!one) items.forEach((i, k) => rows.push({ label: k ? '' : 'For', kind: i.kind, value: i.title }));
  if (!seen.account)
    rows.push({
      label: 'Account',
      provider: s.provider,
      value: account.signedIn ?? account.label,
      tone: account.signedIn ? 'attn' : undefined,
    });
  if (time) rows.push(time);
  return {
    ...(one ? nameTip(one) : { title: sessionName(s) }),
    rows,
    foot: `${s.project ? `${s.project}, ` : ''}ID ${s.id.slice(-8)}`,
  };
}

/** A session's subagents, so many of each type. */
export function subagentsTip(s: Pick<Session, 'subagents'>): Tip {
  const types = new Map<string, number>();
  for (const { type } of s.subagents) types.set(type, (types.get(type) ?? 0) + 1);
  const n = s.subagents.length;
  return {
    title: `${n} ${n === 1 ? 'subagent' : 'subagents'}`,
    rows: [...types].map(([label, count]) => ({ label, value: String(count) })),
  };
}

export function stepTip(s: WorkStep, opens: boolean): Tip {
  const h = stepHours(s);
  const rows: TipRow[] = [
    { label: 'State', value: s.state, stage: s.stage },
    { label: 'Assigned', who: { name: s.assignee, you: s.mine }, value: whoName(s) },
  ];
  if (h.estimate !== null) rows.push({ label: 'Estimate', value: hours(h.estimate) });
  if (h.worked !== null)
    rows.push({
      label: 'Actual',
      value: hours(h.worked),
      sub: h.off === null ? undefined : lower(offWords(h.off)),
      tone: h.off ? (h.off > 0 ? 'danger' : 'ok') : undefined,
    });
  return { over: { kind: s.kind, text: `${s.typeName} ${s.id}` }, title: s.title, rows, opens };
}

export function pullCard(p: WorkPull, now: number, opens: boolean): Tip {
  const sub = p.at === null ? undefined : `${p.state === 'merged' ? '' : 'opened '}${stamp(p.at, now)}`;
  return {
    over: { pull: p.state, text: `Pull request ${p.id}` },
    title: pullName(p),
    rows: [
      { label: 'State', value: PULL_STATE[p.state].name, sub },
      { label: 'Into', value: p.target },
      { label: 'Repository', value: p.repository },
    ],
    opens,
  };
}

/** Something that happened to an item: its line in full, the pull request's own name, who did it and when. */
export function eventTip(e: WorkEvent, pull: WorkPull | null, now: number, opens: boolean): Tip {
  const { state, text } = eventWords(e, pull);
  const { name, by, when } = eventMore(e, pull, now);
  return {
    title: (state ?? '') + text,
    text: name ?? undefined,
    rows: [...(by ? [{ label: 'By', value: by === 'you' ? 'You' : by }] : []), { label: 'When', value: when }],
    opens,
  };
}

/** How an item's actual time is counted. */
export const actualTip = (): Tip => ({
  title: 'Actual',
  rows: [
    { label: 'Counts', value: 'Time Claude and Codex worked, each chat on its own' },
    { label: 'Leaves out', value: 'Time they waited for you' },
  ],
});

/** Why a share of the computer's memory can be more than what is in it. */
export const shareTip = (): Tip => ({
  title: 'Can read a little high',
  text: 'When memory is short, Windows moves part of it to disk. Warden still counts that part.',
});

/** An account's last two hours, as its small chart draws them. */
export function sparkTip(points: Point[]): Tip {
  const most = Math.max(0, ...points.map((p) => p.working));
  const waits = points.filter((p) => p.waited).length;
  if (!most && !waits) return { title: 'Last 2 hours', text: 'Nothing worked' };
  return {
    title: 'Last 2 hours',
    rows: [
      { label: 'Working now', value: String(points.at(-1)?.working ?? 0) },
      { label: 'Most at once', value: String(most) },
      {
        label: 'Waited for you',
        value: waits === 0 ? 'Never' : waits === 1 ? 'Once' : `${waits} times`,
        tone: waits ? 'attn' : undefined,
      },
    ],
  };
}

/** Why an account is not in step with main, each reason by what it is about. */
export function syncTip(p: NonNullable<Account['syncProblem']>): Tip {
  const both = p.instructions !== null && p.instructions === p.skills;
  const reasons = both
    ? [['Both', p.skills]]
    : [
        ['Instructions', p.instructions],
        ['Skills', p.skills],
      ];
  return {
    rows: [...reasons, ['Watching', p.watch]].flatMap(([label, value]) => (label && value ? [{ label, value }] : [])),
  };
}

const WHEN = /^(Use) (?:this skill |it )?(for|when(?:ever)?|if)\s+/i;
const NOT = /^(?:Not|Don't use (?:this skill |it )?) ?(for|when|if)\s+/i;

/** Two sentences of a skill's description up to this many characters, else only the first: about four lines. */
const SKILL_TEXT = 200;

/**
 * A skill: what it does, then when to use it and when not, where its description says so in sentences of their own.
 * `seen`: its name and line are in full where it opens, so a card with nothing more is not drawn.
 */
export function skillTip(name: string, line: string, description: string, seen: boolean): Tip | null {
  const sentences = description.split(/(?<=[.!?])\s+(?=[A-Z])/).filter(Boolean);
  const part = (at: RegExp, word: string): TipRow[] => {
    const said = sentences.find((s) => at.test(s));
    if (!said) return [];
    const how = /for/i.test(at.exec(said)!.at(-1)!) ? 'for' : 'when';
    return [{ label: `${word} ${how}`, value: cap(said.replace(at, '').replace(/\.$/, '')) }];
  };
  const does = sentences.filter((s) => !WHEN.test(s) && !NOT.test(s));
  const two = does.slice(0, 2).join(' ');
  const text = (two.length > SKILL_TEXT ? does[0] : two) || line;
  const rows = [...part(WHEN, 'Use'), ...part(NOT, 'Not')];
  const plain = (t: string) => t.trim().replace(/\.$/, '');
  if (seen && !rows.length && plain(text ?? '') === plain(line)) return null;
  return { title: `/${name}`, text: text || undefined, rows };
}
