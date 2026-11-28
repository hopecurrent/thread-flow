# User data policy

**Status:** Accepted, 2026-11-27. A standing constraint; a decision or spec that touches a person's
data points here. Open items below are known gaps, not silence.

## What this covers

What is collected, what is sent to a model, what is kept, and what crosses a workspace boundary.

## Baseline and references

Privacy is a first-class requirement here, not a compliance afterthought: minimal data, purpose
stated before collection, records kept only as the person wishes.

**Default baseline (free to read):**

- **Privacy:** NIST Privacy Framework 1.1; GDPR Article 5 (purpose limitation, data minimisation,
  storage limitation, integrity and confidentiality); CCPA/CPRA.
- **The agent age:** OWASP Top 10 for LLM Applications (sensitive information disclosure, prompt
  injection, excessive agency); NIST AI RMF 1.0; EU AI Act data-governance duties.
- **Local-first:** Ink & Switch, "Local-first software" — the person owns the data; a server is
  optional, not the source of truth.

**Paid, added only when a customer requires:** ISO/IEC 27701, SOC 2. The free frameworks above are
enough for a first review; these are the audit programmes a customer may ask for.

## Settled

- **Purpose first.** Nothing receives mail, or any other data, unless its purpose is clear. Data
  with no stated purpose is not collected.
- The **workspace is the data boundary**. Isolation is between workspaces.
- An **export is a manifest with a version, and no keys**.
- A **practice carries definitions, not data**, so sharing one shares no work. (ADR 0013.)
- **Email history is thread-scoped and budget-bounded.** A request carries the thread being worked,
  bounded by the model's context budget, oldest messages dropped first, and visible/editable before
  send. No fixed message count. (Owner, 2026-11-27; roadmap B2.)
- **Kept while the work is open, then eligible for deletion.** Raw mail and run transcripts live
  while a task or run is open; after that they may be deleted. A workspace may choose
  keep-until-deleted instead. Deletion is explicit and visible, so it is never a quiet surprise.
  (Owner, 2026-11-27.)
- **Definitions cross by import; data crosses by an owner's export/import.** Practices and templates
  are imported. Data moves only by an explicit export/import by a workspace owner. No automatic
  cross-workspace query. (Owner, 2026-11-27.)
- **An export is a versioned JSON manifest** of tasks, resources, practices and their definitions;
  raw mail is optional; it never holds keys or billing credentials; it is the same schema an import
  reads. (Owner, 2026-11-27.)

## Not this policy

- **Which mail folders count as inbox, archive, and ignored.** That is per mailbox account, set
  when the person connects one, and asked for only then. It is not a global decision; nothing pulls
  on it yet. (Owner, 2026-11-27.)

## Open

No open items as of 2026-11-27.
