// Warden's API (docs/api.md). Inside the desktop app it is answered in-process through the app's own `warden` URL
// scheme (no network port); in a browser (development only) it is `/api` on the page's own server.

import { isTauri } from '@tauri-apps/api/core';

export type Provider = 'claude' | 'codex';

export interface Identity {
  email: string;
  organization: string | null;
}

export interface Limit {
  usedPercent: number;
  resetsAt: number | null;
}

export interface Usage {
  readAt: number;
  fiveHour: Limit | null;
  weekly: Limit | null;
  perModelWeekly: { model: string; limit: Limit }[];
  extra: {
    enabled: boolean;
    usedCredits: number | null;
    monthlyLimit: number | null;
    usedPercent: number | null;
  } | null;
}

export type UsageError =
  | { kind: 'signedOut' }
  | { kind: 'loginExpired'; status?: number }
  | { kind: 'identityChanged' }
  | { kind: 'noLogs' }
  | { kind: 'failed'; message: string };

export interface IdentityChange {
  now: Identity | null;
  knownAccountId: string | null;
}

/**
 * A limit reset (Claude's, or a Codex account's banked reset): what using it needs (`null`: it cannot be used until it
 * is read again), its short name, and when it expires (`null`: never). A Claude grant with several resets left lists
 * each with the same id.
 */
export interface Reset {
  id: string | null;
  title: string | null;
  expiresAt: number | null;
}

export interface Account {
  id: string;
  label: string;
  provider: Provider;
  folder: string;
  enabled: boolean;
  sameAsMain: boolean;
  identity: Identity | null;
  identityChange: IdentityChange | null;
  usage: Usage | null;
  usageError: UsageError | null;
  /** Soonest to expire first; empty while signed in as someone else. */
  resets: Reset[];
  /** How full its last weeks were when their limit started over (0 to 100), oldest first, six at most. */
  earlierWeeks: number[];
  hooks: HookSetup;
  /** Why the account could not be brought in step with main's instructions or skills; null while it is (always for main). */
  syncProblem: SyncProblem | null;
}

/**
 * What kept an account from being in step with main: the reason for its instructions, for its skills, or both.
 * `removal`: what failed was taking Warden's copies out (a switched-off account, or one being removed). `watch`: why
 * main's instructions and skills are not watched for changes (on every switched-on Warden account).
 */
export interface SyncProblem {
  removal: boolean;
  instructions: string | null;
  skills: string | null;
  watch: string | null;
}

/** 'notTrusted': Codex only; the hook is in hooks.json but config.toml does not trust all of it yet. */
export type HookSetup = 'installed' | 'notTrusted' | 'notInstalled';

export interface Main extends Account {
  signIn: { state: 'signedIn' | 'signedOut' | 'expired' | 'otherAccount'; email: string | null };
}
export type Problem =
  | { kind: 'claudeAppMissing' }
  | { kind: 'claudeAppSignedOut' }
  | { kind: 'cliMissing'; provider: Provider; name: string }
  | { kind: 'cliTooOld'; provider: Provider; name: string; version: string; needed: string };
export interface Delegation {
  mainWorksItself: boolean;
  delegated: { accountId: string } | null;
  /** Why the work goes where it goes (docs/api.md). */
  why: 'mainSoonest' | 'noOther' | 'soonest' | 'mainKeeps' | 'mainFiveHourFull' | 'mainUnknown';
  /** Main's hand-off point: the whole percent of its week up to which it takes work; the same number decides. */
  handOffAt: number;
  /** The accounts that can take work, main too, soonest deadline first; `deadline` null: no weekly limit. */
  order: { accountId: string; deadline: number | null; estimated: boolean; reset: boolean; canWork: boolean }[];
  /** What main keeps for the user now and why (docs/api.md). */
  reserve: {
    configured: number;
    kept: number;
    resetsAt: number | null;
    workHours: boolean;
    leftMin: number;
    weekMin: number;
  };
  /** A limit reset Warden suggests using; the work goes to the next account until it is used. */
  suggestedReset: { accountId: string; resetId: string; title: string; expiresAt: number } | null;
}

export type Theme = 'system' | 'light' | 'dark';

/** The app's accent: what can be acted on is drawn in it. */
export type Accent = 'blue' | 'teal' | 'orange' | 'rose' | 'graphite';

export type MemoryScale = 'sessions' | 'computer';

export interface MemoryFilter {
  hiddenAccounts: string[];
  showLeft: boolean;
  showWarden: boolean;
}

export interface Settings {
  reserve: number;
  usageIntervalMin: number;
  theme: Theme;
  accent: Accent;
  /** Desktop app: closing the window leaves Warden in the tray. */
  keepInTray: boolean;
  /** The user's usual work hours, or null: every hour counts. */
  workHours: WorkHours | null;
  /** How many days before a limit reset expires it shows as a warning: 1 to 14. */
  resetWarningDays: number;
  /** Whether the Overview's sessions table shows ended and not-known sessions. Set only by its switch there. */
  showQuietSessions: boolean;
  /** Whether switching between pages animates. Defaults to true. */
  pageTransitions: boolean;
  /** Accounts whose limit resets the Overview leaves out (its filter). */
  hiddenResetAccounts: string[];
  /** The Overview shows only each account's soonest limit reset (its filter). */
  soonestResetOnly: boolean;
  memoryScale: MemoryScale;
  memoryFilter: MemoryFilter;
}

/** One window on each work day, in local time: ISO weekdays (1 = Monday), minutes after midnight in steps of 30. */
export interface WorkHours {
  days: number[];
  from: number;
  to: number;
}

/** A change to the settings. `keepInTray` and `startWithWindows` only in the desktop app. */
export type SettingsPatch = Partial<Settings> & { startWithWindows?: boolean };

/** One of the user's own skills: its slash name (without the slash), one line of what it is, its whole description. */
export interface Skill {
  name: string;
  line: string;
  description: string;
}

/** What the state says of News: how many picked items are new since it was last opened, and when it last changed. */
export interface NewsSummary {
  unseen: number;
  checking: boolean;
  checkedAt: number | null;
  pickedAt: number | null;
}

/** One thing picked from a changelog entry (`entry` its id). `by`: the day to act by, yyyy-MM-dd. */
export interface NewsItem {
  entry: string;
  provider: Provider;
  at: number;
  addedAt: number;
  title: string;
  text: string | null;
  /** A command, setting or variable to copy. */
  command: string | null;
  by: string | null;
}

/** One changelog entry. */
export interface NewsEntry {
  id: string;
  provider: Provider;
  at: number;
  title: string;
  summary: string | null;
}

/** An installed CLI's version and the newest its changelog names. `lastRun`: the version its last run had. */
export interface NewsVersion {
  provider: Provider;
  installed: string | null;
  lastRun: boolean;
  newest: string | null;
}

/** `GET /api/news`. */
export interface News {
  checkedAt: number | null;
  /** When News was last opened; what was added since is new. */
  seenAt: number | null;
  /** Why the last check gave no feeds or no picks. */
  problem: string | null;
  /** There was something new to pick from and the last check could not (`problem` says why): the page shows every entry. */
  pickFailed: boolean;
  picks: NewsItem[];
  also: NewsItem[];
  tips: NewsItem[];
  entries: NewsEntry[];
  versions: NewsVersion[];
}

/** Why the DevOps page has nothing new: another token, other names, or nothing to do but wait. */
export interface DevOpsProblem {
  kind: 'token' | 'names' | 'waiting';
  message: string;
}

/** The connection to Azure DevOps, never its token. */
export interface DevOpsSummary {
  organization: string;
  project: string;
  problem: DevOpsProblem | null;
}

/** Where a work item stands, from its state in DevOps. */
export type WorkStage = 'notStarted' | 'plan' | 'build' | 'test' | 'release';
export type WorkKind = 'bug' | 'glitch' | 'feature' | 'story' | 'task' | 'release' | 'support' | 'other';

/** One of the user's open work items. */
export interface WorkItem {
  id: number;
  kind: WorkKind;
  /** The type's and the state's own names in DevOps. */
  typeName: string;
  title: string;
  state: string;
  stage: WorkStage;
  assignee: string | null;
  /** Assigned to the user. */
  mine: boolean;
  /** Since when it has been in this state. */
  since: number | null;
  /** When anything in it last changed. */
  changedAt: number | null;
  /** What it is in: one of the items, the parents or, for a task, the tasks. Null at the top. */
  parent: number | null;
  /** How many of the user's own tasks in it are still to do. */
  tasks: number;
  /** How many of the user's pull requests wait on this closed item, which is here only for them; 0 for an open one. */
  pullsWaiting: number;
}

/** A child item of the open one: a step under its stage. */
export interface WorkStep {
  id: number;
  kind: WorkKind;
  typeName: string;
  /** What it is called under its stage: without the stage's word and what repeats the item's own title. */
  name: string;
  /** Its whole title in DevOps. */
  title: string;
  stage: WorkStage;
  progress: 'done' | 'now' | 'todo';
  state: string;
  assignee: string | null;
  mine: boolean;
  time: WorkTime;
}

/** A pull request linked to the open item or one of its steps. */
export interface WorkPull {
  id: number;
  title: string;
  state: 'draft' | 'review' | 'approved' | 'changes' | 'merged';
  repository: string;
  /** The branch it goes into. */
  target: string;
  /** When it was merged, else opened. */
  at: number | null;
}

export interface WorkWho {
  name: string | null;
  mine: boolean;
}

/** Something that happened to the open item. */
export interface WorkEvent {
  at: number;
  kind: 'created' | 'changed' | 'step' | 'pullOpened' | 'pullMerged';
  /** Null when DevOps does not say. */
  by: WorkWho | null;
  /** The state it, or the step, changed to, and the stage that means. */
  state: string | null;
  stage: WorkStage | null;
  /** How far the step is. */
  progress: WorkStep['progress'] | null;
  handedTo: WorkWho | null;
  step: string | null;
  pullRequest: number | null;
}

/** What something was to take in DevOps, and how long chats worked on it, in minutes. */
export interface WorkTime {
  estimate: number | null;
  /** For an item, without what is on its steps; null: none counted. */
  worked: number | null;
  /** It was there before Warden began to count: some of the time may be missing. */
  partial: boolean;
}

export interface OpenedItem {
  id: number;
  kind: WorkKind;
  typeName: string;
  title: string;
  state: string;
  stage: WorkStage;
  assignee: string | null;
  mine: boolean;
  since: number | null;
  steps: WorkStep[];
  /** The newest first, without the abandoned ones. */
  pullRequests: WorkPull[];
  /** How many older ones were not read. */
  morePullRequests: number;
  /** The token may not read pull requests. */
  pullRequestsRefused: boolean;
  /** The newest first. */
  activity: WorkEvent[];
  time: WorkTime;
}

/** `GET /api/devops/items/{id}`: one item of the list. */
export interface DevOpsItem {
  readAt: number | null;
  problem: DevOpsProblem | null;
  /** As last read; null while it never was. */
  item: OpenedItem | null;
  /** Since when the time is counted. */
  countedSince: number | null;
}

/** `GET /api/devops`. */
export interface DevOps {
  readAt: number | null;
  problem: DevOpsProblem | null;
  items: WorkItem[];
  /** What the items are in, as far as it is not among them. */
  parents: WorkItem[];
  /** The user's tasks still to do in the items. */
  tasks: WorkItem[];
  /** Items the user handed on and nobody has changed for half a year: here, still to be asked for, or not found. */
  older: 'ready' | 'wanted' | 'failed';
}

export interface State {
  hooksOff: boolean;
  version: string;
  setupDone: boolean;
  dataDir: string;
  /** The rolling log files' folder, inside the data folder. */
  logDir: string;
  settings: Settings;
  accounts: Account[];
  main: Main | null;
  problems: Problem[];
  lastRead: number | null;
  revision: number;
  homeDir: string | null;
  delegation: Delegation;
  /** The warden.exe the hooks run; null when not found beside the server. */
  routeTool: string | null;
  sessions: Session[];
  activity: { accountId: string; bins: Bin[] }[];
  /** Present only in the desktop app. */
  desktop: { startWithWindows: boolean } | null;
  /** A newer Warden the desktop app found; null when there is nothing newer and in the demo in the browser. */
  update: Update | null;
  /** How looking for one goes; null where this Warden does not update itself (a development build, the demo). */
  updateCheck: UpdateCheck | null;
  /** Main's own skills, by name. */
  skills: Skill[];
  news: NewsSummary;
  /** Null while DevOps is not connected. */
  devops: DevOpsSummary | null;
}

/** A newer Warden: downloading (`downloaded` the percent done, null before it starts) or ready to install. */
export interface Update {
  version: string;
  downloaded: number | null;
  ready: boolean;
}

/** Whether Warden looks for a newer one now, when a look last got its answer, and what went wrong at the last one: the
 * look itself, or the download of what it found. */
export interface UpdateCheck {
  checking: boolean;
  checkedAt: number | null;
  problem: 'look' | 'download' | null;
}

export interface Candidate {
  provider: Provider;
  folder: string;
  label: string;
  identity: Identity | null;
  signedIn: boolean;
  known: boolean;
}

/** An error the server answered, with its plain sentence. */
export class ApiError extends Error {
  readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.status = status;
  }
}

/** Where the desktop app's window reaches its own `warden` scheme (WebView2 serves app schemes as `http://<scheme>.localhost`). */
export const DESKTOP_ORIGIN = 'http://warden.localhost';

/** The address of an API path (`/api/...`) where the page runs: the desktop app's own scheme, or the page's server. */
export function apiUrl(path: string): string {
  return isTauri() ? DESKTOP_ORIGIN + path : path;
}

async function request<T>(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  const init: RequestInit = { method, signal };
  if (body !== undefined) {
    init.headers = { 'Content-Type': 'application/json' };
    init.body = JSON.stringify(body);
  }
  const res = await fetch(apiUrl(path), init);
  const data: unknown = await res.json().catch(() => null);
  if (!res.ok) {
    const message = (data as { error?: string } | null)?.error ?? `Warden answered ${res.status}.`;
    throw new ApiError(res.status, message);
  }
  return data as T;
}

export const api = {
  state: () => request<State>('GET', '/api/state'),
  stateAfter: (revision: number, signal: AbortSignal) =>
    request<State>('GET', `/api/state/wait?since=${revision}`, undefined, signal),
  refresh: () => request<State>('POST', '/api/usage/refresh'),
  settings: (patch: SettingsPatch) => request<State>('PUT', '/api/settings', patch),
  scanTools: () => request<State>('POST', '/api/tools/scan'),
  candidates: () => request<Candidate[]>('GET', '/api/setup/candidates'),
  finishSetup: (accounts: { provider: Provider; folder: string; label: string }[], skip = false) =>
    request<State>('POST', '/api/setup', { accounts, skip }),
  restartSetup: () => request<State>('POST', '/api/setup/restart'),
  addExisting: (provider: Provider, folder: string, label: string) =>
    request<State>('POST', '/api/accounts', { provider, folder, label }),
  addNew: (provider: Provider, label: string) => request<State>('POST', '/api/accounts/new', { provider, label }),
  update: (id: string, patch: { label?: string; enabled?: boolean }) =>
    request<State>('PATCH', `/api/accounts/${encodeURIComponent(id)}`, patch),
  acceptIdentity: (id: string) =>
    request<State>('POST', `/api/accounts/${encodeURIComponent(id)}/identity`, { action: 'accept' }),
  remove: (id: string) => request<State>('DELETE', `/api/accounts/${encodeURIComponent(id)}`),
  renameMain: (label: string) => request<State>('PATCH', '/api/main', { label }),
  signInMain: () => request<State>('POST', '/api/main/sign-in'),
  signIn: (id: string) => request<State>('POST', '/api/accounts/' + encodeURIComponent(id) + '/sign-in'),
  repairHooks: (id: string) => request<State>('POST', '/api/accounts/' + encodeURIComponent(id) + '/hooks/repair'),
  syncAccount: (id: string) => request<State>('POST', '/api/accounts/' + encodeURIComponent(id) + '/sync'),
  useReset: (id: string, resetId: string) =>
    request<State>('POST', '/api/accounts/' + encodeURIComponent(id) + '/resets/use', { resetId }),
  openLogFolder: () => request<State>('POST', '/api/logs/open'),
  news: () => request<News>('GET', '/api/news'),
  checkNews: () => request<State>('POST', '/api/news/check'),
  newsSeen: () => request<State>('POST', '/api/news/seen'),
  /** Opens a changelog entry in the user's browser (desktop app only). */
  openNews: (entry: string) => request<State>('POST', '/api/news/open', { entry }),
  devops: () => request<DevOps>('GET', '/api/devops'),
  /** One item with its steps, pull requests and activity. */
  devOpsItem: (id: number) => request<DevOpsItem>('GET', `/api/devops/items/${id}`),
  /** Reads DevOps now, however fresh the last reading is. */
  readDevOps: () => request<DevOps>('POST', '/api/devops/read'),
  /** Looks for the older items, which can take a minute; the next reading has them. */
  olderDevOps: () => request<DevOps>('POST', '/api/devops/older'),
  /** Tries the connection and keeps it if it works; without a token, with the one Warden has. */
  connectDevOps: (organization: string, project: string, token?: string) =>
    request<State>('PUT', '/api/devops', { organization, project, token }),
  disconnectDevOps: () => request<State>('DELETE', '/api/devops'),
  /**
   * Opens a shown item, a step or a pull request of the open one, or the page where an organisation's tokens are made, in
   * the browser (desktop app only).
   */
  openDevOps: (what: { item: number } | { pullRequest: number } | { tokensOf: string }) =>
    request<State>('POST', '/api/devops/open', what),
  /** Opens a chat in the Claude app (desktop app only). */
  openSession: (id: string) => request<State>('POST', '/api/sessions/open', { id }),
  installUpdate: () => request<State>('POST', '/api/update/install'),
  /** Looks for a newer Warden now (the installed desktop app only); `updateCheck` says how it goes. */
  checkUpdate: () => request<State>('POST', '/api/update/check'),
  memoryDay: (date: string, signal?: AbortSignal) =>
    request<MemoryDay>('GET', `/api/memory/day?date=${encodeURIComponent(date)}`, undefined, signal),
  /** Today's memory from minute `after` on, once a sample newer than `sample` lands (at once without one). */
  memoryAfter: (after: number, sample: number | null, signal: AbortSignal) =>
    request<MemoryWait>(
      'GET',
      `/api/memory/today/wait?after=${after}${sample === null ? '' : `&sample=${sample}`}`,
      undefined,
      signal,
    ),
};

export type SessionState = 'working' | 'waiting' | 'idle' | 'done';

export interface Session {
  parentId: string | null;
  id: string;
  provider: Provider;
  /** The account whose folder it runs in; it counts for that account unless signedInAs is set. */
  accountId: string;
  /** The email the folder was signed in as instead of its account when the session started; it then counts for no account. */
  signedInAs: string | null;
  state: SessionState;
  doing: string;
  project: string | null;
  name: string | null;
  startedAt: number;
  lastEventAt: number;
  /** Since when it waits for the user; null while it does not. */
  waitingSince: number | null;
  endedAt: number | null;
  subagents: { type: string }[];
  /** list: seen in the CLI's own session list, so its state is not known. */
  source: 'hook' | 'list';
  /** The items of the DevOps page it is for, by the number in its name or branch; none before the page's first reading. */
  workItems: number[];
  /** It is a chat of the Claude app, which Warden can open there (desktop app only). */
  inApp: boolean;
}

/** A 5-minute bin that saw a change; bins without one carry on the `last` count before them. */
export interface Bin {
  at: number;
  working: number;
  last: number;
  waited: boolean;
}

/**
 * What a memory series counts: a session's CLI and everything under it; processes a session started that outlived it
 * ('left', while they run); a session in a folder signed in as someone else (no account); Warden itself.
 */
export type MemoryKind = 'session' | 'left' | 'other-sign-in' | 'warden';

/** One series of a day, numbered from 1 in the day; for a session's, whose it is, named as at the time. */
export interface MemorySeries {
  series: number;
  kind: MemoryKind;
  provider: Provider | null;
  accountId: string | null;
  /** The account's label at the time. */
  account: string | null;
  sessionId: string | null;
  parentSessionId: string | null;
  name: string | null;
  project: string | null;
}

/** One minute of the local day (0 to 1439): the computer's total and in use, the AI sessions' total, and [series, KiB]. */
export interface MemoryMinute {
  m: number;
  total: number;
  used: number;
  sum: number;
  s: [number, number][];
}

/** One day's memory (docs/api.md). Memory in KiB; shares in percent of the computer's total. */
export interface MemoryDay {
  date: string;
  today: boolean;
  /** The days with recordings, oldest first. */
  days: string[];
  series: MemorySeries[];
  minutes: MemoryMinute[];
  gaps: { from: number; to: number }[];
  summary: {
    first: number | null;
    last: number | null;
    computerTotal: number | null;
    now: number | null;
    nowShare: number | null;
    peak: number | null;
    peakAt: number | null;
    peakShare: number | null;
    series: { series: number; now: number | null; peak: number; peakAt: number }[];
  };
}

/** Today's memory from a minute on, and the number of the sample it holds. */
export interface MemoryWait extends MemoryDay {
  sample: number;
}
