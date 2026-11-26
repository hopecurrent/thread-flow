# 0002. Email is the first channel

- Status: Accepted
- Date: 2026-11-26
- Affects: channels, core, program, store, screens
- Specs: a new specification for the email channel; `specs/03-the-core.md`; `specs/04-the-program.md`

## Context

Email is the first place Thread Flow has to prove itself: intake, task creation, assignment,
drafting, approval, sending, waiting, and reply matching. It is also the first connector with real
privacy risk and real provider variance.

There is no email adapter today. The existing Banty port is a stand-in for messages to other
people; it writes an outbox and sends nothing. It is not an email client.

## Decision

Email is one adapter behind a channel port.

The first adapter is generic IMAP and SMTP, with a local maildir adapter for tests. Gmail and
Outlook APIs come later, when OAuth and provider review are worth the cost.

Email is normalized into the thread model from ADR 0001. The adapter owns sync cursors, folder
selection, flag mapping, and reply headers; the rest of Thread Flow sees threads and messages.

The first intake is manual: the person opens a thread and asks Thread Flow to make tasks from it.
Suggested intake comes next. Automatic triage and automatic sending come later.

Reading a mailbox and creating a draft may happen alone. Sending proposes and waits for the person
unless they grant that channel account a send permission. Sending is never retroactively approved.

After a send, the assignment enters waiting-on-external. A reply, a deadline, or the person's
decision changes it. A task that sends a message does not end at send time.

## Consequences

- Account setup, secret storage, folder mapping, and sync state become first-class settings.
- Reply matching depends on `Message-ID`, `In-Reply-To`, and `References`, with an external-id
  fallback.
- HTML bodies must be sanitized and remote content blocked before display.
- Attachments need size limits, type checks, and a storage policy.
- The email path is testable end to end with maildir and recorded model replies.
- Provider differences become adapter tests, not dispatcher branches.
- A per-channel privacy policy decides which providers may see email content.

## Alternatives considered

- Gmail and Outlook APIs first. Rejected for 0.0.0: OAuth, app registration, and provider review
  slow the first proof.
- Treat email as an external agent. Rejected: Thread Flow would lose the thread, permissions, and
  approval path.
- Auto-triage on day one. Rejected: false positives would teach the person to distrust the
  dispatcher before it has earned any.
- Send without approval by default. Rejected: too much trust for a first connector.
