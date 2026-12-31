# Changelog

What changed in each Warden release, newest first.

## 0.8.4

### Fixes and improvements

- The usage bars on the Overview go on, pale, up to where each limit is heading by its reset. Their tooltips say it in words.
- The weekly limit's tooltip has a larger bar and how full the account's last six weeks were. It fills up from your next weekly reset.

## 0.8.3

### Fixes and improvements

- An open work item in DevOps is easier to read: its chats and steps on the left, its state, time, pull requests and activity beside them.
- Pull requests stand by the change they carry, with every branch it goes into and how far each is, merged ones too.
- The total time shows how much each stage took.
- Activity is a timeline with a line for each thing that happened.
- An item with many chats shows those that need you or work first, and folds the rest.
- Glitches have their own icon, a red fire.

## 0.8.2

### New

- Settings › App has Updates: your version, when Warden last checked, and a button to check for updates now, which then installs the new version.

### Fixes and improvements

- Tooltips are cards that are easy to scan, and say only what you cannot already see.
- Slim scrollbars everywhere, in tables and lists too.
- Warden finds updates sooner: it checks as it starts, every five minutes while its window is open, every half hour in the tray, and when you come back to its window.

## 0.8.1

### New

- The DevOps lists are trees: each item stands under what it is in, a bug under its release or a story under its feature, as deep as DevOps has it. Every branch folds, and a line under an item leads to what it has in the other lists. Active can still be shown by stage, kind or who.
- Ctrl+K finds anything from any page: work items, chats, pages and actions such as switching the theme. Enter opens it, and Ctrl+Enter opens a work item in Azure DevOps.
- "Open chat" at the end of a chat's line shows it in the Claude app.

### Fixes and improvements

- Drag the line between the DevOps list and an open item to give either more room. A double-click puts it back.
- An item's activity shows the last four things that happened, with a mark for each, and the rest on "Show more". The item also says what it is in, with a link there.
- Releases, support items and tasks have their own icons and colours.
- News no longer says that the Codex changelog could not be read when it holds only previews.

## 0.8.0

### New

- DevOps, a new page in the sidebar: your open Azure DevOps work items by stage, kind or who has them, with how long each has been so. What was handed to somebody else still shows, and so does a closed item while your pull request waits. Connect it in Settings › DevOps with a read-only token you make. Warden only ever reads from DevOps, and keeps the token in Windows Credential Manager.
- Open an item to see its steps, pull requests and activity beside the list.
- Each item shows the Claude and Codex sessions that work on it, found by the item's number in their name or branch. The items with a session that waits for you come first, and the sidebar counts them.
- An item's estimate stands next to the time Claude and Codex worked on it, for each step and in all, without the time they waited for you. Warden counts from the day you connect it.
- The Overview says under each session's name which work item it is for and how far that is, and a click opens it.

## 0.7.0

### New

- A new look for the whole app, light and dark: neutral greys with everything on cards, and colour only where it means something. Warden has a new icon too, a gate.
- Pick your accent colour in Settings › Appearance: blue, teal, orange, rose or graphite.
- The sidebar collapses to its icons, with the button at the top or Ctrl+B, and stays the way you left it.
- The Overview lists your accounts in one table. The sessions below are in groups, with the ones that need you first; each group folds.
- Memory shows its days on a strip, so any of the last 30 is one click away.

### Fixes and improvements

- No more dropdown menus: an account's Edit and Remove are buttons on its row in Settings.
- Long account names, emails and reset times on the Overview are shown in full.

## 0.6.0

### New

- News, a new page in the sidebar: once a day Warden reads Claude's and Codex's official changelogs and shows what is worth your time, what you must do by a date, what else is new, your installed versions with the update command, and a few tips. The picks come from one short Claude run a day on one of your other accounts, only when something is new; without one, the page shows the plain changelog. The sidebar counts what is new since you last looked.
- The Overview lists your own skills above Memory: each one's slash name and a line of what it is. Set the line with `short-description` under `metadata` in the skill's `SKILL.md`.

### Fixes and improvements

- The app is about an eighth smaller.

## 0.5.0

### New

- Warden now stops your main account's Claude sessions from starting Codex on the Codex app's account: before each shell command, it refuses one that would run `codex` without `CODEX_HOME`, or with the Codex app's folder, and says which of your Warden Codex accounts to use instead. Warden adds this to main's routing hook when it starts.

## 0.4.1

### Fixes and improvements

- Codex runs that delegated work starts for itself, such as a review, now use one of your Warden Codex accounts instead of the Codex app's account: each Claude command Warden suggests also names a Codex account, and the advice says never to run Codex without one.

## 0.4.0

### New

- Warden keeps your other accounts in step with main: each switched-on Claude or Codex account follows main's CLAUDE.md and gets copies of main's skills, so delegated work runs with your instructions. Settings › Accounts says when an account could not be synced, with Retry.

### Fixes and improvements

- A session whose turn has ended no longer shows as working while background tasks run: it did not work reliably, so the session is idle again when its turn ends.
- The window uses almost no CPU while no session works: the Sessions legend's spinner stays still until one does.

## 0.3.1

### New

- A Claude session whose turn has ended while a background task still runs (a gate, a build, a background subagent) now shows as working, with what runs in Doing now, for example "Background: 1 shell, 1 subagent".

### Fixes and improvements

- A Doing now line too long for its column shows in full in a tooltip, on hover and keyboard focus.

## 0.3.0

### New

- Settings has three sections, App, Appearance and Accounts, and a button beside Settings switches between light and dark.
- The Memory page shows sessions under their account: open an account to see which of its sessions used the memory. The table's checkboxes choose what the chart shows, and Warden remembers them.
- Warden's own memory has a small chart and a row of its own on the Memory page, and the Computer figure can draw the computer's memory in use on the chart.
- Processes a session left running keep counting for it after Warden restarts.

### Fixes and improvements

- The window uses less memory and less CPU: it draws on the CPU, spinners cost less to animate, and Codex usage readings that change nothing no longer reload it.
- The Overview's usage bars line up again, and an idle login's reading age moved into its bars' tooltip.
- The sidebar's theme button lights and presses like Settings.
