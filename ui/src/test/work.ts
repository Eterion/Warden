// Work items for tests: the user's own bug being built, in the list and opened, with only what a test cares about given.
import type { OpenedItem, WorkEvent, WorkItem, WorkPull, WorkStep } from '../api';
import { NOW } from './state';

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
  tasks: 0,
  pullsWaiting: 0,
  ...over,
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
  ...over,
});
