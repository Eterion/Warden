# Warden API

The desktop app answers this API in-process, with no network port: its window loads the page from the app's own URL scheme (`http://warden.localhost/` in WebView2) and sends `/api/` requests there. A request with an `Origin` is accepted only from that page.

Over HTTP the API is answered only in the demo and the checks, always on made-up data. The demo server listens on `http://127.0.0.1:4787` (`npm run demo -- --port <port>` to change it) and nowhere else, and starts each run with a random token: it prints `open http://127.0.0.1:<port>/?token=<token>`. Opening that address answers `303` to the same page without the token, setting the cookie `warden-token-<port>` (`HttpOnly`, `SameSite=Strict`); every request without that cookie gets `403`. Instant reload (`npm run dev -w ui`) works only with the demo on its default port, 4787: Vite's proxy sends `/api/` there and its cookie is `warden-token-4787`. Open the demo's address with Vite's port in place of 4787; Vite trades the token for that cookie and passes it on with `/api/`. Every request must also carry a `Host` of `127.0.0.1:<port>` or `localhost:<port>`; a request with an `Origin` is accepted only from `http://127.0.0.1:<port>` or `http://localhost:<port>` (no `Origin` is fine), and a browser's `Sec-Fetch-Site`, when sent, must be `same-origin` or `none` (so another web page cannot reach even the GET routes without an `Origin`). Anything else gets `403`.

Every answer carries a strict `Content-Security-Policy`: the page's own scripts, styles, fonts and images only, nothing inline, and requests only to the app itself (in the desktop app also Tauri's bridge to its window, `ipc:`). The desktop window's policy is `app.security.csp` in `crates/warden-desktop/tauri.conf.json`; the demo server's is `CSP` in `crates/warden-server/src/http.rs`.

Development builds of the desktop app accept `--no-hooks` (record hook actions without writing account folders or taking backups, and keep no account in step with main; `hooksOff: true` shows the notice) and `--home <folder>` (use a test home for account folders, ignoring inherited account-folder overrides). Their routing hooks pass `--home` to `warden route`, `warden refresh` and `warden guard` in debug builds only, and a debug `warden unhook` takes `--home` too, so the hook checks clean the test home's main instead of the real one. Release desktop and CLI builds refuse these development switches before starting.

The hooks do not use this API: they reach the core over a per-user pipe (see the status hook below).

Bodies are JSON (`Content-Type: application/json`). Times are milliseconds since the Unix epoch. Errors are `{ "error": "<plain sentence>" }` with a 4xx or 5xx status: `400` for a body not in the expected shape (unknown fields included), `404` for an unknown route or account id, `413` for a body over 64 KB. No response ever contains a login token.

Besides `/api/`, the built UI (`ui/dist`) is served: by the desktop app from the UI it finds, by the demo server from its `--ui-dir <folder>`; any other method there gets `405`.

## Types

```ts
type Provider = 'claude' | 'codex';

interface Identity {
  email: string;
  organization: string | null;
}

interface Limit {
  usedPercent: number;
  resetsAt: number | null;
}

interface Usage {
  /** The reading's time. A Codex log reading with unchanged figures updates it and wakes the window at most once a minute. */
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

type UsageError =
  | { kind: 'signedOut' }
  | { kind: 'loginExpired'; status?: number }
  | { kind: 'identityChanged' }
  | { kind: 'noLogs' }
  | { kind: 'failed'; message: string };

interface IdentityChange {
  now: Identity | null;
  knownAccountId: string | null;
}

interface Account {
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
  /** The account's limit resets (a Claude account's, read with its usage; a Codex account's banked resets), one per reset, soonest to expire first (never-expiring last); empty while signed in as someone else. Read every 3 hours with a usage reading on its interval (and on its first reading since Warden started; a failed read is asked again on the next one) and whenever usage is refreshed by hand; between reads, and after an answer without them, the last list stays. */
  resets: Reset[];
  /** How full the account's earlier weeks were (0 to 100, whole numbers), oldest first, the last six at most: each as last read before its weekly limit started over, by itself or with a limit reset. Kept from the readings as they come, so a week Warden never read is not among them; empty for a new account, and emptied when a changed sign-in is accepted. */
  earlierWeeks: number[];
  hooks: HookSetup;
  /** Why the account could not be brought in step with main's instructions or skills at its last sync (see Keeping accounts in step with main); null while it is, and always for main. */
  syncProblem: SyncProblem | null;
}

/** Each reason in plain words, for the tooltip; null for the part that is in step. `removal`: what failed was taking Warden's copies out (a switched-off account, or one being removed). */
interface SyncProblem {
  removal: boolean;
  instructions: string | null;
  skills: string | null;
  watch: string | null;
}

/** One reset the account can use: what using it needs (a Claude grant's id, the same for each reset the grant has left, or a Codex credit's id; null when the answer gave none in the expected form, or in a reading saved before ids were kept: such a reset cannot be used until it is read again), its short name (Claude's by its kind: "5-hour reset", "Weekly reset", "Full reset", "Fable reset"; Codex's the backend's own), and when it expires (ms; null: never). The id is not a secret. */
interface Reset {
  id: string | null;
  title: string | null;
  expiresAt: number | null;
}

/** 'notTrusted': Codex only; the hook is in hooks.json but config.toml does not trust all of it yet. */
type HookSetup = 'installed' | 'notTrusted' | 'notInstalled';

type SignInState = 'signedIn' | 'signedOut' | 'expired' | 'otherAccount';
interface SignIn {
  state: SignInState;
  email: string | null;
}
interface Main extends Account {
  signIn: { state: 'signedIn' | 'signedOut' | 'expired' | 'otherAccount'; email: string | null };
}
type Problem =
  | { kind: 'claudeAppMissing' }
  | { kind: 'claudeAppSignedOut' }
  | { kind: 'cliMissing'; provider: Provider; name: string }
  | { kind: 'cliTooOld'; provider: Provider; name: string; version: string; needed: string };
interface Delegation {
  mainWorksItself: boolean;
  delegated: { accountId: string } | null;
  /** Why the work goes where it goes: `mainSoonest` main is the pick, `noOther` nothing else can take it (main keeps it), `soonest` the pick's week resets before main's, `mainKeeps` main is at its hand-off point, `mainFiveHourFull` main has used 90% or more of its 5-hour window, `mainUnknown` main's usage is unknown. */
  why: 'mainSoonest' | 'noOther' | 'soonest' | 'mainKeeps' | 'mainFiveHourFull' | 'mainUnknown';
  /** Main's hand-off point: the whole percent of its week up to which it takes work (100 less the reserve now, rounded down); the same number decides. */
  handOffAt: number;
  /** What main keeps for the user now and why: the configured reserve (`configured`, a percent of its week) shrinks with the minutes that count left before its weekly reset (`resetsAt`; `null`: not known, all of it kept) out of a week's (`leftMin` of `weekMin`; only the work hours when `workHours`, otherwise all hours, at most a week's); `kept` is the whole percent the hand-off point shows (100 less `handOffAt`). */
  reserve: {
    configured: number;
    kept: number;
    resetsAt: number | null;
    workHours: boolean;
    leftMin: number;
    weekMin: number;
  };
  /** The accounts Warden ranks, main too, in its order: earliest deadline first (the same hour a tie, then more room, then settings order with main first); those without a weekly limit last. `deadline` is the weekly reset, or a limit reset's expiry (`reset`); `estimated`: a fresh week from now is assumed (no reading yet, or its reset has passed); `canWork`: it can take work on its own allowance now (one ranked by a reset may not). */
  order: { accountId: string; deadline: number | null; estimated: boolean; reset: boolean; canWork: boolean }[];
  /** A limit reset Warden suggests using: ranked first, it expires before its account's week resets. The work goes to the next account until the user uses it. */
  suggestedReset: { accountId: string; resetId: string; title: string; expiresAt: number } | null;
}

type Theme = 'system' | 'light' | 'dark';
type Accent = 'blue' | 'teal' | 'orange' | 'rose' | 'graphite';
type MemoryScale = 'sessions' | 'computer';

interface MemoryFilter {
  /** Account ids to hide, including accounts in retained recordings and `other-sign-in` for sessions with no account. */
  hiddenAccounts: string[];
  showLeft: boolean;
  showWarden: boolean;
}

interface Settings {
  reserve: number;
  usageIntervalMin: number;
  /** The colour scheme selected in Settings › Appearance. */
  theme: Theme;
  /** The accent colour selected in Settings › Appearance; default `blue`. */
  accent: Accent;
  /** Desktop app: closing the window leaves Warden in the tray. */
  keepInTray: boolean;
  /** The user's usual work hours, or `null`: every hour counts. */
  workHours: WorkHours | null;
  /** How many days before a limit reset expires the Overview shows it as a warning: whole days, 1 to 14, default 3. */
  resetWarningDays: number;
  /** Whether the Overview's Now list shows its Ended and not known group open. Defaults to `true` and is set by folding that group. */
  showQuietSessions: boolean;
  /** Overview, Memory and News fade when switching pages. Set in Settings › Appearance. Defaults to `true`. */
  pageTransitions: boolean;
  /** The accounts (by id; main is `main`) whose limit resets the Overview's list leaves out; default none. Only accounts Warden knows now are listed. Set only by the list's filter. */
  hiddenResetAccounts: string[];
  /** Whether the Overview's limit resets list shows only each account's soonest reset; default `false`. Set only by the list's filter. */
  soonestResetOnly: boolean;
  /** Memory's Computer figure switch, "Show on chart". Off is `sessions` (the default), on is `computer`. */
  memoryScale: MemoryScale;
  /** Memory's saved table group checkboxes. Accounts, Other sign-in and Left running default to shown, and Warden itself defaults to hidden. Session checkboxes are local to the page. */
  memoryFilter: MemoryFilter;
}

/** One window on each work day, in local time; no overnight hours. */
interface WorkHours {
  /** ISO weekdays, 1 = Monday to 7 = Sunday, ascending, no repeats, at least one. */
  days: number[];
  /** Minutes after local midnight, in steps of 30, `from < to <= 1440`. */
  from: number;
  to: number;
}

/** A change to the settings. `keepInTray` and `startWithWindows` only in the desktop app. */
type SettingsPatch = Partial<Settings> & { startWithWindows?: boolean };

interface State {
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
  /** A Codex log reading with unchanged figures updates this time and wakes the window at most once a minute. */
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
  /** A newer Warden the desktop app found (release builds); null when there is nothing newer and in the demo in the browser. */
  update: Update | null;
  /** How looking for one goes; null where this Warden does not update itself (a development build, the demo in the browser). */
  updateCheck: UpdateCheck | null;
  /** Main's own skills, by name; read at start and as they change. */
  skills: Skill[];
  news: NewsSummary;
  /** Null while Warden is not connected to Azure DevOps. */
  devops: DevOpsSummary | null;
}

/**
 * One of main's own skills (a folder in `~/.claude/skills`; not the app's own `synced` ones, hidden ones, or ones with
 * `user-invocable: false`): its slash name without the slash, one line of what it is (`short-description` under
 * `metadata` in its `SKILL.md`, else its description's first sentence; empty when it says nothing), and its whole
 * description (600 characters at most).
 */
interface Skill {
  name: string;
  line: string;
  description: string;
}

/**
 * What the state says of News, so the sidebar and an open News page know when to read `GET /api/news` again: how many
 * picked items were added since News was last opened, whether a check runs or was asked for, when the changelogs were
 * last read and when Claude last picked from them.
 */
interface NewsSummary {
  unseen: number;
  checking: boolean;
  checkedAt: number | null;
  pickedAt: number | null;
}

/** The connection to Azure DevOps (see Azure DevOps below), and why its last reading failed. Never its token. */
interface DevOpsSummary {
  organization: string;
  project: string;
  problem: DevOpsProblem | null;
}

/**
 * Why the DevOps page has nothing new, as a sentence: `token` when it needs another token (refused, expired, without the
 * right to read work items, or gone), `names` when the organisation or project is wrong, `waiting` when there is nothing
 * to do, as Warden reads again on its own (no network, DevOps asked it to wait, Credential Manager did not answer).
 */
interface DevOpsProblem {
  kind: 'token' | 'names' | 'waiting';
  message: string;
}

/** The user's open work items (`GET /api/devops`). */
interface DevOpsView {
  /** When they were last read; the items are from then, whatever has failed since. */
  readAt: number | null;
  problem: DevOpsProblem | null;
  items: WorkItem[];
  /** What the items are in, and that in turn, as far as it is not among them: a release, somebody else's feature. */
  parents: WorkItem[];
  /** The user's tasks still to do in the items, those `WorkItem.tasks` counts, handed on ones too, in the order they were made. */
  tasks: WorkItem[];
  /**
   * The items the user handed on that nobody has changed for half a year: `ready` when they are among the others, `wanted`
   * when the page should ask for them (`POST /api/devops/older`), `failed` when DevOps did not find them (Warden tries
   * again in an hour).
   */
  older: 'ready' | 'wanted' | 'failed';
}

interface WorkItem {
  id: number;
  kind: 'bug' | 'glitch' | 'feature' | 'story' | 'task' | 'release' | 'support' | 'other';
  /** The type's own name in DevOps. */
  typeName: string;
  title: string;
  /** The state's own name in DevOps. */
  state: string;
  stage: 'notStarted' | 'plan' | 'build' | 'test' | 'release';
  /** Null for no one. */
  assignee: string | null;
  /** Assigned to the user. */
  mine: boolean;
  /** Since when it has been in this state; null when DevOps does not say. */
  since: number | null;
  /** When anything in it last changed. */
  changedAt: number | null;
  /**
   * What it is in: one of the items, the parents or the tasks. Null at the top, and when it is in another project,
   * removed, or not for the user to see.
   */
  parent: number | null;
  /** How many of the user's own tasks in it are still to do, a resolved one not among them; none is an item of its own. */
  tasks: number;
  /** How many of the user's pull requests wait on this closed item, which is here only for them; 0 for an open one. */
  pullsWaiting: number;
}

/** One item of the list, opened (`GET /api/devops/items/{id}`). */
interface DevOpsItemView {
  /** When it was last read; the item is from then, whatever has failed since. */
  readAt: number | null;
  problem: DevOpsProblem | null;
  /** Null while it never was read. */
  item: OpenedItem | null;
  /** Since when the time chats work is counted (ms): the first connection to this organisation. */
  countedSince: number | null;
}

/** What an item or a step was to take in DevOps, and how long chats worked on it, in minutes. */
interface WorkTime {
  /** DevOps' Original Estimate; null without one. */
  estimate: number | null;
  /** For an item, without what is on its steps. Null: none counted. */
  worked: number | null;
  /** It was made before Warden began to count, or within the hour after: some of the time may be missing. */
  partial: boolean;
}

interface OpenedItem {
  id: number;
  kind: 'bug' | 'glitch' | 'feature' | 'story' | 'task' | 'release' | 'support' | 'other';
  typeName: string;
  title: string;
  state: string;
  stage: 'notStarted' | 'plan' | 'build' | 'test' | 'release';
  assignee: string | null;
  mine: boolean;
  since: number | null;
  /** Its child items in DevOps but for the removed ones, in the order they were made. */
  steps: WorkStep[];
  /** Linked to it or to one of its steps: the newest first, 20 at most, without the abandoned ones. */
  pullRequests: WorkPull[];
  /** How many older ones were not read. */
  morePullRequests: number;
  /** The token may not read pull requests (it lacks Code: Read). One in a repository the user may not see is left out. */
  pullRequestsRefused: boolean;
  /** The newest first, 30 at most. */
  activity: WorkEvent[];
  time: WorkTime;
}

interface WorkStep {
  id: number;
  kind: 'bug' | 'glitch' | 'feature' | 'story' | 'task' | 'release' | 'support' | 'other';
  typeName: string;
  /** What it is called under its stage: without the stage's word and what repeats the item's own title. */
  name: string;
  /** Its whole title in DevOps. */
  title: string;
  stage: 'notStarted' | 'plan' | 'build' | 'test' | 'release';
  progress: 'done' | 'now' | 'todo';
  state: string;
  assignee: string | null;
  mine: boolean;
  time: WorkTime;
}

interface WorkPull {
  id: number;
  title: string;
  /** `approved`: somebody approved it and nobody else has to; `changes`: a reviewer waits for its author, or rejected it. */
  state: 'draft' | 'review' | 'approved' | 'changes' | 'merged';
  repository: string;
  /** The branch it goes into. */
  target: string;
  /** When it was merged, else opened. */
  at: number | null;
}

/** Somebody in the activity. */
interface WorkWho {
  name: string | null;
  mine: boolean;
}

interface WorkEvent {
  at: number;
  /** `changed`: the item's state or who has it; `step`: a step's last change of state. */
  kind: 'created' | 'changed' | 'step' | 'pullOpened' | 'pullMerged';
  /** Null when DevOps does not say. */
  by: WorkWho | null;
  /** The state it, or the step, changed to. */
  state: string | null;
  /** The stage that state means; for a step, the one it is under. */
  stage: 'notStarted' | 'plan' | 'build' | 'test' | 'release' | null;
  /** How far the step is; null for anything else. */
  progress: 'done' | 'now' | 'todo' | null;
  handedTo: WorkWho | null;
  /** The step's name. */
  step: string | null;
  pullRequest: number | null;
}

/** News (`GET /api/news`): what is new in Claude and Codex, from their own changelogs (see News below). */
interface NewsView {
  checkedAt: number | null;
  /** When News was last opened (`POST /api/news/seen`). */
  seenAt: number | null;
  /** Why the last check gave no changelogs or no picks, as a sentence; the last picks stay. */
  problem: string | null;
  /** There was something new to pick from and the last check could not (`problem` says why): the page shows every entry. */
  pickFailed: boolean;
  /** Worth the user's time, those with a date to act by first; then other news, then tips. */
  picks: Item[];
  also: Item[];
  tips: Item[];
  /** Every entry of the last 30 days, newest first. */
  entries: EntryView[];
  /** The installed CLIs (one that is not installed is left out). */
  versions: VersionView[];
}

/** One thing Claude picked from an entry. Plain text, made up by a model: show it as text only. */
interface Item {
  /** The id of the entry it comes from. */
  entry: string;
  provider: Provider;
  /** When the entry was published, and when Warden added the item. */
  at: number;
  addedAt: number;
  title: string;
  text: string | null;
  /** A command, setting or variable to copy; Warden never runs it. */
  command: string | null;
  /** The day the user must act by, `YYYY-MM-DD`. */
  by: string | null;
}

/** One changelog entry; `id` is `<changelog>/<name>`, and `summary` the start of what it says. */
interface EntryView {
  id: string;
  provider: Provider;
  at: number;
  title: string;
  summary: string | null;
}

/** `lastRun`: `installed` comes from the newest session on a Codex account, so an update since then does not show yet. */
interface VersionView {
  provider: Provider;
  installed: string | null;
  lastRun: boolean;
  newest: string | null;
}

/** A newer Warden: downloading (`downloaded` the percent done in steps of 5, null before it starts or while its size
 * is not known) or ready to install. The state changes at most once per step, so the window is not woken for every
 * chunk. */
interface Update {
  version: string;
  downloaded: number | null;
  ready: boolean;
}

/** Warden looks as it starts, every 5 minutes while its window is in sight (open and not minimized), every 30 while it is
 * not, when the window gets the focus (not within a minute of the last look), and when asked. `checkedAt` is when a look
 * last got its answer. `problem` is the last look's: `look` when it failed (Warden tries again by itself), `download` when
 * what it found could not be downloaded (tried again when asked, when Warden starts again, or once another version is out). */
interface UpdateCheck {
  checking: boolean;
  checkedAt: number | null;
  problem: 'look' | 'download' | null;
}

interface Candidate {
  provider: Provider;
  folder: string;
  label: string;
  identity: Identity | null;
  signedIn: boolean;
  known: boolean;
}

type SessionState = 'working' | 'waiting' | 'idle' | 'done';

interface Session {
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
  /** The items of the DevOps page it is for, by the number in its name or branch; none before the first reading. */
  workItems: number[];
  /** It is a chat of the Claude app (one of main's own, by the id the app gave it), which the desktop app can open there. */
  inApp: boolean;
}

/** A 5-minute bin that saw a change; bins without one carry on the `last` count before them. */
interface Bin {
  at: number;
  working: number;
  last: number;
  waited: boolean;
}

/**
 * A live session series counts its CLI and linked processes. A 'left' series counts processes still running after
 * their session ended. A live session in a folder signed in as someone else counts for no account. Warden's series
 * includes its window's WebView2 processes.
 */
type MemoryKind = 'session' | 'left' | 'other-sign-in' | 'warden';

/** One series of a day, numbered from 1 in the day; for a session's, whose it is, named as at the time. */
interface MemorySeries {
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

/**
 * One minute of the local day (`m`, 0 to 1439): the computer's total and in use, the AI sessions' total (every kind
 * but Warden), and `[series, KiB]` for each series with memory that minute. Memory in KiB, each the minute's highest.
 */
interface MemoryMinute {
  m: number;
  total: number;
  used: number;
  sum: number;
  s: [number, number][];
}

/** One day's memory. Memory in KiB; shares in percent of the computer's total. */
interface MemoryDay {
  date: string;
  today: boolean;
  /** The days with recordings, oldest first. */
  days: string[];
  series: MemorySeries[];
  minutes: MemoryMinute[];
  /** Minutes without a recording between the first and the last, from `from` up to (not including) `to`. */
  gaps: { from: number; to: number }[];
  summary: {
    first: number | null;
    last: number | null;
    computerTotal: number | null;
    /** Today only: the AI sessions' total in the latest minute. */
    now: number | null;
    nowShare: number | null;
    peak: number | null;
    peakAt: number | null;
    peakShare: number | null;
    /** Per series: its latest value (today only; 0 when it had none), its highest, and when. */
    series: { series: number; now: number | null; peak: number; peakAt: number }[];
  };
}

/**
 * Today's memory from a minute on (`GET /api/memory/today/wait`): a `MemoryDay` with only the minutes from `after` on
 * and the one being gathered (even an earlier one, after the clock went back), its figures, days, series and gaps the
 * whole day's, and the number of the sample it holds, to pass back.
 */
interface MemoryWait extends MemoryDay {
  sample: number;
}
```

## Endpoints

| Method and path                                        | Body                                                          | Answer                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ------------------------------------------------------ | ------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `GET /api/state`                                       |                                                               | `State`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `GET /api/state/wait?since=<revision>`                 |                                                               | `State` as soon as its `revision` differs from `since`, or after 50 s either way. The open window keeps one of these waiting, so it updates the moment something changes without polling.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `POST /api/usage/refresh`                              |                                                               | `State`, after reading every Claude account now (its usage and, unlike a reading on the interval, always its limit resets) and each Codex account's banked resets (Codex usage comes from the logs as they change), and the CLIs' session lists for accounts no status hook has reported                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `PUT /api/settings`                                    | `Partial<Settings> & { startWithWindows?: boolean }`          | `State`. `400` for another interval; `keepInTray` and `startWithWindows` only in the desktop app (`400` in the demo in the browser); `workHours` an object as `WorkHours` describes (`400` "Work hours need at least one day, and an end after their start, in steps of 30 minutes." otherwise) or `null` to clear it; `resetWarningDays` a whole number from 1 to 14 (`400` "Warn from 1 to 14 days before a reset expires." otherwise); `accent` one of the accents (`400` otherwise); `showQuietSessions` a boolean (`400` otherwise); `pageTransitions` a boolean (`400` otherwise); `hiddenResetAccounts` a list of ids of accounts Warden knows (`400` "Only the resets of accounts Warden knows can be left out." for another, `400` for anything but a list of strings; a repeated id is kept once); `soonestResetOnly` a boolean (`400` otherwise); `memoryScale` is `sessions` or `computer` (`400` otherwise); `memoryFilter` replaces the entire filter and must be an object with exactly the three fields in `MemoryFilter` (`400` for missing fields or a value of the wrong shape, including `null`). Its `hiddenAccounts` are ids Warden knows or has recorded, ids already in the saved filter, or `other-sign-in` (`400` "Only accounts Warden knows or has recorded can be left out of Memory." for another; a repeated id is kept once). Nothing changes when any part is refused. |
| `POST /api/tools/scan`                                 |                                                               | `State`, with missing or old CLI problems checked again                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `GET /api/setup/candidates`                            |                                                               | `Candidate[]`: the folders `CLAUDE_CONFIG_DIR` and `CODEX_HOME` name, then account folders found in `~/.warden` (`claude-*`, `codex-*`), then `~/.claude-*` and `~/.codex-*` in the home; never `~/.claude`, `~/.codex` or `~/.warden` itself                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `POST /api/setup`                                      | `{ accounts: { provider, folder, label }[]; skip?: boolean }` | `State`; main is implied. Start installs main's hooks even with an empty list; `409` while the Claude app is missing or signed out. `skip: true` requires an empty list, finishes setup without installing hooks, and works while the app is missing or signed out. Adding the first Warden account after Skip installs main's hooks.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `POST /api/setup/restart`                              |                                                               | `State` with `setupDone: false`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `POST /api/accounts`                                   | `{ provider, folder, label }`                                 | `State`; adds a signed-in Warden folder. `409` for main or duplicates; `400` for the Codex app, Warden’s own sign-in folder, `~/.warden` itself, or a folder that is a link or junction or is reached through one.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `PATCH /api/main`                                      | `{ label }`                                                   | `State`; renames fixed main.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `POST /api/accounts/{id}/sign-in`                      | none                                                          | `State`; opens the official sign-in for that Warden account, including Undo after an identity change; usage is read again as soon as the sign-in's CLI exits.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `POST /api/accounts/{id}/hooks/repair`                 | none                                                          | `State`; repairs the wanted hooks, with Codex trust; id `main` repairs both main hooks.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `POST /api/accounts/{id}/sync`                         | none                                                          | `State`, after bringing that Warden account in step with main again (Retry): in step while it is switched on, Warden's block and skill copies taken out while it is off. A sync that fails is not an error: its reason is the account's `syncProblem`. `400` for `main`, which is never written; nothing is written in a `--no-hooks` run.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `POST /api/accounts/{id}/resets/use`                   | `{ resetId }`                                                 | `State`, once the reset is used (see Using a limit reset): it leaves the account's `resets` at once, and the account's usage and limit resets are read again, as a refresh by hand reads them. Only for a reset on the account's list now (`409` "This reset is no longer on the account's list." otherwise) and not expired by now (`409` "This reset has expired."), only while its folder is signed in as the account itself, with an identity read now (`409`; a login without one is signed out and nothing is sent), never for the Codex app's folder (`400`). The provider's refusal or a failed request is `409` with the reason in plain words ("This reset was already used.", "Nothing to reset: the account is not at a limit.", "Try again later.", and so on); the reset then stays.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `POST /api/main/sign-in`                               | none                                                          | `State`; starts the official Claude sign-in in Warden's own `main-sign-in` folder, and reads usage again as soon as the sign-in's CLI exits. Refused renewal stays expired until this explicit sign-in; the old login is not retried while the sign-in window is pending.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `POST /api/accounts/new`                               | `{ provider, label }`                                         | `State`; creates `~/.warden/claude-<name>` or `~/.warden/codex-<name>` (and `~/.warden` when missing) and starts the official sign-in (`claude auth login` or `codex login`) in a new window. `400` when that CLI is not on PATH; when `~/.warden` is (through a link) the Codex app's folder or Warden's own sign-in folder, `400`, or main's, `409`, and nothing is made; `400` too, nothing made, while `~/.warden` is a link or junction or is reached through one                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| `PATCH /api/accounts/{id}`                             | `{ label?, enabled? }`                                        | `State`; main uses its own Rename endpoint. The switch installs/removes the status hook, and brings the account in step with main's instructions and skills or takes Warden's block and skill copies out.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                               |
| `POST /api/accounts/{id}/identity`                     | `{ action: 'accept' }`                                        | `State`; accepts the new identity as this account's from now on                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                         |
| `DELETE /api/accounts/{id}`                            |                                                               | `State`; Warden forgets the account. Its hooks are removed (as below), and Warden's block and skill copies taken out; the folder is otherwise left as it is. `500` when the hooks, the block or a skill copy could not be removed; the account then stays. `409` while `warden unhook` has stopped the syncs (an uninstall is taking the copies out from the account list it reads, so the account stays in it).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `POST /api/update/check`                               |                                                               | `State` with `updateCheck.checking`; the desktop app looks for a newer Warden now, and downloads one it finds. `400` in the demo in the browser; `409` where this Warden does not update itself.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `POST /api/update/install`                             |                                                               | The desktop app installs the downloaded update and starts again: it closes for the installer inside the request, so a successful one gets no answer. `400` in the demo in the browser; `409` when no update is ready; `500` when the installer could not start (the update stays ready).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `POST /api/logs/open`                                  |                                                               | `State`, after the desktop app opened `logDir` in Explorer (`500` when it could not); `400` in the demo in the browser, which shows the path only.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `GET /api/news`                                        |                                                               | `NewsView`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `POST /api/news/check`                                 |                                                               | `State`, at once: the check runs in the background (`news.checking`). It always reads the changelogs, and picks when today's pick has not run or gave nothing.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |
| `POST /api/news/seen`                                  |                                                               | `State`; News was opened: nothing in it is new any more. What is due today is checked now.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `POST /api/news/open`                                  | `{ entry }`                                                   | `State`, after the desktop app opened that entry's page in the user's browser; `404` for an entry News does not show, `400` in the demo in the browser.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |
| `GET /api/devops`                                      |                                                               | `DevOpsView`, read first when the last try is 100 s old or more. `409` while not connected.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             |
| `GET /api/devops/items/{id}`                           |                                                               | `DevOpsItemView`: that item of the list, one of its parents or tasks, or the one already open, with its steps, pull requests and activity, read first when its last try is 100 s old or more, or the user asked for a reading since. `404` for an item not shown; `409` while not connected, and when another item was opened while this one waited its turn.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                           |
| `POST /api/devops/read`                                |                                                               | `DevOpsView`, read now (unless DevOps asked Warden to wait).                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `POST /api/devops/older`                               |                                                               | `DevOpsView`; looks for the older items when `older` is `wanted`, which can take a minute or two (at most 150 s). `ready` in the answer: the next reading has them, and is not kept back as fresh. Readings and changes of the connection go on meanwhile. `409` while not connected.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                   |
| `PUT /api/devops`                                      | `{ organization, project, token? }`                           | `State`; tries the connection and keeps it, with the token, only when DevOps answers. Without `token` the one Warden has is used, within the same organisation only. `400` for a name or token that cannot be one; `409` when DevOps refuses, saying why, or asked Warden to wait.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                      |
| `DELETE /api/devops`                                   |                                                               | `State`; forgets the connection, its items, its token and the time worked.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                              |
| `POST /api/devops/open`                                | `{ item }`, `{ pullRequest }` or `{ tokensOf }`               | `State`, after the desktop app opened that shown item (or a step of the open one), that pull request of the open item, or the page where that organisation's tokens are made, in the browser. `404` for an item or pull request not shown; `400` in the demo in the browser.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| `POST /api/sessions/open`                              | `{ id }`                                                      | `State`, after the desktop app opened that session's chat in the Claude app (`500` when it could not); `404` for one not shown or not `inApp`; `400` in the demo in the browser.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                        |
| `GET /api/memory/day?date=<YYYY-MM-DD>`                |                                                               | `MemoryDay` for that local day: today's from memory (the minute being gathered included), a past day's from its file; a day with nothing gives empty lists. `400` "Give the day as YYYY-MM-DD." for a date not written so (or not a real date), `400` "That day has not come yet." for a later one. Not part of `State`: a sample changes no `revision`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                |
| `GET /api/memory/today/wait?after=<minute>&sample=<n>` |                                                               | `MemoryWait` for today, as soon as a sample newer than `sample` lands (one every 10 s), or after 50 s either way; at once without `sample` or with one the server does not hold (it started again since). Its minutes are those from `after` on and the minute being gathered (an earlier one after the clock goes back an hour), so the open Memory page asks for the minute it last had and the ones after, and puts each minute it gets in its place. After midnight it answers the new day; the page then reads that day whole. Only the open Memory page on today keeps one waiting. Not part of `State`: a sample changes no `revision`.                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                          |

A Warden account has only its status hook, exactly while `enabled` is true. Main always has both hooks once setup with accounts finishes. Switching off or removing an account restores its backup; a missing or untrusted wanted hook offers Repair.

## Keeping accounts in step with main

Delegated work runs with the user's own instructions and skills: Warden keeps every switched-on Warden account in step with main's `CLAUDE.md` and main's own skills. Nothing else is shared (MCP servers, settings, plugins, agents and commands stay as each account has them), and main's project-level files are not involved.

- **Instructions.** A Claude account's `CLAUDE.md` holds Warden's block: the line `<!-- Warden: kept in step with main's CLAUDE.md; edit main's, not this block -->`, one import of main's file, `@~/.claude/CLAUDE.md` (main's full path, forward slashes and each space escaped, when `~` is not the home main is in, as in a development build's test home), and `<!-- /Warden -->`. Claude Code reads main's current text through the import with the account's own `CLAUDE_CONFIG_DIR`, so nothing is copied. A Codex account's `AGENTS.md` (in its folder) holds the block with a copy of main's text instead (Codex has no imports), between `<!-- Warden: a copy of main's CLAUDE.md, kept in step with it; edit main's, not this block -->` and `<!-- /Warden -->`, written again whenever main's changes; a main text holding one of those marker lines is not copied. A Codex account with a non-empty `AGENTS.override.md` (or one that cannot be read) reads it instead of `AGENTS.md`: the block is written all the same, and the account's `syncProblem` says main's instructions do not reach it. The block goes first in a file that had none and is replaced where it stands; nothing else is added (no blank line), so every byte outside it, the byte order mark and line endings included, survives putting it in and taking it out. A missing file is created with the block only. A file the block would take past 4 MB, more than Warden reads back (so it could not take the block out again), is left as it is and reported. Without a main `CLAUDE.md` the block goes, and a file left empty goes with it. Only the exact marker lines count, once each: a second start or end line, an end with no start before it, a start with no end after it, or any other line starting `<!-- Warden:` is refused (sync and removal alike) until it is put right by hand. A file that held only a byte order mark keeps it. While main's `CLAUDE.md`, or main's folder, is a link, a Claude account's block is taken out (its import would lead Claude Code through the link) and the problem reported; it comes back once main's file is plain again (a Codex account's copy, which holds nothing of it live, stays as it was).
- **Skills.** Each folder in main's `skills` (not the ones the Claude app manages itself, `synced`, and not hidden ones) is copied whole into the account's `skills/<name>` (Codex the same under its folder), with a `.warden-copy` file inside saying Warden made it. One exception, a Codex account's `SKILL.md`: Codex reads a skill only with YAML frontmatter on the file's very first line (`---` to `---`) holding a `name` (at most 64 characters) and a non-empty `description`. When main's file lacks that, the Codex copy gets what is missing, as Claude Code itself reads the skill: the folder's name and the first paragraph of the text, run together on one line, each quoted and escaped as YAML; a frontmatter is put first when there is none (a byte order mark before it dropped), and one lacking a field gets only that field, every other line kept. Nothing else differs from main's skill, and a file Codex already reads is copied byte for byte. Warden reads the frontmatter only in the forms it can be sure of, and checks it, as the copy will hold it, against every field Codex's reader types: a mapping of plain keys, `name`, `description` and `metadata` each at most once; `name` and `description` each a plain or quoted value on its key's line (`~`, `null`, an empty or blank value counting as missing) or a `|` or `>` block indented below it, a `name` at most 64 characters (its whitespace run together, as Codex takes it); `metadata` nothing on its line and, if anything, a mapping of plain keys below it, its `short-description` at most once and in the same forms. A skill whose frontmatter is in any other form (a value going on over more lines, a list or mapping where text goes, `metadata` that is not a mapping, an anchor, alias or tag, a key twice, a line that is not a plain key, an escape YAML does not know, a control character), whose name is longer than Codex takes, whose description cannot be derived (no text) or whose folder name is too long for Codex is not copied to Codex accounts, and reported; a copy a Codex account already has stays as it is. The tests read every `SKILL.md` a Codex account gets with serde_yaml 0.9, the YAML reader Codex uses. A Codex copy is compared with that adapted text, so an unchanged skill is not copied again. Only folders carrying that file are ever updated or removed: a folder of the same name the account has of its own (in any case) is left alone, and reported. A copy is built in a new folder beside it and renamed into place, the old one renamed aside and removed; one interrupted is cleaned up at the next sync. A copy goes only once its skill is known to be gone from main (main's `skills` read whole and the skill not there, or no `skills` or main's folder at all): while main's `skills` cannot be read or is a link, or a skill there is a link, cannot be read or cannot be copied, its copies stay and the account's `syncProblem` says why. One of Warden's copies that holds a link (or cannot be read) is never updated or removed: it is left as it is, link and all, and reported. A folder whose marker, or which itself, cannot be looked at (in use, say) is never taken for one the account has of its own: it is left alone and reported, and switching the account off, removing it or uninstalling then says the copy may still be there, so the removal shows as not done, until it can be looked at again. A copy moved aside to be replaced or removed is checked again there, and put back when it is not Warden's own copy any more. A `skills` folder Warden makes for its copies holds a `.warden-folder` file saying so, and goes once that file is the only thing left in it; a `skills` folder the account had, even an empty one, always stays. A skill of more than 1,000 files or 16 MB is not copied, and reported, nor is one a Codex account's frontmatter would take past 16 MB; the bytes are counted as they are staged, against one total, so a skill that grew past it while it was copied is dropped before it is published, and reported. A copy of Warden's own is never held to that limit: it is updated or removed whatever its size, checked only for its marker and for links. A copy is removed as the very folder checked: opened once, checked as Warden's through that hold, and held until it is emptied, its marker last. What cannot be removed yet is reported and stays Warden's, so the next sync, a Retry or the uninstall finishes the job: a file in use keeps the marker, and an emptied folder that cannot be removed (held open elsewhere) keeps the leftover name it is removed under, by which only an empty folder is ever removed. The `skills` folder Warden made gets its marker back when it cannot be removed yet, and that is reported too.
- **When.** When Warden starts (switched-off accounts too, so their block and copies are taken out), on file-change notifications for main's `CLAUDE.md` and `skills` (settled for half a second, so a burst of changes syncs once; no timer), and when an account is added or switched on. Main's folder, the folder above it and its `skills` are watched, each only when no link or junction lies on the way to it (a link's target is never watched; while main's folder is a link, only the nearest safe folder above it), so a main folder renamed aside and made again is followed to the new one. Switching an account off or removing it, and `warden unhook`, take its block and copies out. When removing an account cannot take them all out (an account folder that cannot be opened, a copy holding a link, the turn not taken), or cannot take its hook out after they went, the account stays: still switched on, it is brought back in step, and a failed removal shows as one (`syncProblem.removal`). Only the process holding the data folder's server lock syncs, each sync in its turn (`in-step.lock` in the data folder, held unshared); a turn that cannot be taken is shown on every account the sync was for, with Retry. A `--no-hooks` run syncs nothing.
- **Safety.** Only the account's `CLAUDE.md` or `AGENTS.md` and the skills folder entries Warden made are ever written: never a login, `settings.json`, `.claude.json`, `config.toml` or MCP servers. Main's folder is only read, and the Codex app's folder (`~/.codex`) never written: an account folder that is either of them, or inside one, however written, is refused. Nothing is read or written through a link or junction: every folder and file is opened as it is on disk (never what a link leads to) and checked by its own handle, and the folders are held open, from the root down, for as long as Warden works in them (the account's folder and every folder above it, main's likewise, their `skills`, each skill folder while it is read or built), so none can be renamed, removed or swapped for a link meanwhile. A link anywhere is refused and reported: the account folder or one on the way to it, its `skills`, a skill folder, a file, main's folder or one on the way to it (nothing of main's is read, and the accounts keep their block and copies), a main skill and anything in it, and main's `CLAUDE.md`, for a Claude account too (Claude Code would follow the import into it). An account folder that is a link or junction, or is reached through one, is refused when added (`POST /api/accounts`, `POST /api/setup`: `400`), as is a new account (`POST /api/accounts/new`) while `~/.warden` is one. One stored through a link earlier is kept as chosen, link and all, not resolved: the sync refuses it, no hook is installed there (Repair or switching it on: `409`), and switching it off, removing it and `warden unhook` write nothing there. A Warden account's hooks are written and taken out (by the server and by `warden unhook`) with its folder and every folder above it held open, as a sync holds them. A file is replaced atomically: the new text staged in a new file beside it, written and flushed, then the file held so nobody else can write it, read a last time, and replaced (or deleted) only if it still holds what was read; a missing one is made by a new name for the staged file, which fails if a file came there meanwhile. A change made meanwhile is never overwritten: Warden reads the file again and tries again, and a file that keeps changing is left as it is, and reported. The log says what was synced (`Claude 2: in step with main (CLAUDE.md block added, skill timelog copied)`) or why not, once per reason (`Claude 2: couldn't sync main's skills: …`, `couldn't remove Warden's copies of main's skills: …`), never any text.

An account that could not be brought in step has its `syncProblem`; Settings › Accounts shows it in amber ("Couldn't sync main's instructions", or its skills, or both; "Couldn't remove Warden's copies of main's instructions" for an account whose copies could not be taken out, switched off or removed; otherwise, while main's instructions and skills are not watched, "Warden can't watch main's CLAUDE.md and skills for changes") with the reasons in its tooltip and Retry, which shows busy while it runs and is announced when it has. Retry repeats what failed: the sync, or a switched-off account's clean-up (`POST /api/accounts/{id}/sync`, which also sets the watch up again when it failed); beside a Remove that failed while the account was switched on, it opens the same Remove confirmation the More menu does, and the removal (`DELETE /api/accounts/{id}`) runs again on confirm. Such a failed removal (`removal` on a switched-on account) stays on the account, whatever a sync does meanwhile, until a removal succeeds or its switch changes. When main's instructions and skills cannot be watched (the watcher cannot be set up, or a folder cannot be watched), the sync at start runs all the same, and every switched-on Warden account's `syncProblem.watch` says why, since later changes would not reach it.

## Using a limit reset

Only when the user confirms using a reset in the app (`POST /api/accounts/{id}/resets/use`); Warden never uses a reset by itself. Each use sends one request with a new random request id (a UUID), the login read for it and dropped with it, and follows no redirect; only a successful answer's body is read, capped at 64 KB, and an error's body never. `401`, `403`, `429` and `5xx` answer short reasons ("HTTP 429: rate limited"); the log says `{label}: reset used ({short name})` or `{label}: reset refused ({reason})`, never a token or id.

- **Claude** (main with Warden's own sign-in, checked and renewed as for a usage reading; a Warden account with the login in its own folder, never renewed: an expired one is not sent), as the Claude CLI sends it: `POST https://api.anthropic.com/api/organizations/{organizationUuid}/reset_rate_limits` with the usage request's headers (`Authorization: Bearer`, `anthropic-beta`, the CLI's `User-Agent`, `x-app: cli`) and `Content-Type: application/json`, body `{"program": "cedar_ember", "grant_id": "<grant id>", "request_id": "<request id>"}`. The organization is the one the sign-in's `oauthAccount.organizationUuid` names (Warden's own sign-in's for main). The grant id must match `^[a-z0-9_-]{1,40}$`, the request id `^[A-Za-z0-9_-]{1,64}$` and the organization's letters, digits and `-` (1 to 64); otherwise nothing is sent. Only `result: "reset"` is a success; `already_used`, `not_limited`, `cooldown`, `ineligible` and `unavailable` are said in plain words, and nothing else from the answer is kept.
- **Codex**, as Codex's own client redeems a banked reset (`openai/codex`, `codex-rs/backend-client`, `consume_rate_limit_reset_credit_by_id`), with the access token and account id from the account's `auth.json`: `POST https://chatgpt.com/backend-api/wham/rate-limit-reset-credits/consume` with the list request's headers (`Authorization: Bearer`, `chatgpt-account-id`, `User-Agent: codex-cli`) and `Content-Type: application/json`, body `{"redeem_request_id": "<request id>", "credit_id": "<credit id>"}`. The credit id must be letters, digits, `_`, `-`, `.` or `:` (1 to 128). Only `code: "reset"` is a success; `nothing_to_reset`, `no_credit` and `already_redeemed` are said in plain words.

## News

The official public changelogs, read without any sign-in: Claude's (`https://claude.com/changelog/rss.xml`), Claude Code's releases (`https://github.com/anthropics/claude-code/releases.atom`), Codex's (`https://learn.chatgpt.com/docs/changelog/rss.xml`) and the Codex CLI's releases (`https://github.com/openai/codex/releases.atom`, without its previews: a list of nothing else counts as read, with nothing new in it; Codex's changelog has them too, but has been published without the latest ones, so one in both is taken once). They are asked once a day, from 06:00 local time on, first about three minutes after Warden starts, and when the user asks (when none can be read, as without a network, again every half hour until one is); an unchanged one is not sent again (`ETag`). Claude's gives titles only, so each new entry's own page is read for its summary (the first 64 KB, at most 60 a check).

Then, when something is new, one `claude` run picks from it: at most one a day (a run that failed is tried again only when the user asks), on the first Claude account of Warden's, in Warden's order, that can take work; never main. The run has no tools and none of the user's setup (`--safe-mode`, `--tools ""`, no MCP servers, no slash commands, no saved session), in the empty folder `news` in the data folder, for three minutes at most. It is given the new entries (48 KB at most, the newest first; those left over wait for the next run), the installed and newest versions, what News already says, and the names and lines of the user's skills: nothing about projects, sessions, accounts or folders. Its answer is checked before any of it is kept: plain text, capped, each item tied to an entry it was given, a command only when it is plain, every word of it (values included) is one the entry writes, and it sets nothing about permissions, the sandbox or approvals. An answer in another form, or without one usable item, counts as a failed run and leaves the entries to pick from. A run is counted on disk before it starts; when that cannot be saved, none starts. The log says how many items were picked and the tokens used, never the text.

An entry's address is built from its id, never taken from a changelog or an answer, so a link always leads to one of those changelogs. A `--no-hooks` run, and one before setup is done, checks only when asked.

## Azure DevOps

The user's open work items, read with a personal access token the user makes and pastes into Settings › DevOps (Work Items: Read and Code: Read, one organisation). Warden only reads: every request it can send is one variant of `warden_core::devops::Request`, over HTTPS to `dev.azure.com` with the token as Basic auth, following no redirect. Those that are a `POST` (a query, and a batch of items by id, with their fields or also their links) change nothing. An answer may take 30 s, the one to the search for older items 150 s.

A reading is asked for by the open DevOps page, by the Overview while it has a session to show, and by the command palette (Ctrl+K) while it is open (every two minutes while the window is visible), never in the background; one runs at a time. It asks for the project's types with their states and which types are tasks (kept for 12 hours, read again when the user asks), then for the open items that are or once were assigned to the user (so one handed to a tester still shows, with who has it) and changed in the last 180 days, for those assigned to the user now, whenever they changed, their fields 200 at a time, and the parents of their tasks. The items once the user's that nobody has changed for longer take DevOps up to a minute or more to find in a large project, so the page asks for them apart once the others are here: at most every 12 hours, an hour after a search that failed. Only their ids are kept, in memory; every reading asks for their fields with the others'. An item is open while its state's category is neither Completed nor Removed. A task shows as the open item it belongs to, counted there and listed in `tasks`; one without such an item is an item of its own, and so is one whose item is in another project or in a state Warden does not know, so nothing hides under a closed item, and one directly in a release, which holds the work rather than being it. Last it asks for what all of these are in, up to eight levels: one batch by id for each level that is not here yet, closed ones too, but none that is removed or in another project.

Then it asks for the user's open pull requests and which items they are linked to, so a closed item stays, at the release, while one waits; a closed task counts for the item it belongs to. DevOps gives those links one pull request at a time: Warden keeps them in memory, and a reading asks for those of the new ones (25 at most) and again of the three asked for longest ago. A token without the right to read pull requests costs only those closed items, and the problem says what it lacks.

A session belongs to the items its name, its parent session's items or its branch give, and last its folder's name (`Session.workItems`): a number written on its own, with four digits or more (no year or date) or after a `#`, that is an item of the last reading or a task in one. A reading asks once, with one batch, for the numbers it does not explain itself (a closed task, or one somebody else has); one that is no task of the project's is not asked for again until the user asks for a reading, which asks for all of them again and keeps what they were if DevOps does not answer. The branch is read from the session's working folder when a prompt is sent and when the turn ends. Nothing about a session is ever sent but such a number.

An opened item is read with the list, and again when its last reading is 100 s old: the item with its links, its child items, its history (the last pages of it), then each linked pull request, its steps' too. A step's stage is the one the first word of its title names (analysis, design: `plan`; fix, development, implementation: `build`; test, QA: `test`; release, deploy: `release`), else the one of DevOps' own Activity field, else `build`. A step is `done` in a Resolved or Completed state, `todo` in a Proposed one, else `now`. Only the item opened last is kept, in memory.

The time chats work on items is counted from the first connection to an organisation (`countedSince`), on the memory sampler's beat (every 10 s): each session of a hook that is `working` adds the time since the last beat, a minute at most, to the numbers in its name, else its main session's, else its branch's or folder's. One that waits for a run it started adds nothing (the run does), nor does one silent for 30 minutes, whose end was never heard. Sessions side by side add up, as DevOps' estimates do here. Whose time it is is worked out when an item is opened, from the numbers the last reading explained: a step's own number is that step's; else it is the step that was open then, of those the user has or nobody (the one done first, then the one begun first; when none was open, one begun later, picked the same way, since a task is often made or set under way once its work goes on or is done); else the item's. Numbers of several items share the time evenly, also once one of those items is done and gone from the list: each reading keeps which items such numbers are in. A step's estimate is DevOps' Original Estimate; it was open from its Activated to its Resolved (else Closed) date.

The stage comes from the state's name by general words (tested, release: `release`; test, verify: `test`; discovery, analysis, design, ready for development: `plan`), else from its category (Proposed: `notStarted`; any other: `build`).

A refused token (`401`, `203`, a redirect or a sign-in page), one without the right to read work items (`403`), an unknown organisation or project (`404`) and a busy service (`429`, `503`) are said as a `DevOpsProblem`; the last items stay. A `Retry-After`, in a refusal or in an answer, is kept to before the next request, whoever asks for it, another connection and the search for older items included: up to five seconds are waited out within a reading, a longer wait ends it. The log says when reading an item took over 10 s, when Warden connected, with how many requests the first reading took, for how long and which was the longest, when it disconnected, and once why a reading failed and on what: never a name, title or token.

The token is kept in Windows Credential Manager (a generic credential named `Warden: Azure DevOps token`, with the data folder in brackets for any other than the default, the same however the folder is written), taken out only for a reading, and removed by disconnecting and by uninstalling. Titles, states and people stay in memory.

## The status hook

Each account's status hook runs `warden.exe` once per event, with the event's JSON on its standard input:

```sh
<warden.exe> event --account <id> --data-dir <data folder>
```

`warden event` keeps only the hook event's name, the session id, the working folder, the transcript path (a path; the file is never read or sent), tool names, subagent ids and types, the notification kind, `parent_session_id` from `WARDEN_PARENT_SESSION`, and `app_session_id` from `CLAUDE_CODE_HOST_SESSION_ID`, the Claude app's own id of the chat (`warden_core::pipe::HookEvent`). The parent id allows only letters, digits, `-` and `_`, at most 128 characters, and the app's id only `local_` and a UUID; anything else is dropped. The app's id stays in memory: it is not saved, logged or in an answer, which says only `inApp`. The prompt, tool inputs and outputs, and messages are skipped as the input is read and never leave the hook. It sends that to the core over a named pipe only the current Windows user can open (a security descriptor allowing that user alone; the first instance created exclusively, so nobody can take the name first), under a fresh name each start, written with the core's process id to `pipe.json` in the data folder. `warden event` connects only when the process at the other end is the one `pipe.json` names, waits for the core's one-byte answer, prints nothing and always exits 0: within a second however the core behaves, at once when Warden is not running. The core refuses a message with any other field. A Claude transcript inside the account's folder (no link on the way to it) is read only for its newest `custom-title` record, or without one its newest `ai-title` (Claude Code's own generated title; a custom title always wins, whichever is newer), keeping only the title, from where it was last read, on its session's events and when it changes on disk. Sessions and activity live in memory only.

The core finds each session's CLI process from the pipe: Windows names the process that connected (the hook's `warden.exe`), and its parent chain leads to `claude.exe` (or `node.exe` for an npm install) or `codex.exe`. Warden waits on that process (no polling): when it exits, its sessions end, two seconds later so late events arrive first. A Codex session becomes done; a Claude session that did not report its end (crashed or killed) goes at once. Only sessions whose process was not found are dropped after 24 hours without an event. A session seen only in a CLI's own session list (`source: 'list'`) is added if it was written to in the last 30 minutes and dropped once its last write is older than that (read for every account when Warden starts, before the hooks' pipe opens and before the first usage reading, so the first answer already has these sessions, each under its main session where a saved parent link names one; afterwards only on a refresh by hand, for accounts no status hook has reported). A main session that a shown delegated run's parent link names (saved, or in its event) but that is not in those lists is looked up by its id in the accounts' own session files, whatever its age (main's folder first; at start, and when a run the hook reports names it, once per id per start; only plain files and folders, no link, junction or other reparse point followed anywhere below the account folder, `projects` and `sessions` included, which the 30-minute lists keep to as well), and stays while one of its runs is shown, past the 30 minutes; once none is, the usual rule drops it, and it comes back with the run's next event from what was found, without another lookup (the last 400 found are remembered). A hook event for it takes it over, and the rules above apply from then on. A `Stop` heard after the session ended (`SessionEnd`, or its CLI exiting) changes nothing.

It is installed like the routing hook, in the same files and with the same backup: one group per event, after the user's own groups, each with one handler running that command with `"async": true` (in the background, so the turn never waits for it) and a timeout of 5 s.

- Claude events: `SessionStart`, `UserPromptSubmit`, `PreToolUse`, `PostToolUse`, `PermissionRequest`, `Stop`, `SubagentStart`, `SubagentStop`, `SessionEnd`.
- Codex events: the same less `SessionEnd`, which Codex does not have; `config.toml` gets a trust entry per handler, as for the routing hook (`<folder>hooks.json:<event in snake_case>:<group>:0`).

Installing or removing either hook writes both in one go, so the groups' places named in Codex's trust keys stay right. When that moves one of the user's own Codex hooks (Warden's group taken out from before it), the hook's existing trust entry moves to its new key with it, only for the same unchanged hook (its trusted hash does not depend on the place, so nothing new is trusted). With neither hook on, the files are put back byte for byte (or only Warden's entries are taken out, when they were changed since). Each file is read again just before Warden replaces it, so a change Claude, Codex or an editor made in between is kept (except one landing in the moment between that reading and the replacement: the CLIs take no lock Warden could wait for).

When Warden starts, it repairs its own outdated hook entries and logs the repair. Missing or untrusted wanted hooks stay visible on the account and can be repaired through its endpoint. There is no update note.

## Saved files

In the data folder: `--data-dir`, or `%APPDATA%\Warden`, shared by the server, the desktop app and `warden route`.

- `main-sign-in/`: Warden's own Claude sign-in. Only its `.credentials.json` may be renewed, by the holder of `server.lock`, and saved before use; each renewal is logged with when it holds until ("renewed Warden's sign-in to main; it holds until Fri 15:20"), and a refused one once ("Warden's sign-in to main was refused on renewal; sign in again"), never the login. Account login files are never renewed or written. No tokens are saved in any other Warden file.
- `settings.json`: version 2, app settings, `reserve` (0–50 in steps of 5, default 25), `workHours` (optional; a file without it, or with a value of the wrong shape or out of bounds, means every hour counts), `resetWarningDays` (1–14, default 3; missing, of the wrong type or out of range loads as 3), `accent` (default `blue`; missing or not one of the accents loads as `blue`), `showQuietSessions` and `pageTransitions` (both default `true`; missing or of the wrong type loads as `true`), `hiddenResetAccounts` (default none; missing or of the wrong shape loads as none, and an id no account has any more is left out of the state) and `soonestResetOnly` (default `false`; missing or of the wrong type loads as `false`), `devops` (the organisation's and the project's names while connected, never the token; missing or of the wrong shape loads as not connected), the small `main` record (label and remembered identity), and Warden accounts. Main is always `~/.claude`, id `main`, outside the account list. A Codex login remains separate even when its email matches main; `sameAsMain` compares Claude accounts. Older or unsupported future settings are set aside as `settings.json.bad` (then `.bad.1`, `.bad.2`, and so on, preserving earlier files) and setup starts again. Account ids use an `idGeneration` namespace after a set-aside and are never reused. Version 1 archives supply only the old folder list for one cleanup attempt; `settings-cleanup.json` records the attempted archives. The Codex app's folder is always excluded. Routing settings are no longer saved.
- `readings.json`: the last usage reading per account, its error, the identity-change flag, the account's limit resets (id, short name and expiry only), and `checkedAt` (when usage was last read for every account), for `warden route`. No tokens.
- `route-sessions/<session>`: one small file per session with what it was last told (a key, not the text), so `warden route` stays silent until something changes. At most 200 sessions, forgotten after 7 days.
- `hooks/<account id>.json`: the backup of each config file the hooks were written into, as it was before, so removal puts it back byte for byte.
- `logs/warden-<YYYY-MM-DD>.log`: the server's and the desktop app's log, one file a day in local time (a new one at local midnight; each line starts with the local time and its UTC offset, `2026-11-10 10:15:03 +01:00`), the last 5 days kept, at most 512 KB a day and 2 MB in all (a day's further lines are dropped; the oldest files go first). Written only by the running server; never a token, prompt, tool input or message.
- `window.json` (desktop app): the window's place, in physical pixels: `x`, `y` (its outer position), `width`, `height` (its inner size, the one from before maximizing while maximized), `maximized`, and `maximizedAt` (where the maximized window was, so it opens maximized on that screen). Written when the window closes, when Warden quits and before an update installs; a place no longer on any screen is not used, and the window opens at its default size, centred.
- `update/` (the installed desktop app): `installer`, a downloaded update waiting to be installed (removed at the next start), and `open-window`, left by Install and restart so the restarted Warden opens its window.
- `session-parents.json`: which main session started each delegated run (provider, the run's session id, its main session's id, when learned), so the sessions tree is whole again after Warden restarts. Session ids only; at most 200, each kept 24 hours.
- `memory/memory-<YYYY-MM-DD>.jsonl`: memory over time, one file a local day (a new one at local midnight), recorded every 10 s while Warden runs (window open or in the tray) and kept per minute: each series' highest value that minute. JSON lines, appended once a minute (a cut last line is skipped on reading): a series line when a series first appears that day or its names change (`MemorySeries`; the last line for a number counts), and one minute line for each minute of the day (`MemoryMinute`; a minute already written, after Warden started again within it or in the hour that repeats when daylight saving ends, is merged in memory only). Memory figures, account ids and labels, session ids, and session and project names (at most 64 characters; a word that reads like a path or a program, such as a folder in a title, becomes `…`) only; never a prompt, token, command line, path or process name. Kept 30 days (today's counted) and at most 20 MB in all (the oldest go first; checked at start and at midnight); a day holds at most 200 series, 1,440 minute lines and 6 MB. Today's minutes are also kept in memory. Each sample reads the computer's total and available memory. It takes one process snapshot if a hooked session has a known CLI or a remembered process was still running at the last snapshot. The snapshot gives process parents, start times and private memory (Windows' private bytes). Only processes linked to a session and Warden's own count. A child can inherit the session of a recently seen parent when the child's start time fits. Nothing else of another process is read. Nothing is read, written or removed through a link: a `memory` folder or day file that is a link or junction is left alone (and the failure logged once).
- `memory/linked.json`: the saved snapshot time and up to 2,000 running process links. Each link holds a process id, start time and index into a table of series with the same fields and name masking as the day files. Warden writes it atomically when the links change and saves the latest snapshot on shutdown. An empty set removes the file. On restart a process keeps its series when both its id and start time match. For a parent found missing, only a child's start time before the saved snapshot can qualify it to inherit the link. Unreadable, invalid, oversized (over 4 MiB), or unsupported files are ignored and logged once without their contents. Links and junctions are left alone. This file has its own cap and stays out of the day API and day-file cleanup.
- `worked.json`: how long chats worked on work items, while Warden is connected to Azure DevOps: the organisation, since when it counts, and for each set of numbers a chat's name (or the branch or folder used in its place) gives, the seconds worked in each five minutes of the day and, for several numbers, the item each was found to be in. No title, name, session, account or folder; a number may turn out to be no item. At most 500 sets and 50,000 five-minute marks (about 1 MB), those left alone longest let go first; the time then counts as complete only from after them. Written every five minutes at most and when Warden stops. Another organisation starts it over; disconnecting removes it.
- `news.json`: News: the changelogs' entries of the last 30 days (300 at most, 6,000 bytes of text each), what was picked from them (at most 12 picks and 20 others for 14 days, a dated one until its day has passed, and 6 tips for 30 days), when it was checked, picked and opened, and each changelog's `ETag` and newest version.
- `news/`: the empty folder the picking run starts in.
- `refresh.lock`: present while a background refresh runs.
- `in-step.lock`: held unshared while Warden writes an account's block or skill copies: by the server for each sync, by `warden unhook` while it takes them out.
- `in-step.stop`: left by `warden unhook`, so the running Warden keeps no account in step with main any more; cleared when Warden starts again.
- `pipe.json`: while the core runs, the name of its pipe and its process id, for `warden event`.
- `server.lock`: held open (unshared) by the running server, and by `warden refresh` while it runs. Only one server runs per data folder, and only one writer touches `readings.json` at a time: a refresh finds the server running and leaves usage to it; a server starting during a refresh waits for it (up to 30 s).

## The routing hook

Work goes to the account whose week resets soonest and still has room, so the allowance lost soonest is spent first (`delegation.order`):

- Who can take work: each switched-on Warden account that can run (not signed out, not signed in as someone else, not on main's own Claude account) below 90% of its 5-hour window and 100% of its week; and main while its usage is known, its 5-hour window below 90% and its week below its hand-off point, 100 less its reserve now, rounded down to a whole percent (`handOffAt`; the same number decides). The reserve shrinks with what is left of main's week before its weekly reset: the time left (a reset more than 7 days away counts as 7 days), or, with `workHours` set, the work hours left (each work day's window in local time, with Windows' offset at that moment) out of the work hours in a week. With no weekly reset known, main keeps its full reserve.
- Its deadline: its weekly reset. With no reading yet, or a weekly reset that has passed (it counts as 0%, including for an expired login), a week from now. An account with no weekly limit comes after every account with one, by its 5-hour room.
- The pick: the earliest deadline. Deadlines in the same hour tie: then the one with more room left (main's up to its hand-off point), then settings order, main first.
- Main works itself when it is the pick, or when no other account can take work; otherwise it delegates to the pick.
- Limit resets: an account (main too) whose week is at 90% or more, with a usable full or weekly limit reset that expires before its weekly reset, is ranked by that reset's expiry instead. Ranked first, on an account that cannot work without it, the reset is suggested (`suggestedReset`) and the work goes to the next account until the user uses it in the app; Warden never uses one itself. An account that still has room, or main below its hand-off point, takes the work at that deadline and spends its own room first, and only then is its reset suggested. A reset counts only when using it lets the account work again: it refills the week, and the 5-hour window too while that is at 90% or more, and the account's login can use it (an expired Warden login cannot). Once used, the account's readings refill (Claude's read again; a Codex account's, which come from its logs, show the limits the reset refills as unused until its logs say more) and it is ranked by its week again.

One group of two command handlers on `UserPromptSubmit` (every message), in the account's `settings.json` (Claude) or `hooks.json` (Codex), added after the user's own groups:

- `<warden.exe> route --account <id> --data-dir <data folder>` (timeout 10 s): prints the guidance when it changed for this session (read from `session_id` on stdin), otherwise nothing; nothing at all while the account's folder is signed in as someone else, or for an account Warden no longer has. Never fails the message.
- `<warden.exe> refresh --if-stale --account <id> --data-dir <data folder>` (async, timeout 60 s): when the readings are older than the usage interval and a minute, reads every account's usage once (never asking for limit resets: routing does not use them) and merges it into the readings as they are then.

In a Claude account (main), a second group on `PreToolUse` with `"matcher": "Bash|PowerShell|Monitor"`, also after the user's own groups, guards the session's commands:

- `<warden.exe> guard --account <id> --data-dir <data folder>` (timeout 10 s, not async, so Claude Code waits for it): reads `tool_name` and `tool_input.command` from stdin and refuses a command that would start `codex` on the Codex app's folder, printing `{"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": "..."}}`. Otherwise it prints nothing. It always exits 0, and anything it cannot read lets the command through.
- The command is read as its tool's shell reads it: Git Bash for Bash and Monitor, PowerShell for PowerShell, and cmd inside `cmd /c`. Redirections and their targets are not part of a command, and a quoted word starts a PowerShell command only after `&` or `.`. What runs in a process of its own keeps its changes to itself: Bash's `( )`, command substitutions and background commands (`&`), and a pipeline's commands (Bash and cmd). PowerShell's groups and subexpressions, Bash's `{ }` and cmd's `( )` share them. Conditions are not evaluated: every branch counts as run, in the order written.
- A `codex` run is a statement whose program is `codex` (with a path, or `.exe`, `.cmd`, `.ps1`, `.bat`), after prefix assignments, keywords (`if`, `then`, `else`, `elif`, `do`, `while`, `until`, `!`, cmd's `if` and its condition) and behind `env`, `exec`, `nohup`, `time`, `timeout`, `nice`, `stdbuf`, `sudo`, `command`, `npx`, `start`, `call`, `xargs`, `Start-Process` or PowerShell's `&` and `.` (with their flags and the values those take; in Bash also when quoted), also inside `( )`, `{ }`, command substitutions (`$( )` and backticks, quoted or not) and `bash -c`, `powershell -Command` and `cmd /c`, followed 16 levels deep. Quoted text, comments, heredoc bodies and PowerShell here-strings are not read as commands, and `command -v codex` is a lookup.
- Its `CODEX_HOME`: its own prefix assignment (or `env NAME=value`, quoted or not), else the latest earlier `export` or `declare -x` (Bash), `$env:CODEX_HOME =` (PowerShell) or `set` (cmd) (an `unset`, `env -u` (also `-uNAME`, `--unset=NAME`), `env -i`, `exec -c`, `Remove-Item Env:CODEX_HOME` or `$null` clears it; a quoted `'$env:CODEX_HOME = ...'` is only a string; a Bash assignment without `export` counts only while the variable is already in the environment, and `export -n` or `declare +x` takes it out; cmd's `set` takes the rest of the statement as one value; a PowerShell assignment first runs the command on its right; a subshell's or substitution's changes end with it), else the hook's own `CODEX_HOME` (a delegated run's). It is refused when there is none, it is empty, or it is the Codex app's folder (`~/.codex`) or a folder in it, compared as the real folders they are after `~`, `$HOME`, `$USERPROFILE`, `$env:USERPROFILE`, `%USERPROFILE%` and Git Bash's `/c/...` are expanded. A value with another variable or a command's output is let through, and so is a script the command runs. A network, device or NT path (other than this computer's own `\\localhost\<drive>$` shares) or a folder on another drive than the home folder's is never opened and is let through.
- The reason never repeats the command. It names the Codex account Warden's advice would give a delegated Claude run as `CODEX_HOME` (from the saved settings and readings), with the variable written for the tool's shell (`CODEX_HOME='<folder>'` before `codex`, or `$env:CODEX_HOME = '<folder>'` for PowerShell), or says Warden has no Codex account that can take work and to ask the user.

An earlier build's routing hook (route and refresh without the guard) counts as outdated, so Warden rewrites it whole when it starts.

How the CLIs run Warden's handlers (all three hooks):

- Claude Code: the exec form, `{ "type": "command", "command": "<warden.exe>", "args": ["route", "--account", "<id>", "--data-dir", "<data folder>"], ... }`: the program is started directly with those arguments and no shell, so paths need no quoting. It needs Claude Code 2.1.139 or later; with an older Claude CLI found (its version read from the files beside it), Warden writes no Claude hooks and a `cliTooOld` problem says so.
- Codex, which has no argument-list form: one line run by `cmd.exe /C`, paths with forward slashes, unquoted when they have nothing but letters, digits and `_.:/~-`, otherwise in double quotes. `cmd.exe` expands `%NAME%` even inside quotes, so Codex's hooks are refused (`500`) when `warden.exe` or the data folder has a `%` in its path.

Which shell Claude Code runs the AI's commands in is decided as Claude Code decides it, from files only (nothing is started), for the routing guidance's commands: Git Bash when `CLAUDE_CODE_GIT_BASH_PATH` (the account's `settings.json` `env`, then Warden's environment) names an existing `bash.exe`, `sh.exe`, `bash` or `sh`, when `Git\bin\bash.exe` is in `Program Files` or `Program Files (x86)` on the C: drive (Claude Code looks there whatever `%ProgramFiles%` says), or when `bin\bash.exe` sits beside the folder of the first `git` on PATH; PowerShell otherwise.

The routing advice runs only in main and stays silent while the decision and commands are unchanged: it names Warden's pick and why, in plain words, then a suggested limit reset for the session to tell the user about, then lists every switched-on Warden account, one line each, with its command and, for one Warden skips, why. Accounts skipped for their limits keep their command (the user may still choose them); one signed out, signed in as someone else, or on main's own Claude account gets no command. A Claude command also sets `CODEX_HOME` to a Codex account, the first in Warden's order that can take work, else the first in the list skipped only for its limits, so a tool inside the delegated run that starts Codex inherits it rather than the Codex app's folder; without such an account it sets none, and a Codex command carries no other. It says the user can always choose: work in main, or run on the account they name. Whenever it lists a command, its second line says to run a delegated command in the background and read its result when it finishes, since Claude Code stops waiting for a long command in the foreground, and its third that anything the session starts that runs Claude or Codex for it (a review script, or a bare command a document gives) is delegated work too, run with that account's variables, so it never falls back to a CLI's default folder, and that `codex` never runs without `CODEX_HOME`, since its default folder is the Codex app's account, and its fourth what to put in the placeholders: `<name>`, a few words saying what the run does, and `<task>`, the task (only `<task>` when no Claude command is listed, as Codex's command has no name). It holds no percentages, times or ages, so it changes only with the pick and why, the mode, a suggested reset, a skip, the accounts or a command. For example, while main's week resets soonest, in Git Bash:

```text
Warden: work in this session: main's week resets soonest of the accounts with room. If the user asks to delegate, Warden's pick is Second. The user can always choose: work here, or run on whichever account they name.
Run a delegated command in the background and read its result when it finishes; a long run in the foreground is cut off.
Anything you start that runs Claude or Codex for you (a review script, or a bare `codex` or `claude -p` command from a document) is delegated work too: run it with the same variables as that account's command above. Never run `codex` without `CODEX_HOME`: its default folder is the Codex app's account, not one of these.
Replace `<name>` with a few words saying what the run does, and `<task>` with the task.
- Second (Warden's pick): WARDEN_PARENT_SESSION='<id>' CLAUDE_CONFIG_DIR='<folder>' CODEX_HOME='<codex folder>' claude -p --permission-mode auto --name "<name>" "<task>"
- Codex work (skipped: near its 5-hour limit): WARDEN_PARENT_SESSION='<id>' CODEX_HOME='<folder>' codex exec --approve-for-me "<task>"
- Spare (skipped: signed out)
```

While main delegates the first line is "Warden: main is handing work off now (<why>), so run each task on <account> (Warden's pick: its week resets soonest of the accounts with room); here, only talk to the user and check results. Whenever the user asks, work in this session instead, or run on the account they name.", where <why> is "another account's week resets sooner than main's", "main keeps the rest of its week for the user", "main's 5-hour window is full" or "main's usage is unknown" (and the pick's, for an account without a weekly limit, "no account with a weekly limit has room, and it has none"). A suggested reset adds a second line: "Tell the user: Warden suggests using <account>'s <reset> on Warden's Overview, as it expires before <account>'s week resets. Using it gives <account>'s week back, and Warden ranks <account> again; until then, work goes as above." With nothing to delegate to, "Warden: no other account can take delegated work now, so work in this session. If the user names an account, run it there." Parent ids come only from hook stdin: ASCII letters, digits, `-` and `_`, at most 128 characters; a missing or invalid id omits the variable.

The guidance names the exact command for each account it sends work to, written for the shell the session's AI runs commands in, with the account's folder in single quotes and the CLI as found on PATH:

- Claude Code with Git Bash: `WARDEN_PARENT_SESSION='<id>' CLAUDE_CONFIG_DIR='<folder>' CODEX_HOME='<codex folder>' claude -p --permission-mode auto --name "<name>" "<task>"` (a `'` in a path written `'\''`).
- Claude Code in PowerShell, decided as above (`warden route` reads it for the session's account on every message; the preview with the hook setups), and Codex sessions (always PowerShell): `& { $was = $env:CLAUDE_CONFIG_DIR; $parentWas = $env:WARDEN_PARENT_SESSION; $codexWas = $env:CODEX_HOME; try { $env:CLAUDE_CONFIG_DIR = '<folder>'; $env:WARDEN_PARENT_SESSION = '<id>'; $env:CODEX_HOME = '<codex folder>'; claude -p --permission-mode auto --name "<name>" "<task>" } finally { $env:CLAUDE_CONFIG_DIR = $was; $env:WARDEN_PARENT_SESSION = $parentWas; $env:CODEX_HOME = $codexWas; } }`, so the variables are put back for the session's later commands. A quote in a path, straight or typographic, is doubled.

The examples show a Claude account with a Codex account to carry (without one, its `CODEX_HOME` parts are left out); a Codex account is the same with its own folder as `CODEX_HOME`, nothing more, and `codex exec --approve-for-me "<task>"`. Both run in each CLI's own unattended mode (`--permission-mode auto`, `--approve-for-me`), so a delegated run can edit inside the project within the limits that mode keeps, with nobody there to approve each step.

The shell is part of what a session was last told, so a session is told again when it changes.

For Codex, `config.toml` gets one `[hooks.state.'<folder>\hooks.json:user_prompt_submit:<group>:<handler>']` entry per handler (both path spellings) with `enabled = true` and `trusted_hash`, as Orca writes them.

## Uninstall

`warden unhook --data-dir <folder>` removes Warden's hooks from fixed main and every configured Warden account, restoring their backups, and takes Warden's block and skill copies out of every Warden account (main's folder is never written). Before anything else, before it even reads the account list, it stops the running Warden's syncs (`in-step.stop`) and waits, up to 30 s, for one under way to finish (`in-step.lock`): an account that sync adds is in the list, and nothing is written back behind it while that Warden still runs. It reads no login or usage files and makes no network calls. It also removes the Azure DevOps token of that data folder from Windows Credential Manager. It can run while the server holds its lock: the server reports the missing hooks and does not install them again. Version 1 folder lists are also used for cleanup. Main is always attempted, even if settings cannot be read or parsed; valid folders are still cleaned when another entry or hook fails. Unknown settings formats are preserved, and any cleanup failure returns a nonzero exit status.

The installer runs this command on `%APPDATA%\Warden` before removing its files. If cleanup fails, it shows one warning and continues; silent uninstall defaults to OK. An installer update keeps the hooks for the replacement app's startup repair.
