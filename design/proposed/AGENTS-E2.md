# Proposed addition to the agent rules

Place this section near the top of `AGENTS.md`, after "Each fact has one home" and before
"The parts". It joins the rules about decisions, and it states the decision format once, near the
top, where an agent writing a decision meets it.

---

## A decision is short, and its header carries no colons

A decision is a numbered file in `design/decisions/`, append-only. A change to a decision gets a new
ADR that supersedes the old one, and the old one stays.

The header names its fields without colons, one field on each line, the value in plain words.

- Status Accepted
- Date 2026-12-22
- Affects core, store, screens
- Specs 03-service, 06-resources

A colon after a field name cannot pass the prose check either way, since `Google.Colons` wants a
lowercase word after it and `Voices.ColonReveal` refuses one. The same pair of rules refuses a colon
in any heading, bold lead, or list item you write, so write those as plain sentences or join the
parts with a comma.

Keep the decision short. One paragraph of context, one of the decision, a consequence or two, and
one alternative. Do not quote the superseded decision back at the reader, do not list the rejected
alternatives inside the body, and do not restate code.

---

Note for whoever applies this. `AGENTS.md` already carries the colon-free header sentence inside
"Rules of this repo". Either move that sentence here so the file states the rule once, or keep only
the second half of this section here, the part about keeping a decision short.
