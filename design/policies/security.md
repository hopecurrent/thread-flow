# Security policy

**Status:** Accepted, 2026-11-27. A standing constraint; a decision or spec that needs a security
answer points here. Open items below are known gaps, not silence.

## What this covers

Secrets, what leaves the machine, what may be logged, and what an export may carry.

## Baseline and references

A security professional should be able to scan this and say "fine": one default baseline, every
control free to read, and a paid assessment added only when a customer's procurement asks. Nothing
is claimed that we cannot show.

**Default baseline (free to read):**

- OWASP ASVS L2 for the application surface; OWASP Top 10 and CWE Top 25 as the threat list.
- NIST SP 800-63B for authenticators; NIST SP 800-207 zero trust where anything is networked.
- NIST SP 800-53 and NIST SP 800-171 as the control catalogue each clause points at. 800-171 is the
  free control set that military procurement assesses; the CMMC assessment programme is paid and is
  added only when a defence customer requires it.
- SLSA for the build and supply chain; signed releases.
- FIPS 140-3 **only** where we claim validated cryptography; otherwise name the primitive and the
  library, and say so.

**Overlays, only when a customer requires, never defaults:** SOC 2 / ISO 27001, FedRAMP, the CMMC
assessment, web3 key custody (HSM or MPC, on-chain signing). These are paid or audited; the free
control sets above are what makes reaching them cheap.

**Human error and history:** Ross Anderson, *Security Engineering* (3rd ed.) is the reference for
engineering under error-prone people and past failures; NIST SP 800-63B's usability guidance and
*Why Johnny Can't Encrypt* for the failure of unreadable security.

**Out of scope unless an overlay is chosen:** physical security, personnel security, classified
networks.

## Settled

- A secret MUST NOT appear in a log, a test, or an export.
- A resource body holds a **reference** to a key, never the key. (ADR 0006: a provider profile
  names the key environment variables.)
- A provider test sends no completion and logs no header, body, or key. (ADR 0006.)
- An export manifest carries no keys. (Collaboration note, question 6.)
- **Keys live in environment variables first; the OS keychain comes later.** (ADR 0006; owner,
  2026-11-27.)
- **No secret at rest.** There is nothing in the app to rotate; rotation is the environment's job.
  A missing or empty key is a **common, expected failure**: a typed "no key" result, the profile
  shown as needing one, and no retry storm. (Owner, 2026-11-27.)
- **Local only, never telemetry.** Provider responses and raw mail stay on the machine. How long
  they are kept is `data.md`'s call, not this policy's.
- **Billing credentials never live in the data folder.** If a billing integration ever exists, its
  tokens live in the OS keychain and are referenced only — the same rule as provider keys. No such
  integration is decided yet.

## Prompt construction and provenance

- The **prompt constructor records its provenance**: every source it pulled from — the card's
  fields, the thread and its messages by id, the character prompt, the task brief — so a run can be
  audited for exactly what fed the prompt. That record is local and deletable under `data.md`.
- **Nothing not needed is sent.** The payload is the sources the task needs, and nothing else.
- **A strip step is mandatory** before the call. It removes what this or `data.md` forbids: keys,
  other mailboxes or workspaces, attachments unless explicitly included, and any field no source
  needs.
- **Preview is conditional, not always on.** A preview of the payload may be shown, and a workspace
  may require preview-and-confirm before a send. Both are policy-controlled
  (`design/decisions/0014-membership-and-policy-scope.md`), so a person who wants to see it can, and
  a workspace that wants a gate can have one, without imposing either on everyone.

## Open

No open items as of 2026-11-27. Retention length lives in `data.md`.
