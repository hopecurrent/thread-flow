# The channels seam

**Question.** How does a channel become threads and messages?

**Answer.** Email is the first channel. A mailbox account is a resource; the mail port reads its
threads and messages into one normalized shape and sends a draft, and `channels` is the adapter for
Maildir and IMAP. A thread is grouped by the message a reply names, its messages are oldest first,
and a draft is checked before anything is written.

The requirements are `MAIL-*` in [`specs/07-channels.md`](../../specs/07-channels.md), with
`ASG-wait`, `ASG-wait-done`, and `ASG-wake` for the wait a sent message enters. ADR 0002 decides
that email is the first channel; ADR 0001 decides that a thread is first class.

## Invariants

1. **A mailbox account is a resource, and its secret is a reference, never a stored value**
   (`MAIL-resource`, `MAIL-key`). The account holds `key_env`, the name of the environment variable;
   `an_imap_account_with_no_key_in_the_environment_says_so_before_connecting` holds that no
   connection is tried first.
2. **A thread groups the messages that name the same root, and answers them oldest first**
   (`MAIL-thread`). Held by
   `a_maildir_reads_as_one_thread_with_its_messages_oldest_first` and
   `one_thread_keeps_its_messages_oldest_first_with_their_bodies_and_attachments`
   (`crates/service/tests/mail.rs`).
3. **A summary counts its messages and lists each participant once** (`MAIL-group`). Held by
   `a_message_keeps_its_references_and_each_recipient_once` and
   `the_inbox_lists_the_enabled_mailboxes_and_their_threads_newest_first`.
4. **A draft is checked before anything is written** (`MAIL-draft`). Held by
   `a_draft_that_does_not_fit_is_refused_before_anything_is_written`; the bounds are
   `ADDRESS_BYTES` and `SUBJECT_BYTES` in `crates/ports/src/mail.rs`, and the control characters are
   refused.
5. **A Maildir send writes one message into the account's `sent` folders; an IMAP account cannot
   send yet** (`MAIL-send`, `MAIL-sent`). Held by
   `a_maildir_sends_a_draft_into_its_sent_folder` and `an_imap_account_cannot_send_yet`.
6. **Unread is read from the folder and from the file's flags, not guessed** (`MAIL-message`). Held
   by `a_maildir_reads_unread_from_the_folder_and_the_file_name` and
   `an_imap_thread_is_unread_as_the_server_says`.
7. **A missing mailbox is an answer with words for a read and a test, and an empty list for a
   listing** (`MAIL-open`, `MAIL-test`). Held by
   `a_maildir_folder_that_is_not_there_says_so`,
   `a_maildir_folder_that_is_not_there_reads_as_no_threads`, and
   `a_maildir_path_that_is_a_file_says_so`.
8. **A message's body is plain text, and the adapter never panics on bytes it cannot parse.**
   `parse` returns `Option`, so a message it cannot read is skipped. No test feeds random bytes;
   proposal: a property test that any byte string either parses to a message or is `None`, with no
   panic.
9. **A sent reply is the same wait after a restart** (`ASG-wait`, `MAIL-wait`). Held by
   `a_wait_is_the_same_wait_after_a_restart` and `a_reply_answers_the_send_and_starts_the_character_again`.

10. **Reading a mailbox leaves it as it was** (`MAIL-imap`). The folder is opened with `EXAMINE` and
    the bodies fetched with `BODY.PEEK[]`. Held by `reading_an_imap_folder_marks_no_message_seen`
    (`crates/channels/src/tests.rs`), against a server that marks a message seen as RFC 3501 says.
11. **A silent mail server is given up on** (`MAIL-imap-wait`), since the read runs under the
    service's one lock. Held by `a_mail_server_that_says_nothing_is_given_up_on`. The connection's
    own reads tell when the server leaves a TLS handshake unanswered, since they keep whether one ran
    out of time: one TLS library hands the half-done handshake back, another a failure whose error
    does not lead to the timed-out read.
12. **The adapter keeps a Maildir only where a file's name holds `:`** (`MAIL-maildir-names`). The adapter
    asks the system part (`name_holds`) and, where names cannot hold it, refuses every operation
    before it reads or writes; it never reads flags after another mark, since programs agree on no
    other. A path that is a file, or goes through one, is not a folder on every system: where the
    system says only that the path is not there, the adapter asks about the path's nearest ancestor
    that is there.

## Illegal states and their mechanism

| illegal state | the mechanism that makes it unrepresentable or refused |
|---|---|
| a password stored in a mailbox record | the record holds `key_env`; a test asserts the missing key is named before a connection |
| a thread whose messages are out of order | the adapter sorts by time, then by id, on every read |
| a participant listed twice | the participant list is deduplicated by address |
| a draft with an empty recipient, an oversized address or subject, or a control character | `Draft::check` returns its words before a write |
| a send over an account that cannot send | the adapter answers `Err` for IMAP; no message is written |
| a message with no id | the file name or the IMAP uid is the id, so a message is never nameless |
| a malformed message reaching the service | `parse` returns `None`; the message is skipped rather than guessed at |
| two cards made from one thread | the service's request key makes the second card a no-op (`MAIL-to-task-once`) |

## Failure classes and their oracle

| failure class | oracle |
|---|---|
| the folder is absent, or a path is a file | `a_maildir_folder_that_is_not_there_says_so`, `a_maildir_path_that_is_a_file_says_so` |
| the device's file names cannot hold `:`, which a Maildir's flags need | the adapter refuses every operation at its start, in words (`MAIL-maildir-names`); no test holds it yet |
| the key is not in the environment | `an_imap_account_with_no_key_in_the_environment_says_so_before_connecting` |
| IMAP takes the connection and does not answer | `a_mail_server_that_says_nothing_is_given_up_on` |
| IMAP refuses the sign-in or the folder | the adapter's words; no test covers them yet |
| a draft does not fit | `a_draft_that_does_not_fit_is_refused_before_anything_is_written` |
| a thread is not in the mailbox | `a_thread_that_is_not_in_the_maildir_says_so` |
| a thread does not become a card | `a_thread_that_is_not_there_makes_no_card` and `a_thread_asked_for_twice_makes_one_card` |
| a card that did not come from a thread tries to email | `a_card_that_did_not_come_from_a_thread_refuses_to_email` |

## Non-goals

- No scheduling or polling. The service starts an outside read; `OUT-*` owns its cursor.
- No message authoring beyond a plain-text draft: no HTML, no template, no signature.
- No attachment content. An attachment is a name in the normalized message.
- No SMTP yet and no Gmail or Outlook API. Maildir sending is built; the port's IMAP send is refused
  with words (see `design/architecture.md`).
- No mailbox triage, filtering, or automatic label. A person turns a thread into a card.
- No mail store of its own. The mailbox is the record; what thread became a card is an entry
  (`MAIL-to-task`).

## Checks

| check | what it holds |
|---|---|
| `cargo xtask test channels` | the Maildir read, send, and refusal cases |
| `cargo xtask test service --test mail` | the inbox view, the thread-to-card path, its once-only rule, and the wait |
| `cargo xtask test server` | the end-to-end path, when a kept tape carries it |
| `cargo xtask check` | the full run, including coverage and the mutation check |

No check holds that a test reaches no network. The Maildir tests touch only a temporary folder. The
IMAP tests in `crates/channels/tests` stop before connecting because no key is set, and those in
`crates/channels/src/tests.rs` hand the adapter a session to a server on loopback.
