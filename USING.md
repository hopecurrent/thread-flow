# Using Thread Flow

One workflow, start to finish: an email thread becomes a card, a character drafts a reply, you
approve it, and the card waits for the answer. Everything else is a variation on it.

This is a guide, not a spec. `specs/` says what each part is and does; this says what to press.

## The workflow

### 1. Connect a mailbox

Open **Settings** and find **Mailboxes**. Choose **Add a mailbox**, set **Kind** to **Maildir**,
give it a **Name** and an **Address**, and set **Folder** to the Maildir's folder. Add it.

A Maildir is a folder with `new`, `cur`, and `tmp` inside. Any mail program's Maildir works; so
does one you make by hand. An **IMAP** mailbox needs its host, port, user, and the name of the
environment variable that holds its key.

Choose **Test** beside the mailbox to see whether Thread Flow can read it. A mailbox that cannot
be read says so; the Inbox says so too.

### 2. Read the Inbox

Open **Inbox**. Every enabled mailbox's threads are there, newest first, each with its mailbox and
its message count. An empty Inbox means no mailbox is connected, or none has a thread.

### 3. Open a thread

Choose a thread. You see its participants, then its messages oldest first, each with its sender,
recipients, time, and body. Attachments are named.

### 4. Make a card from the thread

Choose **Make a card**. The card maker reads the thread and drafts the work: the subject becomes
the card's title, and the thread's messages become its first message. You land on the card.

### 5. Agree the draft

The card's **The conversation** shows what the card maker made of the thread. **Say more** adds
your words; **Who does it** lets you pick the doer. When it reads right, choose **Add it**.

The card is now requested. If a character is set to do it, its turn starts.

### 6. Let the character draft the reply

The character reads the thread and works. When it wants to send an email, it proposes one: the
card shows the request under **Your moves**, with the recipients and the subject. Nothing is sent
until you choose **Allow**. **Refuse** sends nothing and the character hears why.

### 7. Watch the card wait

After the send, the card says **Waiting for a reply from outside. The card goes on when one
arrives.** It is not finished: the character finished its turn and the answer comes later.

### 8. Let the reply resume the card

When a message answers the sent one, open the **Inbox** again. Thread Flow matches the reply to
the card and starts the character on it, so the character reads the answer and reports the work
done. The card's wait is over.

## If you get lost

| Screen   | What it is for                                        |
| -------- | ----------------------------------------------------- |
| Home     | The one thing that wants you first, and why           |
| Inbox    | Every mailbox's threads, newest first                 |
| Cards    | The cards that are not finished, what needs you first |
| Status   | Every card's state, the faults, and the spend         |
| New card | Say the work in a line, without a thread              |
| Settings | Providers, characters, roles, and mailboxes           |
| Help     | The words the app uses, and the limits                |

## What this workflow needs

- **A mailbox**, Maildir or IMAP, reachable from the machine running Thread Flow.
- **A provider and a character** for the character's turn. Settings has both: add a provider
  profile and its key's environment variable, then clone a character template and assign it the
  **Doer** role. With no provider, you can still read the Inbox and make cards; no character runs.

## Limits worth knowing

- Reading and drafting may run alone. **Sending waits for you** by default.
- A send writes into the Maildir's `sent` folder. An IMAP mailbox can be read but not sent to yet.
- Thread Flow reads a mailbox when you open a view; it does not watch one in the background.
