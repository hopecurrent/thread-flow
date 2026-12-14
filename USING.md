# Using Thread Flow

Workflows that walk the screens and exercise what is built. Each one starts from the app open and
says what to press and what you should see. They are a guide, not a spec: `specs/` is normative.

## Before you start

```sh
cargo xtask app            # the desktop window
cargo xtask live           # the server and the screens, in the foreground
```

`cargo xtask live` prints the address to open, with a token in it. The token is the only way in.

Settings first, if you have not already: a provider profile (W8) and a character (W9) make the
character runs possible. Without them the person's own workflows still work.

## The screens

| Screen   | What it is for                                            |
| -------- | --------------------------------------------------------- |
| Home     | The one card that wants the person, and why               |
| Cards    | Every card that is not ended, what needs the person first |
| Status   | Where every card stands, what went wrong, what it cost    |
| New card | Start a card by saying the work                           |
| Settings | Providers, characters, roles, mailboxes                   |
| Inbox    | Every connected mailbox's threads                         |
| Help     | The words and the limits                                  |
| A card   | One piece of work, its draft, its moves, its history      |

---

## W1. An email thread becomes a card and an approved reply

**Start:** Settings → Mailboxes.

1. Choose **Add a mailbox**, set **Kind** to **Maildir**, give it a **Name** and an **Address**, and
   set **Folder** to the Maildir's folder. Add it.
2. Choose **Test** beside it. A Maildir that reads answers with how many messages it holds.
3. Open **Inbox**. The thread is there, newest first, with its mailbox and its message count.
4. Open the thread. Participants, then each message oldest first with sender, recipients, time,
   and body. Attachments are named.
5. Choose **Make a card**. The card maker reads the thread and drafts the work. You land on the
   draft card.
6. Read **The conversation**. Use **Say more** to add your words and **Who does it** to choose the
   doer. Choose **Add it**.
7. The character runs. When it proposes a reply, the card shows the request under **Your moves**
   with **Allow** and **Refuse**. Choose **Allow**.
8. The card now says **Waiting for a reply from outside. The card goes on when one arrives.**
9. Put a reply in the Maildir whose `References` header names the message Thread Flow sent. Open
   **Inbox** again. The card's wait is over and the character runs again, reading the reply.

**Covers:** mailbox add and test, Inbox, thread view, thread-to-card, the draft card, the doer
choice, the `email` tool, propose-by-default, the sent folder, waiting-on-external, reply matching.

## W2. A card you do yourself

**Start:** New card.

1. Say the work in one line and choose **Send**. The card maker drafts it; you land on the card.
2. Read the draft. **Say more** or **Who does it** → **you**, if the card maker did not already
   pick you. Choose **Add it**.
3. The card is requested with you as the doer. **The result** box is there: write what you did and
   choose **Report it done**.
4. The card is reported done. **Your moves** offers **Accept** and **Reject**. Choose **Accept**.

**Covers:** New card, the card maker, the draft, the person as doer, reporting a result, accepting.

## W3. A card a character does, with a question

**Start:** New card, with a character set as the doer.

1. Say the work and **Send**. Add the draft with the character as the doer.
2. The character runs. If it needs something from the person, the card shows **It asks** with the
   question and an answer box. Write the answer and **Send the answer**.
3. The character runs again from the answer. When it reports the work, the card shows the result.
   Choose **Accept**.

**Covers:** the character as doer, the `ask` tool, the question and answer, the run resuming, the
reported result, accepting.

## W4. An action it does alone, and one it proposes

**Start:** a card a character is working on. The assistant and coder templates allow file changes
alone and sending proposed.

1. Ask the character to change a file. The change happens without asking, and the card's history
   records it.
2. Ask the character to send a message. The action waits on the card under **Your moves**.
   **Allow** lets it happen once. **Refuse** stops it and the character hears why.
3. Open **Help**. The permissions table lists what each kind of action is set to. The screens do
   not change a character's permissions; they come from the template it was cloned from.

**Covers:** an action alone, an action proposed, allow and refuse, the history, the permissions
table.

## W5. Parts and dependencies

**Start:** New card, with a model set.

1. Say a piece of work big enough to split. The draft's **If it runs at once** shows the parts the
   card maker suggests, each with what it touches and who does it.
2. Choose **Add it**. The parts become cards of their own, and the parent card waits for them.
3. The parent shows **Its parts** with each part's state. Accept each part as it reports done.
4. When every part is accepted the parent can finish. A card that **Uses the result of** another
   waits until that card is accepted; the parent shows **Its result is used by** for the cards that
   wait on it.

**Covers:** parts and fan-out, lineage, dependencies, readiness, accepting a part.

## W6. Stopping, failing, and trying again

**Start:** a card with a character running.

1. Choose **Stop** while the character is at work. The run ends and the card says what it has.
2. A run that fails leaves the card released, with **The try ended without a result** and **Try it
   again**. Choose **Try it again**: a new card with the same work starts, part of the same card.
3. Open **Status**. The failure is listed under what went wrong, with its card and its words.

**Covers:** stop, a failed run, retry, the status screen's faults.

## W7. Declining, releasing, withdrawing

**Start:** a card you do, and a card you asked for.

1. As the doer, **Decline** a card you will not do. The requester sees it declined.
2. As the doer, **Promise** a card and later **Release** it. The requester sees it released.
3. As the requester, **Withdraw** a card you no longer want.
4. As the requester, **Reject** a reported result you are not satisfied with. The card goes back to
   the doer.

**Covers:** every move the person can make, and what each side sees.

## W8. Providers

**Start:** Settings → Providers.

1. The built-in profiles are there: `openrouter`, `llamacpp`, `ollama`. Each is marked **built in**
   and cannot be removed.
2. Choose **Add a provider**: an id, a name, the base URL, the key's environment variable, the
   models, and whether it is hosted. Add it.
3. Choose **Test** beside it. Thread Flow asks the endpoint for its models and shows the answer as
   **Last test**, or the reason it failed. A local endpoint needs no key; a hosted one needs its
   key in the environment.
4. Choose **Remove** on a provider you added. Built-in ones have no remove.

**Covers:** provider profiles, the built-ins, adding one, the connection test, removing a user one.

## W9. Characters and roles

**Start:** Settings → Characters.

1. The templates are `assistant`, `auditor`, `coder`, and `weaver`. Choose **Clone**: pick a
   template, an id, a name, a provider, and a model. The character appears under Characters with its
   provider and model.
2. Each character has three role buttons: **Card maker**, **Doer**, **Explainer**. Press one to give
   the character that role; the button shows it is pressed. A role with no character named falls
   back to the first enabled character in name order.
3. Choose **Remove** on a character you cloned. A card that names it afterwards fails with no
   character rather than silently using another.

**Covers:** templates, cloning, provider and model per character, the three roles, removal.

## W10. Mailboxes

**Start:** Settings → Mailboxes.

1. Add a **Maildir** mailbox: name, address, folder. **Test** it. Open **Inbox** to read it.
2. Add an **IMAP** mailbox: host, port, user, and the environment variable holding its key. **Test**
   it. The key is never stored; only its variable's name is.
3. **Test** a mailbox whose folder is gone. The failure says so, and the Inbox says so too.
4. **Remove** a mailbox. Its threads leave the Inbox.

**Covers:** Maildir and IMAP accounts, testing, the key's environment variable, removal, a failure
that is shown.

## W11. The order, Home, and Later

**Start:** Home, with a few cards open.

1. Home shows the one card that wants the person, and why: something owed, a card waiting on its
   result, the person's own priority, or first in the order. Choose **Open** to open it, or
   **Later** to put it at the end of the order.
2. **Cards** lists every card that is not ended. A card whose character asked comes first; a card
   with nothing owed follows. A card whose run is queued says how many cards are ahead of it.
3. Open **Home** and choose **Later** on the card it shows. It moves to the end of the order and
   stays there as the person's own priority.

**Covers:** the order, why a card is first, the cards list, queued-ahead, Later.

## W12. Status and spend

**Start:** Status.

1. Every card, ended ones too, with its state as an icon and a word, and what needs the person.
2. What went wrong, newest first, each with its part, its card, and its words.
3. What the models cost: each key for today, this week, and this month, and each character for this
   month.

**Covers:** states, faults, spend, the cost of a run.

## W13. Help

**Start:** Help.

1. The words for a card, the permissions table, the limits, and the keys. Every move is also a
   button or a link, so no key is needed.

**Covers:** the help screen and the words it defines.

## W14. Explaining a card

**Start:** a card with a character that has the **Explainer** role.

1. Open the card and choose **? Explain**. The explainer runs on the card's state and writes what
   it sees.
2. The explanation appears in the card's **Log**, marked as an explanation. It is the explainer's
   words, not the doer's.

**Covers:** the explainer role, the explain action, the explanation on the card.

## W15. The rail on every screen

**Start:** any screen.

1. The line under the nav is the rail. With a card that needs the person, it says how many things need
   you, which card, and what it wants: a question, a yes to an action, a reported result, other
   terms, or work that is yours.
2. With nothing needing you but cards at work, it says how many cards are at work. With nothing
   running, it says nothing is running.
3. The rail is a statement, not a control: it has no link and no key. A fan-out arrives as one row,
   grouped under the largest card over it.

**Covers:** the attention view, the rail on every screen, and how a fan-out is grouped.

---

## What has no screen yet

These exist in the protocol but the screens do not offer them:

- **Updating** a provider, a character, or a mailbox. The screens add, test, and remove; an update
  needs the protocol's `settings` intent with an `update-*` operation.
- **Enabling or disabling** a character or a mailbox. The screens show a disabled one; they do not
  toggle it.
- **Editing a character's permissions.** They come from the template at clone time; Help shows them
  and the screens do not change them.
- **A card made without the card maker.** The New screen always goes through the card maker: the
  person's words become a draft. The protocol's `new-card` intent makes a card directly; no screen
  sends it.
- **A card's scripts.** The protocol can set a card's local scripts; the card shows that they
  changed, but there is no control to set them.
- **The audit log.** Every permission check is recorded; the Status screen does not show it.
- **Watching a mailbox.** Mail is read when a view opens. Nothing polls in the background.
- **Sending over IMAP.** An IMAP mailbox can be read; only a Maildir sends.
