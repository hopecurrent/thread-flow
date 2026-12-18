# The specification of Thread Flow's email channel

**Reader.** Anyone who builds or changes the mailbox account, the mail port, the Inbox screen, or
the email read path. After reading, they can connect a mailbox and read its threads and messages
in Thread Flow.

MUST, MUST NOT, and SHOULD in capitals have the meaning that RFC 2119 and RFC 8174 give them, and
stand only in requirements. Requirements start with their ids, and sit in sections 2 and 4. The
Summary and sections 1 and 3 are informative: they explain, and require nothing. Every paragraph
marked *Informative* is informative too, and so is every example.

## Summary

Email is the first channel. One mailbox account is a resource the person owns, as
[`specs/06-resources.md`](06-resources.md) defines resources. The mail port reads an account into
one normalized thread and message shape, so no screen depends on Maildir or IMAP.

The first release reads, and answers. A person adds a mailbox in Settings, opens the Inbox, and
reads one thread. From a thread, the person can make a card: the card maker reads the thread and
drafts the work, and the person edits and adds the card. The character that does the card may
write a reply. Sending is proposed by default: the person approves it, the adapter sends it, and
the card waits for an answer. A reply that names the sent message resumes the card.

## 1. Words

Every word that [`specs/03-service.md`](03-service.md) and
[`specs/06-resources.md`](06-resources.md) define keeps its meaning here. This spec's own words
follow.

| word | meaning here |
|---|---|
| mailbox account | one address and how Thread Flow reaches it |
| mail port | the service's read-only port over mailbox accounts |
| thread | one conversation, with a stable id and its messages |
| message | one email, normalized to text and attachment names |
| thread id | the external key that groups a thread's messages |
| Inbox | the view of every enabled mailbox's threads |
| unread | a thread whose latest message the mailbox marks unseen |
| thread to task | the action that makes a draft card from one thread's messages |
| draft | one reply a character wrote: its recipients, subject, body, and the message it answers |
| send | the mail port's one write: it hands one draft to the account |
| sent folder | the Maildir folder a Maildir account's sent messages go to |
| sent message | one message a send wrote, named by the message id the service generated |
| waiting on external | a card whose send no reply has answered yet |
| reply | a message whose references name a sent message |

## 2. Requirements

### 2.1 A mailbox account

**`MAIL-account`.** A mailbox account MUST hold an id, a label, an address, its kind, whether it is
enabled, and the fields its kind needs:

- a Maildir account MUST hold a folder path
- an IMAP account MUST hold a host, a port from 1 to 65535, a user, and a folder, which defaults
  to `INBOX`

**`MAIL-validate`.** The service MUST refuse a mailbox account whose id is not a resource id, whose
label is not a resource name, whose address is empty, over 320 bytes, or holds a control character,
or whose kind's fields are missing or do not fit. It MUST refuse an IMAP key variable that is not
1 to 128 bytes of uppercase ASCII letters, digits, and `_`.

**`MAIL-key`.** An IMAP password MUST come from the environment variable the account names. The
account MUST NOT hold the password, and the service MUST NOT write it to a view, an entry, or a log.
A missing or empty key MUST fail as a mailbox that cannot be read.

**`MAIL-resource`.** A mailbox account MUST be a resource whose kind is `mailbox` and whose source
is `user`. It MUST NOT be a built-in resource.

### 2.2 The read port

**`MAIL-port`.** The service MUST read every mailbox through one mail port with three operations:
list an account's threads, open one thread, and test an account. The port MUST NOT change a
mailbox.

**`MAIL-thread`.** A thread summary MUST hold its thread id, subject, participants, the time of its
latest message, its message count, and whether its latest message is unread. An opened thread MUST
hold its id, subject, participants, and every message.

**`MAIL-message`.** A message MUST hold its external id, sender, recipients, subject, arrival time,
plain-text body, and attachment names. A time MUST be RFC 3339 in UTC. A body MUST hold no markup
and MUST be empty when the message has no text part.

**`MAIL-group`.** The adapter MUST group a message by the first message id in its `References`
header, else its `In-Reply-To` header, else its own `Message-ID`, else its file name or IMAP uid.
That key MUST be the thread id. A thread's messages MUST be oldest first. A summary's subject MUST
drop leading `Re:`, `Fw:`, and `Fwd:` words, whatever their case.

**`MAIL-maildir`.** The Maildir adapter MUST read regular files in `new` and `cur`, MUST treat a
file in `new`, or one in `cur` without the `S` flag, as unread, and MUST skip a file it cannot
parse as a message. The adapter MUST read a file's flags after `:2,` in its name, and from no
other mark. A path that is a file, or that goes through one, MUST fail with words that say the
path is not a folder, on every system.

**`MAIL-maildir-names`.** On a device whose file names cannot hold `:`, the Maildir adapter MUST
refuse each operation at its start, before it reads or writes anything, with words that say the
device's names cannot hold `:` and that Thread Flow can read the mailbox over IMAP. It MUST NOT
read a message's flags after another mark, and MUST NOT keep a name in which another mark
replaces `:`.

*Informative.* The Maildir standard keeps a message's flags after `:` in its file's name, so only
a system whose names hold `:` can keep a Maildir. Some programs use `;`, `!`, or `-` instead where
names cannot hold it, but they agree on none of them, so nothing can read a Maildir another
program wrote there without a guess, and the adapter reads the flags from the name and never
guesses them. Windows is such a system.

**`MAIL-imap`.** The IMAP adapter MUST connect over TLS 1.2 or later and MUST refuse a server whose
certificate the system's own verifier refuses (decision 0028). It MUST open the account's folder
to read only, read at most the 200 most recent messages, and sign out. It MUST NOT mark a message
seen or change a mailbox. It MUST ask for each message's flags, and a message without the `\Seen`
flag MUST be unread.

**`MAIL-imap-wait`.** Each attempt to connect to one of a mail server's addresses, and each read and
write after it, MUST end within 10 seconds. A server that does not answer in that time MUST fail as a mailbox that cannot be read,
with words that say so.

**`MAIL-test`.** A test MUST answer in one line and MUST read no message body. A Maildir test MUST
say the folder is not there when it is not. An IMAP test MUST open the folder to read only
and name its message count. A test MUST NOT send mail.

### 2.3 The Inbox and one thread

**`MAIL-inbox`.** The service MUST send an `Inbox` view holding every mailbox account and the threads
of every enabled account, newest first across accounts. An account that cannot be read MUST fail
the view with `ErrorKind::MailFailed`. A disabled account MUST NOT be read.

**`MAIL-open`.** The service MUST send a `Thread` view for one account and thread id. A missing or
disabled account MUST fail with `ErrorKind::MailFailed`. A thread the adapter cannot find MUST fail
the same way. A thread view's messages MUST be oldest first.

**`MAIL-settings`.** The Settings view MUST hold every mailbox account. A settings operation MUST
add, replace, remove, or test one mailbox account. A refused operation MUST change nothing. A test
MUST read the mailbox and MUST NOT keep a test result.

### 2.4 A thread into a card

**`MAIL-to-task`.** The service MUST take a `FromThread` intent naming one enabled account and one
thread id, and MUST make a draft card from that thread. The card's work MUST be the thread's
subject, or a fixed title when the subject is empty. The card MUST stand as a draft the person can
edit and add, so the action MUST NOT add the card on the person's behalf.

**`MAIL-to-task-prompt`.** The card maker's first message MUST hold the thread's subject, its
people, and every message in order with its sender, recipients, subject, time, and body. The
message MUST be bounded at 8192 bytes and MUST be cut on a character boundary when the thread is
longer. The card's session MUST keep that message, so the card records the thread it came from.

**`MAIL-to-task-once`.** A second `FromThread` intent under the same request key MUST make no
second card and MUST answer with the first card's screen. A thread or account that cannot be read
MUST fail with `ErrorKind::MailFailed` and MUST make no card.

### 2.5 The write path

**`MAIL-draft`.** A draft MUST hold its recipients, its subject, its body, the message id the service
generated for it, and the message id it answers with the thread's references. A draft MUST name at
least one recipient. A recipient MUST be an address of at most 320 bytes with no control character.

**`MAIL-send`.** The mail port MUST have a send operation that takes one account and one draft and
returns the message id it sent. A send MUST NOT change the thread the draft answers. A Maildir
adapter MUST write the draft as one message in the account's sent folder, creating the folder when
it is not there. An IMAP adapter MUST send the draft over SMTP when it sends; until it can, it
MUST answer with words that say so and MUST NOT write anything.

**`MAIL-email`.** A character whose card came from a thread MUST have an `email` tool: one call
names the recipients, the subject, and the body. The service MUST treat the call as a send action, so
the person's permission decides. The service MUST send only when the person allows the call. A card
that did not come from a thread MUST refuse the call and send nothing.

**`MAIL-sent`.** The service MUST keep each send in the card's session: the message id, the account,
the thread, and the time. A send MUST be kept before the card goes on. The service MUST NOT keep a
draft or a message body in the send's record.

**`MAIL-wait`.** A card MUST stand as waiting on external while it holds a send no reply answers.
The wait MUST be the card's assignment wait, named `WaitOn::Person` for the message's recipients
(`ASG-wait`); a card MUST NOT keep a second wait for the channel. A card's run that ends after a
send MUST NOT report the card done (`ASG-wait-done`). A reply MUST wake the wait (`ASG-wake`). A
card whose every send is answered MUST NOT stand as waiting.

**`MAIL-match`.** Reading the Inbox MUST look for a reply to each send the cards keep. A reply
MUST be a message whose `References` or `In-Reply-To` names the sent message id. A reply MUST
answer its send once. When a reply answers a send, the service MUST keep the reply in the card's
session and MUST start the character's run on the card again, so the character reads the reply and
reports the work done.

## 3. What is not protected

This spec makes no security claim, so it names no attacker.

- **A mailbox password.** An environment variable is visible to the process and to anything that
  can read its environment.
- **An email body.** Email can carry markup, links, and scripts. The screens show the text as
  text, and no message is executed.
- **A sender.** The `From` address is what the message states; it is not verified.
- **A Maildir folder.** Thread Flow reads the files the operating system lets it read.
- **A remote mailbox.** IMAP trusts the TLS connection and the host it reaches.
- **A message between reads.** The read path holds no message. A change in the mailbox shows on
  the next read.

## 4. Tests

Each test's name or its doc comment holds the id it covers.

**`MAIL-tests`.** The mail tests MUST cover `MAIL-account`, `MAIL-validate`, `MAIL-key`,
`MAIL-resource`, `MAIL-port`, `MAIL-thread`, `MAIL-message`, `MAIL-group`, `MAIL-maildir`,
`MAIL-maildir-names`, `MAIL-imap`, `MAIL-imap-wait`, and `MAIL-test` with a Maildir folder, a fake, or a mail server the
test starts on loopback, and never the network.

**`MAIL-view-tests`.** The Inbox and thread tests MUST cover enabled and disabled accounts, newest
first, oldest first, a missing thread, a missing mailbox, and the mail failure shape.

**`MAIL-to-task-tests`.** The thread-to-task tests MUST cover the draft card it makes, the work it
takes from the subject, the prompt that carries the thread, one card under one request key, and a
thread that cannot be read. They MUST NOT reach the network.

**`MAIL-send-tests`.** The write-path tests MUST cover `MAIL-draft`, `MAIL-send`, `MAIL-email`,
`MAIL-sent`, `MAIL-wait`, and `MAIL-match` with a Maildir account or a fake. They MUST NOT reach
the network.
