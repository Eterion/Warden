// Work items for tests: the user's own bug being built, in the list and opened, with only what a test cares about given.
import type { OpenedItem, Session, WorkEvent, WorkItem, WorkPull, WorkStep, WorkTime } from '../api';
import { NOW } from './state';

/** A chat of main's that works on item 1. */
export const chat = (over: Partial<Session> = {}): Session => ({
  parentId: null,
  id: 'c1',
  provider: 'claude',
  accountId: 'main',
  signedInAs: null,
  state: 'working',
  doing: 'Editing files',
  project: 'shop',
  name: '1 the bill',
  startedAt: NOW - 30 * 60_000,
  lastEventAt: NOW,
  waitingSince: over.state === 'waiting' ? NOW - 12 * 60_000 : null,
  endedAt: null,
  subagents: [],
  source: 'hook',
  workItems: [1],
  inApp: false,
  ...over,
});

export const workItem = (over: Partial<WorkItem> = {}): WorkItem => ({
  id: 1,
  kind: 'bug',
  typeName: 'Bug',
  title: 'The bill is wrong',
  state: 'Active',
  stage: 'build',
  assignee: over.mine === false ? 'Tess Lund' : 'Ada Berg',
  mine: true,
  since: NOW - 60_000,
  changedAt: NOW - 60_000,
  parent: null,
  tasks: 0,
  pullsWaiting: 0,
  ...over,
});

/** Minutes estimated and worked; none of them, unless given. */
export const time = (estimate: number | null = null, worked: number | null = null, partial = false): WorkTime => ({
  estimate,
  worked,
  partial,
});

export const step = (over: Partial<WorkStep> = {}): WorkStep => ({
  id: 2,
  kind: 'task',
  typeName: 'Task',
  name: 'Fix',
  title: over.name ?? 'Fix',
  stage: 'build',
  progress: 'now',
  state: 'Active',
  assignee: over.mine === false ? 'Tess Lund' : 'Ada Berg',
  mine: true,
  time: time(),
  ...over,
});

export const pull = (over: Partial<WorkPull> = {}): WorkPull => ({
  id: 700,
  title: 'Split the bill',
  state: 'review',
  repository: 'Shop front',
  target: 'main',
  at: NOW - 60_000,
  ...over,
});

export const event = (over: Partial<WorkEvent> = {}): WorkEvent => ({
  at: NOW - 60_000,
  kind: 'changed',
  by: null,
  state: null,
  stage: null,
  progress: null,
  handedTo: null,
  step: null,
  pullRequest: null,
  ...over,
});

export const openedItem = (over: Partial<OpenedItem> = {}): OpenedItem => ({
  id: 1,
  kind: 'bug',
  typeName: 'Bug',
  title: 'The bill is wrong',
  state: 'Active',
  stage: 'build',
  assignee: 'Ada Berg',
  mine: true,
  since: NOW - 60_000,
  steps: [],
  pullRequests: [],
  morePullRequests: 0,
  pullRequestsRefused: false,
  activity: [],
  time: time(),
  ...over,
});
