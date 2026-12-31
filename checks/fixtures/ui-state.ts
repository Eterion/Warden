// Made-up states for the rendered accessibility check and its screenshots: the UI is served by `vite preview`
// with this standing in for the local server's API (docs/api.md). No real account is read.

import type {
  Account,
  Bin,
  Candidate,
  DevOps,
  DevOpsItem,
  News,
  NewsItem,
  OpenedItem,
  Session,
  State,
  WorkEvent,
  WorkItem,
  WorkPull,
  WorkStep,
} from '../../ui/src/api.ts';

const MIN = 60_000;
const HOUR = 60 * MIN;
const HOME = '%USERPROFILE%';

function account(a: Partial<Account> & Pick<Account, 'id' | 'label' | 'provider' | 'folder'>): Account {
  return {
    enabled: true,
    sameAsMain: false,
    identity: null,
    identityChange: null,
    usage: null,
    usageError: null,
    resets: [],
    earlierWeeks: [],
    hooks: 'installed',
    syncProblem: null,
    ...a,
  };
}

export function normalState(now: number): State {
  const accounts: Account[] = [
    account({
      id: 'main',
      label: 'Main',
      provider: 'claude',
      folder: `${HOME}\\.claude`,
      identity: { email: 'sam@example.com', organization: 'Example Ltd' },
      usage: {
        readAt: now - 1 * MIN,
        fiveHour: { usedPercent: 61, resetsAt: now + 2 * HOUR + 10 * MIN },
        weekly: { usedPercent: 34, resetsAt: now + 3 * 24 * HOUR },
        perModelWeekly: [],
        extra: { enabled: true, usedCredits: 1240, monthlyLimit: 5000, usedPercent: 24.8 },
      },
      earlierWeeks: [72, 91, 64, 100, 83, 58],
    }),
    account({
      id: 'a2',
      label: 'Second',
      provider: 'claude',
      folder: `${HOME}\\.warden\\claude-second`,
      identity: { email: 'sam.second@example.com', organization: 'Example Ltd' },
      usage: {
        readAt: now - 3 * HOUR,
        fiveHour: { usedPercent: 72, resetsAt: now + 40 * MIN },
        weekly: { usedPercent: 83, resetsAt: now + 26 * HOUR },
        perModelWeekly: [],
        extra: { enabled: false, usedCredits: null, monthlyLimit: null, usedPercent: null },
      },
      usageError: { kind: 'loginExpired' },
      earlierWeeks: [100, 94, 0],
    }),
    account({
      id: 'a3',
      label: 'Codex',
      provider: 'codex',
      folder: `${HOME}\\.warden\\codex-work`,
      identity: { email: 'sam@example.com', organization: null },
      identityChange: { now: { email: 'sam@home.example', organization: null }, knownAccountId: 'a4' },
      usageError: { kind: 'identityChanged' },
      hooks: 'notTrusted',
      usage: {
        readAt: now - 20 * MIN,
        fiveHour: null,
        weekly: { usedPercent: 12, resetsAt: now + 5 * 24 * HOUR },
        perModelWeekly: [],
        extra: null,
      },
    }),
    account({
      id: 'a4',
      label: 'Codex personal',
      provider: 'codex',
      folder: `${HOME}\\.warden\\codex-personal`,
      enabled: false,
      identity: { email: 'sam@home.example', organization: 'Plus' },
      hooks: 'notInstalled',
    }),
  ];
  return {
    hooksOff: false,
    version: '0.1.0',
    setupDone: true,
    dataDir: `${HOME}\\AppData\\Roaming\\Warden`,
    logDir: `${HOME}\\AppData\\Roaming\\Warden\\logs`,
    settings: {
      reserve: 25,
      usageIntervalMin: 5,
      theme: 'system',
      accent: 'blue',
      keepInTray: false,
      workHours: null,
      resetWarningDays: 3,
      showQuietSessions: true,
      pageTransitions: true,
      hiddenResetAccounts: [],
      soonestResetOnly: false,
      memoryScale: 'sessions',
      memoryFilter: { hiddenAccounts: [], showLeft: true, showWarden: false },
    },
    accounts: accounts.slice(1),
    main: { ...accounts[0]!, signIn: { state: 'signedIn', email: accounts[0]!.identity?.email ?? null } },
    problems: [],
    lastRead: now - 1 * MIN,
    revision: 1,
    homeDir: HOME,
    delegation: {
      // Second's week resets first (Codex is signed in as someone else): the work goes there, then to main.
      mainWorksItself: false,
      delegated: { accountId: 'a2' },
      why: 'soonest',
      // 25% kept shrinks with 3 of 7 days left before main's reset: 11% (main takes work up to 89%).
      handOffAt: 89,
      reserve: {
        configured: 25,
        kept: 11,
        resetsAt: now + 3 * 24 * HOUR,
        workHours: false,
        leftMin: 3 * 24 * 60,
        weekMin: 7 * 24 * 60,
      },
      order: [
        { accountId: 'a2', deadline: now + 26 * HOUR, estimated: false, reset: false, canWork: true },
        { accountId: 'main', deadline: now + 3 * 24 * HOUR, estimated: false, reset: false, canWork: true },
      ],
      suggestedReset: null,
    },
    routeTool: `${HOME}\\AppData\\Local\\Warden\\warden.exe`,
    sessions: sessions(now),
    activity: activity(now),
    desktop: null,
    update: null,
    updateCheck: null,
    skills: [
      {
        name: 'deploy',
        line: 'Build, test and ship the site, then watch it for errors',
        description: 'Build, test and ship the site, then watch it for errors. Asks before anything goes live.',
      },
      {
        name: 'standup',
        line: "Yesterday's work from git and the calendar, ready to paste into the team's morning thread",
        description:
          "Collects yesterday's commits, reviews and meetings and writes them up as three short lines for the team's morning thread.",
      },
    ],
    news: { unseen: 3, checking: false, checkedAt: now - 2 * HOUR, pickedAt: now - 2 * HOUR },
    devops: null,
  };
}

/** The local day `days` from now, as yyyy-MM-dd. */
function dayFrom(now: number, days: number): string {
  const t = new Date(now + days * 24 * HOUR);
  return `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, '0')}-${String(t.getDate()).padStart(2, '0')}`;
}

/**
 * News: 'picked' as on a normal day; 'plain' when nothing could be picked, so the changelog itself shows and why;
 * 'none' before the first check.
 */
export function newsState(now: number, kind: 'picked' | 'plain' | 'none'): News {
  const DAY = 24 * HOUR;
  const item = (i: Partial<NewsItem> & Pick<NewsItem, 'entry' | 'provider' | 'title'>, days: number): NewsItem => ({
    at: now - days * DAY,
    addedAt: now - (days < 2 ? 2 * HOUR : days * DAY),
    text: null,
    command: null,
    by: null,
    ...i,
  });
  const entry = (id: string, provider: 'claude' | 'codex', days: number, title: string, summary: string | null) => ({
    id,
    provider,
    at: now - days * DAY,
    title,
    summary,
  });
  const picked = kind === 'picked';
  return {
    checkedAt: kind === 'none' ? null : now - 2 * HOUR,
    seenAt: kind === 'none' ? null : now - DAY,
    problem: kind === 'plain' ? 'No Claude account besides main has room to pick now.' : null,
    pickFailed: kind === 'plain',
    picks: picked
      ? [
          item(
            {
              entry: 'claude/auto-mode-needs-an-update',
              provider: 'claude',
              title: 'Update Claude Code to keep auto mode',
              text: 'Auto mode stops in versions older than 3.2.0, in delegated runs too. You have 3.1.4.',
              command: 'claude update',
              by: dayFrom(now, 40),
            },
            5,
          ),
          item(
            {
              entry: 'codex/github-release-1',
              provider: 'codex',
              title: 'Set the effort for a single Codex run',
              text: 'codex exec and codex review now take the effort as an option, so a quick check can cost less than a full review.',
              command: 'codex exec --effort low',
            },
            0,
          ),
          item(
            {
              entry: 'claude-code/v3.2.1',
              provider: 'claude',
              title: 'One session can now run 64 subagents at once',
              text: 'The limit was 20. Set your own if big fan-outs fill the memory.',
              command: 'CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS',
            },
            7,
          ),
        ]
      : [],
    also: picked
      ? [
          item(
            {
              entry: 'codex/github-release-1',
              provider: 'codex',
              title: 'Start a new session or open settings while a turn is running, without stopping it',
            },
            0,
          ),
          item(
            { entry: 'claude/projects-message', provider: 'claude', title: 'Projects can now message each other' },
            2,
          ),
        ]
      : [],
    tips: picked
      ? [
          item(
            {
              entry: 'claude-code/v3.2.1',
              provider: 'claude',
              title: '/changelog',
              text: 'Lists what changed in Claude Code since your last update.',
              command: '/changelog',
            },
            7,
          ),
          item(
            {
              entry: 'codex/github-release-1',
              provider: 'codex',
              title: 'Settings while a turn is running',
              text: 'Codex opens them without stopping the turn.',
              command: '/settings',
            },
            1,
          ),
        ]
      : [],
    entries:
      kind === 'none'
        ? []
        : [
            entry('codex/github-release-1', 'codex', 0, 'Codex CLI 1.4.0', 'Set the effort of a single run.'),
            entry('claude/projects-message', 'claude', 2, 'Projects can message each other', null),
            entry(
              'claude/auto-mode-needs-an-update',
              'claude',
              5,
              'Auto mode soon needs a newer Claude Code',
              'In 40 days auto mode stops in versions older than 3.2.0, in the CLI and in scripts, whatever starts them and wherever they run.',
            ),
            entry('claude-code/v3.2.1', 'claude', 7, 'Claude Code 3.2.1', 'Added /changelog.'),
          ],
    versions: [
      {
        provider: 'claude',
        installed: kind === 'plain' ? null : '3.1.4',
        lastRun: false,
        newest: kind === 'none' ? null : '3.2.1',
      },
      { provider: 'codex', installed: '1.4.0', lastRun: true, newest: kind === 'none' ? null : '1.4.0' },
    ],
  };
}

function session(s: Partial<Session> & Pick<Session, 'id' | 'accountId' | 'state' | 'doing'>): Session {
  return {
    parentId: null,
    provider: 'claude',
    project: null,
    name: null,
    startedAt: 0,
    lastEventAt: 0,
    endedAt: null,
    subagents: [],
    signedInAs: null,
    source: 'hook',
    waitingSince: null,
    workItems: [],
    // Main's own Claude chats are the app's; the ones on the other accounts were started from them.
    inApp: s.accountId === 'main' && s.provider !== 'codex' && s.source !== 'list',
    ...s,
  };
}

/**
 * Sessions on the accounts in use: one waits for you, three work, one is idle, one has just ended, and one is seen only
 * in a CLI's list (its state not known).
 */
function sessions(now: number): Session[] {
  return [
    session({
      id: 's1',
      accountId: 'main',
      state: 'working',
      doing: 'Editing files',
      project: 'warden',
      name: 'Overview design',
      startedAt: now - 38 * MIN,
    }),
    session({
      id: 's2',
      accountId: 'main',
      state: 'idle',
      doing: 'Waiting for your next message',
      project: 'notes',
      name: 'Status skill',
      startedAt: now - 62 * MIN,
    }),
    session({
      id: 's3',
      accountId: 'a2',
      state: 'working',
      doing: 'Running commands',
      project: 'shop',
      name: '55402 performance admin',
      startedAt: now - 134 * MIN,
      subagents: [{ type: 'Explore' }, { type: 'general-purpose' }],
    }),
    session({
      id: 's4',
      accountId: 'a2',
      state: 'working',
      doing: 'Reading files',
      project: 'shop',
      name: 'Admin operations',
      startedAt: now - 51 * MIN,
      subagents: [{ type: 'Explore' }],
    }),
    session({
      id: 's5',
      accountId: 'a3',
      provider: 'codex',
      state: 'waiting',
      doing: 'Asks to run a command',
      project: 'design-kit',
      name: 'Fix review comments',
      startedAt: now - 12 * MIN,
      signedInAs: 'sam@home.example',
    }),
    session({
      id: 's6',
      accountId: 'a3',
      provider: 'codex',
      state: 'done',
      doing: 'Ended',
      project: 'design-kit',
      name: 'Lint fixes',
      startedAt: now - 30 * MIN,
      signedInAs: 'sam@home.example',
      endedAt: now - 4 * MIN,
    }),
    session({
      id: 's7',
      accountId: 'main',
      state: 'idle',
      doing: 'Seen in the session list, no status hook',
      project: 'scratch',
      name: 'Release notes',
      startedAt: now - 9 * MIN,
      lastEventAt: now - 9 * MIN,
      source: 'list',
    }),
  ];
}

/** Two hours of activity, oldest first: sessions working per 5-minute bin, and the bins where one started waiting. */
function track(now: number, working: number[], waited: number[] = []): Bin[] {
  const bin = 5 * MIN;
  const end = now - (now % bin);
  return working.map((w, k) => ({
    at: end - (working.length - 1 - k) * bin,
    working: w,
    last: w,
    waited: waited.includes(k),
  }));
}

function activity(now: number): State['activity'] {
  return [
    { accountId: 'main', bins: track(now, [0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1]) },
    {
      accountId: 'a2',
      bins: track(now, [1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2], [8]),
    },
    {
      accountId: 'a3',
      bins: track(now, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0, 0, 1, 1, 0, 0], [22]),
    },
  ];
}

/**
 * The desktop app: Keep running in the tray on, Start with Windows off. No account has spent extra usage (Main's is
 * on, with nothing spent), so the Overview shows no Extra usage column.
 */
export function desktopState(now: number): State {
  const s = normalState(now);
  const accounts = s.accounts.map((a) =>
    a.usage?.extra ? { ...a, usage: { ...a.usage, extra: { ...a.usage.extra, usedCredits: 0, usedPercent: 0 } } } : a,
  );
  const main = s.main?.usage?.extra
    ? { ...s.main, usage: { ...s.main.usage, extra: { ...s.main.usage.extra, usedCredits: 0, usedPercent: 0 } } }
    : s.main;
  return {
    ...s,
    main,
    accounts,
    settings: { ...s.settings, keepInTray: true },
    desktop: { startWithWindows: false },
    updateCheck: { checking: false, checkedAt: now - 3 * 60_000, problem: null },
  };
}

/** First run: main is fixed, Warden is not signed in for its usage yet; only Warden accounts are chosen. */
export function setupState(now: number): State {
  const s = normalState(now);
  const main = s.main && { ...s.main, usage: null, signIn: { state: 'signedOut' as const, email: null } };
  return { ...s, main, setupDone: false, accounts: [], lastRead: null, sessions: [], activity: [] };
}

export const candidates: Candidate[] = [
  {
    provider: 'claude',
    folder: `${HOME}\\.warden\\claude-second`,
    label: 'Second',
    identity: { email: 'sam.second@example.com', organization: 'Example Ltd' },
    signedIn: true,
    known: false,
  },
  {
    provider: 'codex',
    folder: `${HOME}\\.warden\\codex-work`,
    label: 'Codex',
    identity: { email: 'sam@example.com', organization: 'Plus' },
    signedIn: true,
    known: false,
  },
  {
    provider: 'codex',
    folder: `${HOME}\\.codex-old`,
    label: 'Codex old',
    identity: null,
    signedIn: false,
    known: false,
  },
];

/** Five folders found at first run, for setup at the window's smallest size. */
export const fiveCandidates: Candidate[] = [
  ...candidates,
  {
    provider: 'claude',
    folder: `${HOME}\\.warden\\claude-review`,
    label: 'Review',
    identity: { email: 'sam.review@example.com', organization: 'Example Ltd' },
    signedIn: true,
    known: false,
  },
  {
    provider: 'claude',
    folder: `${HOME}\\.warden\\claude-spare`,
    label: 'Spare',
    identity: { email: 'sam.spare@example.com', organization: 'Example Ltd' },
    signedIn: true,
    known: false,
  },
];

/**
 * Settings › Accounts with one account in each Hooks state: main installed, Second missing, Codex not trusted, Codex
 * personal switched off with none, and a switched-off account whose hook is still there.
 */
export function hooksState(state: State): void {
  const second = state.accounts.find((a) => a.id === 'a2')!;
  second.hooks = 'notInstalled';
  state.accounts.push(
    account({
      id: 'a5',
      label: 'Claude old',
      provider: 'claude',
      folder: `${HOME}\\.claude-old`,
      enabled: false,
      identity: { email: 'sam.old@example.com', organization: 'Example Ltd' },
      hooks: 'installed',
    }),
  );
}

/**
 * Settings › Accounts with one of each problem: on main, the Claude app missing, main's usage unknown, its folder
 * signed in as someone else, a hook missing and the Claude CLI missing; on the others, an account signed out with its
 * hook missing, a changed sign-in with its hook not trusted, one signed in as main's account, and an old Codex CLI.
 */
export function problemsState(state: State): void {
  state.problems = [
    { kind: 'claudeAppMissing' },
    { kind: 'cliMissing', provider: 'claude', name: 'claude' },
    { kind: 'cliTooOld', provider: 'codex', name: 'codex', version: '0.1.0', needed: '1.0.0' },
  ];
  if (state.main) {
    state.main.signIn = { state: 'signedOut', email: null };
    state.main.identityChange = { now: { email: 'sam@home.example', organization: null }, knownAccountId: null };
    state.main.hooks = 'notInstalled';
  }
  const second = state.accounts.find((a) => a.id === 'a2')!;
  second.usageError = { kind: 'signedOut' };
  second.hooks = 'notInstalled';
  state.accounts.push(
    account({
      id: 'a5',
      label: 'Claude spare',
      provider: 'claude',
      folder: `${HOME}\\.warden\\claude-spare`,
      identity: { email: 'sam@example.com', organization: 'Example Ltd' },
      sameAsMain: true,
    }),
  );
}

/**
 * Settings › Accounts with accounts that could not be kept in step with main's instructions and skills: Second's
 * CLAUDE.md is a link; the Codex account's block is not whole and it has a skill of its own with the name of one of
 * main's; and Codex personal, switched off, still has a skill copy Warden could not take out.
 */
export function syncProblemState(state: State): void {
  const second = state.accounts.find((a) => a.id === 'a2')!;
  second.syncProblem = {
    removal: false,
    watch: null,
    instructions: 'CLAUDE.md is a link; Warden writes nothing through one.',
    skills: null,
  };
  const codex = state.accounts.find((a) => a.id === 'a3')!;
  codex.syncProblem = {
    removal: false,
    watch: null,
    instructions:
      "Warden's block in AGENTS.md is not whole (one start line, then one end line, <!-- /Warden -->); put it right or take it out by hand.",
    skills: 'The account has its own skill named timelog; Warden left it alone.',
  };
  const personal = state.accounts.find((a) => a.id === 'a4')!;
  personal.syncProblem = {
    removal: true,
    watch: null,
    instructions: null,
    skills: 'Warden could not remove its copy of the skill timelog (permission denied).',
  };
}

/**
 * The sessions as a tree: two main sessions, the first with a Claude child on Second and a Codex child waiting for
 * you, and a session on Second whose parent is gone, at the top level.
 */
export function treeState(now: number): State {
  const s = normalState(now);
  const byId = new Map(s.sessions.map((x) => [x.id, x]));
  byId.get('s3')!.parentId = 's1';
  byId.get('s5')!.parentId = 's1';
  byId.get('s4')!.parentId = 'a-session-that-has-ended';
  s.sessions = s.sessions.filter((x) => x.id !== 's6');
  return s;
}

/** A session whose Doing now is longer than its column: main's idle session using an MCP server with a long name. */
export function longDoingState(state: State): void {
  const s2 = state.sessions.find((x) => x.id === 's2')!;
  s2.state = 'working';
  s2.doing = 'Using azure devops work items and pipelines';
}

/**
 * The sessions tree with ended and not-known sessions hidden: Codex's ended session started a session on Second, so
 * it stays as its faded parent; the not-known one is left out.
 */
export function quietHiddenState(now: number): State {
  const s = normalState(now);
  s.settings.showQuietSessions = false;
  const byId = new Map(s.sessions.map((x) => [x.id, x]));
  byId.get('s3')!.parentId = 's1';
  byId.get('s5')!.parentId = 's1';
  byId.get('s4')!.parentId = 's6';
  return s;
}

/**
 * The Overview with limit resets: main's Claude resets (two full resets, one of them inside the warning days, and a
 * 5-hour reset), Codex has two, one of them next year; a switched-off account's are not shown.
 */
export function resetsState(now: number): State {
  const s = healthyState(now);
  const day = 24 * HOUR;
  const nextYear = new Date(new Date(now).getFullYear() + 1, 2, 9, 23, 0).getTime();
  if (s.main) {
    s.main = {
      ...s.main,
      resets: [
        { id: 'grant-full', title: 'Full reset', expiresAt: now + 2 * day },
        { id: 'grant-session', title: '5-hour reset', expiresAt: now + 6 * day },
        { id: 'grant-later', title: 'Full reset', expiresAt: now + 12 * day },
      ],
    };
  }
  s.accounts = s.accounts.map((a) =>
    a.id === 'a3'
      ? {
          ...a,
          resets: [
            { id: 'credit-1', title: 'Full reset (Weekly + 5 hr)', expiresAt: now + 9 * day },
            { id: 'credit-2', title: null, expiresAt: nextYear },
          ],
        }
      : a.id === 'a4'
        ? { ...a, resets: [{ id: 'credit-3', title: 'Full reset (Weekly + 5 hr)', expiresAt: now + 2 * day }] }
        : a,
  );
  return s;
}

/**
 * A limit reset to use: main has used 94% of its week, and its Full reset expires in 2 days, before its week resets in
 * 3 and before Second's in 4. Warden suggests it (the status bar in amber, the row marked) and sends work to Second
 * meanwhile.
 */
export function resetSuggestedState(now: number): State {
  const s = resetsState(now);
  const day = 24 * HOUR;
  if (s.main?.usage?.weekly) s.main.usage.weekly.usedPercent = 94;
  for (const a of s.accounts) if (a.id === 'a2' && a.usage?.weekly) a.usage.weekly.resetsAt = now + 4 * day;
  s.delegation = {
    mainWorksItself: false,
    delegated: { accountId: 'a2' },
    why: 'mainKeeps',
    handOffAt: s.delegation.handOffAt,
    reserve: s.delegation.reserve,
    order: [
      { accountId: 'main', deadline: now + 2 * day, estimated: false, reset: true, canWork: false },
      { accountId: 'a2', deadline: now + 4 * day, estimated: false, reset: false, canWork: true },
    ],
    suggestedReset: { accountId: 'main', resetId: 'grant-full', title: 'Full reset', expiresAt: now + 2 * day },
  };
  return s;
}

/** Settings › Accounts with all well: no changed sign-in, every wanted hook in place, every reading current. */
export function healthyState(now: number): State {
  const s = normalState(now);
  s.accounts = s.accounts.map((a) =>
    a.id === 'a3'
      ? { ...a, identityChange: null, usageError: null, hooks: 'installed' }
      : a.id === 'a2'
        ? { ...a, usageError: null }
        : a,
  );
  s.sessions = s.sessions.map((x) => ({ ...x, signedInAs: null }));
  return s;
}

// ---- Memory ----

const GIB_KIB = 1024 * 1024;

/** A smooth made-up rise and fall between 0 and 1. */
function wave(t: number, period: number, phase: number): number {
  return 0.5 + 0.5 * Math.sin((t / period + phase) * 2 * Math.PI);
}

/** A local date as yyyy-MM-dd. */
export function localDay(at: number): string {
  const d = new Date(at);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;
}

/** The days before today the Memory fixtures have recordings on. */
export function memoryDays(now: number): string[] {
  return [4, 2, 1].map((back) => localDay(now - back * 24 * HOUR)).concat(localDay(now));
}

/**
 * A made-up day of memory (`GET /api/memory/day`): main, Second and Codex working through it, a switched-off and a removed Codex account and
 * one Claude account since removed, a session signed in as someone else in the morning, a process Second left running,
 * Warden itself, and Warden closed over lunch: every colour the chart has. `quiet`: today with only Warden itself, no
 * AI session. `high`: the computer above 90% in use. `short`: a day recorded only from 00:05 to 00:50, so the
 * chart spans its first hour.
 */
export function memoryDay(
  date: string,
  now: number,
  variant: 'busy' | 'quiet' | 'high' | 'short' = 'busy',
  longParent = false,
): unknown {
  const quiet = variant === 'quiet';
  const today = date === localDay(now);
  const days = memoryDays(now);
  if (!days.includes(date))
    return {
      date,
      today,
      days,
      series: [],
      minutes: [],
      gaps: [],
      summary: {
        first: null,
        last: null,
        computerTotal: null,
        now: null,
        nowShare: null,
        peak: null,
        peakAt: null,
        peakShare: null,
        series: [],
      },
    };
  const seed = Number(date.slice(-2));
  const s = (
    series: number,
    kind: string,
    accountId: string | null,
    label: string | null,
    provider: string | null,
  ) => ({
    series,
    kind,
    provider,
    accountId,
    account: label,
    sessionId: kind === 'warden' ? null : `memory-${series === 4 ? 2 : series}`,
    parentSessionId: series === 2 || series === 4 ? 'memory-1' : null,
    name:
      (series === 1 && longParent
        ? 'Memory page layout and its smaller window accessibility checks'
        : series === 10
          ? 'Update the fixtures'
          : ['Memory page', 'Review the chart', 'Check the build', 'Review the chart'][series - 1]) ??
      (kind === 'warden' ? null : `Memory run ${series}`),
    project: kind === 'warden' ? null : 'Warden',
  });
  const series = quiet
    ? [s(5, 'warden', null, null, null)]
    : [
        s(1, 'session', 'main', 'Main', 'claude'),
        s(2, 'session', 'a2', 'Second', 'claude'),
        s(3, 'session', 'a3', 'Codex', 'codex'),
        s(4, 'left', 'a2', 'Second', 'claude'),
        s(5, 'warden', null, null, null),
        s(6, 'session', 'gone', 'Old account', 'claude'),
        s(7, 'other-sign-in', null, null, 'claude'),
        s(8, 'session', 'a4', 'Codex personal', 'codex'),
        s(9, 'session', 'gone-codex', 'Old Codex', 'codex'),
        s(10, 'session', 'main', 'Main', 'claude'),
      ];
  // Each series runs part of the day: [series, from, to, its highest in GB].
  const runs: [number, number, number, number][] = quiet
    ? [[5, 480, 900, 0.012]]
    : variant === 'short'
      ? [
          [1, 5, 50, 1.4],
          [3, 20, 50, 0.8],
          [5, 5, 50, 0.012],
        ]
      : [
          [1, 480, 900, 1.6],
          [2, 570, 840, 1.2],
          [3, 780, 900, 0.9],
          [4, 840, 900, 0.4],
          [5, 480, 900, 0.012],
          [6, 510, 660, 0.6],
          [7, 600, 700, 0.5],
          [8, 790, 900, 0.5],
          [9, 810, 880, 0.4],
          [10, 510, 790, 0.6],
        ];
  const [start, end] = variant === 'short' ? [5, 50] : [480, 900];
  const gaps = variant === 'short' ? [] : [{ from: 720, to: 760 }];
  const minutes = [];
  for (let m = start; m < end; m++) {
    if (gaps.some((g) => m >= g.from && m < g.to)) continue;
    const pairs: [number, number][] = [];
    for (const [n, from, to, gb] of runs)
      if (m >= from && m < to)
        pairs.push([n, Math.round(gb * GIB_KIB * (0.35 + 0.65 * wave(m + seed * 13, 47 + n * 11, n / 7)))]);
    const sum = pairs.filter(([n]) => n !== 5).reduce((a, [, v]) => a + v, 0);
    const used = Math.round((variant === 'high' ? 29 : 14 + 3 * wave(m, 180, 0.2)) * GIB_KIB + sum);
    minutes.push({ m, total: 32 * GIB_KIB, used, sum, s: pairs });
  }
  const last = minutes[minutes.length - 1]!;
  return {
    date,
    today,
    days,
    series,
    minutes,
    gaps,
    summary: {
      first: start,
      last: last.m,
      computerTotal: 32 * GIB_KIB,
      now: today ? last.sum : null,
      nowShare: null,
      peak: null,
      peakAt: null,
      peakShare: null,
      series: [],
    },
  };
}

/**
 * The chats beside those items: two wait for you, on an item in test and on one not started; two work, a Claude and a
 * Codex one; one is idle; and three belong to no item.
 */
export function devopsChats(now: number): Session[] {
  const MIN = 60_000;
  const chat = (
    s: Partial<Session> & Pick<Session, 'id' | 'accountId' | 'state' | 'doing' | 'name'>,
    minutes: number,
  ) => session({ project: 'shop-front', startedAt: now - minutes * MIN, lastEventAt: now, ...s });
  return [
    chat(
      {
        id: 'd1',
        accountId: 'main',
        state: 'waiting',
        doing: 'Asks to run a command',
        name: '4120 holidays',
        waitingSince: now - 12 * MIN,
        workItems: [4120],
      },
      95,
    ),
    chat(
      {
        id: 'd2',
        parentId: 'd1',
        accountId: 'a2',
        state: 'working',
        doing: 'Reading files',
        name: 'Check the opening hours of both restaurants',
        workItems: [4120],
      },
      9,
    ),
    chat(
      {
        id: 'd3',
        accountId: 'main',
        state: 'waiting',
        doing: 'Asks you a question',
        name: '#4130 accents in search',
        waitingSince: now - 3 * MIN,
        workItems: [4130],
      },
      20,
    ),
    chat(
      {
        id: 'd4',
        accountId: 'main',
        state: 'working',
        doing: 'Editing files',
        name: '4110 split the bill',
        workItems: [4110],
        subagents: [{ type: 'Explore' }],
      },
      41,
    ),
    chat(
      {
        id: 'd5',
        provider: 'codex',
        accountId: 'a3',
        state: 'working',
        doing: 'Running a command',
        name: '4115 allergies',
        workItems: [4115],
      },
      130,
    ),
    chat(
      {
        id: 'd6',
        accountId: 'main',
        state: 'idle',
        doing: 'Waiting for your next message',
        name: '4101 deposit',
        workItems: [4101],
      },
      200,
    ),
    chat(
      {
        id: 'd7',
        accountId: 'main',
        state: 'waiting',
        doing: 'Asks you a question',
        name: 'Weekly report for both restaurants',
        project: 'reports',
        waitingSince: now - 55 * MIN,
      },
      70,
    ),
    chat(
      { id: 'd8', accountId: 'main', state: 'idle', doing: 'Waiting for your next message', name: 'Tidy the checks' },
      320,
    ),
    chat(
      { id: 'd9', accountId: 'a2', state: 'done', doing: 'Ended', name: 'Release notes', endedAt: now - 4 * MIN },
      33,
    ),
  ];
}

/** More of them on one item: a second one waits for you, two more work, one of them Codex's, and three are quiet. */
export function manyChats(now: number): Session[] {
  const MIN = 60_000;
  const chat = (s: Partial<Session> & Pick<Session, 'id' | 'state' | 'doing' | 'name'>, minutes: number) =>
    session({
      accountId: 'main',
      project: 'shop-front',
      startedAt: now - minutes * MIN,
      lastEventAt: now,
      workItems: [4120],
      ...s,
    });
  return [
    ...devopsChats(now),
    chat(
      {
        id: 'e1',
        state: 'waiting',
        doing: 'Asks you a question',
        name: '4120 which holidays count',
        waitingSince: now - 4 * MIN,
      },
      18,
    ),
    chat(
      {
        id: 'e2',
        state: 'working',
        doing: 'Editing files',
        name: '4120 fix the printed menu',
        subagents: [{ type: 'Explore' }],
      },
      52,
    ),
    chat(
      {
        id: 'e3',
        provider: 'codex',
        accountId: 'a3',
        state: 'working',
        doing: 'Running a command',
        name: '4120 review',
      },
      17,
    ),
    chat({ id: 'e4', state: 'idle', doing: 'Waiting for your next message', name: '4120 plan' }, 240),
    chat({ id: 'e5', state: 'done', doing: 'Ended', name: '4120 analysis', endedAt: now - 9 * MIN }, 300),
    chat({ id: 'e6', state: 'done', doing: 'Ended', name: '4120 first try', endedAt: now - 7 * MIN }, 410),
  ];
}

/** On the Overview, with those: one started by another on an item of its own, one for two items, one that has ended. */
export function overviewChats(now: number): Session[] {
  const MIN = 60_000;
  const chat = (s: Partial<Session> & Pick<Session, 'id' | 'state' | 'doing' | 'name'>, minutes: number) =>
    session({ accountId: 'main', project: 'shop-front', startedAt: now - minutes * MIN, lastEventAt: now, ...s });
  return [
    ...devopsChats(now),
    chat(
      {
        id: 'd10',
        parentId: 'd4',
        accountId: 'a2',
        state: 'working',
        doing: 'Reading files',
        name: '4116 look at the menu',
        workItems: [4116],
      },
      6,
    ),
    chat(
      {
        id: 'd11',
        state: 'idle',
        doing: 'Waiting for your next message',
        name: '4102 and 4140 printed texts',
        workItems: [4102, 4140],
      },
      75,
    ),
    chat(
      {
        id: 'd12',
        state: 'done',
        doing: 'Ended',
        name: 'fix the printed bill',
        endedAt: now - 2 * MIN,
        workItems: [4140],
      },
      48,
    ),
  ];
}

/** What each of the DevOps page's items is in. */
const PARENT: Record<number, number> = {
  4101: 4090,
  4104: 4101,
  4105: 4101,
  4106: 4101,
  4107: 4101,
  4110: 4095,
  4115: 4095,
  4118: 4090,
  4120: 4090,
  4121: 4090,
  4124: 4115,
  4131: 4095,
  4140: 4091,
  4143: 4091,
  4160: 4091,
  41021: 4102,
  41041: 4104,
  41042: 4104,
  41101: 4110,
  41102: 4110,
};

/**
 * The DevOps page's items: 'read' as on a normal day; 'refused' once DevOps no longer takes the token, the last items
 * still there; 'none' while nothing is open.
 */
export function devopsState(now: number, kind: 'read' | 'refused' | 'none'): DevOps {
  const DAY = 24 * HOUR;
  const item = (
    id: number,
    kind: WorkItem['kind'],
    stage: WorkItem['stage'],
    state: string,
    title: string,
    assignee: string | null,
    /** Hours ago: since when in this state, and last changed. */
    since: number,
    changed = since,
    tasks = 0,
    pullsWaiting = 0,
  ): WorkItem => ({
    id,
    kind,
    typeName: {
      bug: 'Bug',
      glitch: 'Glitch',
      feature: 'Feature',
      story: 'User Story',
      task: 'Task',
      release: 'Release',
      support: 'Support',
      other: 'Decision',
    }[kind],
    title,
    state,
    stage,
    assignee,
    mine: assignee === 'Ada Berg',
    since: now - since * HOUR,
    changedAt: now - changed * HOUR,
    parent: PARENT[id] ?? null,
    tasks,
    pullsWaiting,
  });
  const items = [
    item(
      4104,
      'story',
      'build',
      'Development in Progress',
      'Take the deposit with the booking form',
      'Ada Berg',
      26,
      2,
      2,
    ),
    item(
      4105,
      'story',
      'test',
      'Ready for test',
      'Give the deposit back when a guest cancels in time',
      'Tess Lund',
      50,
    ),
    item(4106, 'story', 'notStarted', 'New', 'Say in the email that the deposit is paid', 'Ada Berg', 90),
    item(4107, 'story', 'notStarted', 'New', 'Show the deposits in the daily report', 'Ada Berg', 90),
    item(4118, 'task', 'build', 'Active', 'Write the release notes', 'Ada Berg', 70),
    item(4119, 'support', 'build', 'Active', 'Move the old bookings of the riverside restaurant', 'Ada Berg', 8),
    item(4101, 'feature', 'plan', 'In Discovery', 'Let guests pay a deposit when they book a table', 'Ada Berg', 50, 3),
    item(
      4102,
      'feature',
      'plan',
      'Ready for Development',
      'Show the kitchen how long each order has waited',
      'Milan Ode',
      130,
      20,
      1,
    ),
    item(
      4110,
      'bug',
      'build',
      'Active',
      'The bill is wrong when two people split a bottle of wine',
      'Ada Berg',
      5,
      1,
      2,
    ),
    item(
      4115,
      'story',
      'build',
      'Development in Progress',
      'Waiters see allergies on the order before they send it to the kitchen, also for guests who only sit at the bar',
      'Ada Berg',
      250,
      7,
    ),
    item(4124, 'glitch', 'build', 'Active', 'The allergy icon is missing on a split order', 'Ada Berg', 28),
    item(4116, 'bug', 'build', 'Implemented', 'The menu forgets its language after a restart', 'Ada Berg', 22),
    item(4117, 'task', 'build', 'Active', 'Update the packages of the booking page', 'Ada Berg', 30),
    item(4120, 'bug', 'test', 'Ready for test', 'Opening hours on holidays show the day before', 'Tess Lund', 270, 100),
    item(
      4121,
      'bug',
      'test',
      'Testing in progress',
      'A table booked twice within a second shows only once',
      'Tess Lund',
      0.3,
    ),
    item(4122, 'story', 'test', 'Ready for test', "Print the day's bookings on one page", null, 60),
    item(4130, 'bug', 'notStarted', 'New', 'Search does not find dishes with an accent in their name', 'Ada Berg', 40),
    item(4131, 'story', 'notStarted', 'New', "Remember a guest's favourite table", 'Ada Berg', 200),
    item(4133, 'other', 'notStarted', 'New', 'Which printer the kitchen gets', 'Ada Berg', 60),
    item(4132, 'support', 'notStarted', 'New', "Export last year's bookings for the accountant", 'Ada Berg', 18),
    item(4140, 'bug', 'release', 'Ready for Release', 'The tip is missing from the printed bill', 'Ada Berg', 28, 10),
    item(4143, 'bug', 'release', 'Tested', 'Cancelling a booking sends the email twice', 'Ada Berg', 70),
    // Closed, and here only for the pull requests that still wait.
    item(4160, 'bug', 'release', 'Closed', 'The login page flickers', 'Ada Berg', 9, 9, 0, 2),
  ];
  // What they are in, nobody's to do here.
  const parents = [
    item(4090, 'release', 'notStarted', 'New', 'January maintenance release', 'Milan Ode', 300),
    item(4091, 'release', 'build', 'In Progress', 'December maintenance release', 'Milan Ode', 700),
    item(4095, 'feature', 'build', 'In Development', 'A clearer order screen for waiters', 'Milan Ode', 600),
  ];
  const tasks = [
    item(41021, 'task', 'build', 'Active', 'Agree the wording of the waiting times', 'Ada Berg', 30),
    item(41041, 'task', 'build', 'Active', 'Card field and its messages', 'Ada Berg', 26),
    item(41042, 'task', 'notStarted', 'New', 'Test on a phone', 'Ada Berg', 40),
    item(41101, 'task', 'build', 'Active', 'Round the wine to the cent', 'Ada Berg', 5),
    item(41102, 'task', 'notStarted', 'New', 'Correct the old bills', 'Ada Berg', 30),
  ];
  return {
    readAt: now - (kind === 'refused' ? 3 * DAY : 0),
    problem:
      kind === 'refused'
        ? {
            kind: 'token',
            message: 'DevOps does not take the token. It may be wrong, expired or made for another organisation.',
          }
        : null,
    older: 'ready',
    items: kind === 'none' ? [] : items,
    parents: kind === 'none' ? [] : parents,
    tasks: kind === 'none' ? [] : tasks,
  };
}

/**
 * An item opened on the DevOps page: 'read' with steps, pull requests in every state and activity (4116 has no tasks,
 * and neither has a task);
 * 'refused' when the token may not read pull requests; 'failed' when DevOps did not answer.
 */
export function devopsItemState(now: number, id: number, kind: 'read' | 'refused' | 'failed'): DevOpsItem {
  const { items, parents, tasks } = devopsState(now, 'read');
  const row = [...items, ...parents, ...tasks].find((i) => i.id === id);
  if (!row || kind === 'failed') {
    return {
      readAt: null,
      problem: { kind: 'waiting', message: 'DevOps took too long to answer.' },
      item: null,
      countedSince: null,
    };
  }
  const you = { name: 'Ada Berg', mine: true };
  const tess = { name: 'Tess Lund', mine: false };
  const step = (
    n: number,
    stage: WorkStep['stage'],
    name: string,
    progress: WorkStep['progress'],
    state: string,
    who: typeof you | null = you,
    title = `${name}: ${row.title}`,
  ): WorkStep => ({
    id: id * 10 + n,
    kind: 'task',
    typeName: 'Task',
    name,
    title,
    stage,
    progress,
    state,
    assignee: who?.name ?? null,
    mine: !!who?.mine,
    time: { estimate: times[n - 1]![0], worked: times[n - 1]![1], partial },
  });
  // Minutes estimated and worked. Every step of 4110 has an estimate; the others' last one has none. 4140 is done, 4160
  // was there before Warden began to count, and nobody estimated 4116.
  const partial = id === 4160;
  const times: [number | null, number | null][] = [
    [60, 42],
    [120, 171],
    [60, id === 4120 ? null : 50],
    [90, 35],
    [id === 4110 ? 30 : null, null],
  ];
  const long = 'Check a holiday that falls on a Monday, in both restaurants, with the kitchen closing early';
  const steps = [
    step(1, 'plan', 'Analysis', 'done', 'Closed'),
    step(2, 'build', 'Fix', 'done', 'Implemented'),
    step(3, 'test', 'Test', 'done', 'Closed', tess),
    step(4, 'test', long, 'now', 'Active', tess, `TEST - ${long}`),
    step(5, 'test', 'Check the printed menu', 'todo', 'New', null, 'TEST - Check the printed menu'),
  ];
  const pull = (n: number, state: WorkPull['state'], title: string, target: string, hours: number): WorkPull => ({
    id: 700 + n,
    title,
    state,
    repository: 'Shop front',
    target,
    at: now - hours * HOUR,
  });
  // Four changes: one on its way to production, one that asks for changes, a draft, and one that is there already.
  const holiday = 'Opening hours: take the holiday of the restaurant, not of the country';
  const shown = 'Opening hours: read them for the day shown';
  const pullRequests = [
    pull(9, 'review', `${holiday} (Production)`, 'Production', 2),
    pull(6, 'draft', 'Opening hours: say why a day is closed', 'main', 5),
    pull(8, 'approved', `${holiday} (Staging)`, 'Staging', 26),
    pull(11, 'merged', 'Opening hours in the booking emails', 'env/time', 50),
    pull(7, 'changes', 'Opening hours in the booking emails', 'main', 52),
    pull(4, 'merged', `${shown} (Production)`, 'Production', 60),
    pull(5, 'merged', holiday, 'main', 75),
    pull(3, 'merged', `${shown} (release/12.4)`, 'release/12.4', 80),
    pull(10, 'merged', holiday, 'env/time', 98),
    pull(2, 'merged', shown, 'main', 100),
  ];
  const event = (hours: number, kind: WorkEvent['kind'], over: Partial<WorkEvent> = {}): WorkEvent => ({
    at: now - hours * HOUR,
    kind,
    by: null,
    state: null,
    stage: null,
    progress: null,
    handedTo: null,
    step: null,
    pullRequest: null,
    ...over,
  });
  const activity = [
    event(1.5, 'step', { step: 'Test', state: 'Closed', stage: 'test', progress: 'done' }),
    event(2, 'pullOpened', { by: you, pullRequest: 709 }),
    event(30, 'changed', { by: you, state: 'Ready for test', stage: 'test', handedTo: tess }),
    event(75, 'pullMerged', { by: tess, pullRequest: 705 }),
    event(76, 'step', { step: 'Fix', state: 'Implemented', stage: 'build', progress: 'done' }),
    event(110, 'changed', { by: you, state: 'Development in Progress', stage: 'build' }),
    event(200, 'changed', { by: tess, handedTo: you }),
    event(400 * 24, 'created', { by: tess }),
  ];
  const plain = id === 4116 || row.kind === 'task';
  const item: OpenedItem = {
    id,
    kind: row.kind,
    typeName: row.typeName,
    title: row.title,
    state: row.state,
    stage: row.stage,
    assignee: row.assignee,
    mine: row.mine,
    since: row.since,
    steps: plain ? [] : id === 4140 ? steps.slice(0, 3) : steps,
    pullRequests: plain || kind === 'refused' ? [] : pullRequests,
    morePullRequests: 0,
    pullRequestsRefused: kind === 'refused',
    activity: plain ? activity.slice(-2) : activity,
    time: { estimate: null, worked: plain ? 84 : id === 4120 ? 9 : null, partial },
  };
  return { readAt: now, problem: null, item, countedSince: now - 40 * 24 * HOUR };
}
