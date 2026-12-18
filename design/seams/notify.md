# The notification seam

**Question.** How does the core tell the wrapper that the person can act now, without writing a
log or choosing a device?

**Answer.** The core derives the attention set from the ledger. When it changes, the core sends
the wrapper a `Notice { card, rule, at }` for each entry that entered, and one `Free { card }` when
a card's entry leaves. The wrapper fills the `Notify` port: a desktop notification, a line in its
own log, or a recording in a test.

The requirements are `ATTN-*` and `NOTIFY-*` in
[`specs/03-service.md`](../../specs/03-service.md).

## The two sides

| side | what it knows |
|---|---|
| `domain` | the state, the assignment, and the one wait |
| `service` | the attention rules, the transition, and the dedupe identity |
| `ports` | `Notice`, `Free`, and `Notify` |
| `protocol` | the rule on each attention row, and the `Status` view's own-work section |
| `server` | the hub's log adapter |
| `shell` | the device adapter, grouped by card |
| `testkit` | the recording adapter |

## The record

```text
Notice { card, rule, at }
Free   { card }
```

`rule` is one `ATTN-*` id. `at` is the version of the entry that put the entry in the set. The
identity is `(card, rule, at)`. No notice carries a card body, a model's words, or a key.

## On the device

The shell hands each notice to Tauri's notification plugin (`tauri-plugin-notification` 2.4),
which sends it in a task of its own and drops the answer on every system, so the shell never
knows that the system showed a notice; it logs only the plugin refusing one before sending it.
The shell registers the plugin without the script it puts in each page, since a page never
raises a notice.

The device shows a notice under a name the plugin chooses by system and build. The shell logs
that name once at start (`shell.notices`), as a warning where the device may drop the notices
without a word (`shell.notices_may_be_dropped`).

| system | build | shown under |
|---|---|---|
| Windows | run from `target\debug` or `target\release` | "Windows PowerShell" |
| Windows | run from anywhere else | the app ID `app.thread-flow.shell`, which Windows knows only once the installer put it on the Start menu's shortcut; a copy that was not installed may have every notice dropped |
| macOS | without the `custom-protocol` feature (`tauri dev`) | "Terminal" |
| macOS | with it (`cargo xtask app`, the bundle) | the app ID, once macOS knows an app with it (`thread-flow.app` built or opened); not seen on this desk |
| Linux | any | the program file's name, through the desktop's notification service over D-Bus; not seen on this desk |
| Android, iOS | any | the app itself, through the plugin's phone side (`android/`, `ios/`): on Android in a channel of the app's own, on iOS shown even while the app is open. Android from version 13 and iOS show them only once the person allowed the app's notices, which the shell never asks, so until then the system may drop every notice. No core runs on a phone yet (`design/seams/screens.md`, "On a phone or tablet"), so the core raises none there; not seen on a device |

## Invariants

1. **No notice for work.** A wait on work that still has a next check is silent.
2. **One arrival, one leaving.** The person's turn arrives with one notice and leaves with one
   free.
3. **A restart is silent.** A set already true when the core starts is its baseline.
4. **The rule is in the spec.** Every notice names an `ATTN-*` id a reader can find.
5. **The wrapper decides how.** The core never writes a log or reaches a device.

## Failure classes and their oracle

| failure | the oracle |
|---|---|
| a notice for a build still polling | the service test that ticks a work wait and sees no notice |
| a notice on a restart | the service test that reopens the store and sees no notice |
| a repeated notice for one version | the fake's recording and the dedupe identity |
| a notice carrying card text | the notice's shape, and the test that formats it |
| a blocked card missing from the person's list | the service test for `ATTN-blocked` and its unmet need |

## Non-goals

- A mobile push channel, email notifications, or a preference screen.
- A second durable record of attention. The entries are the record.
- Changing the rules `needs.rs` already has. The attention module adds rules beside them.
