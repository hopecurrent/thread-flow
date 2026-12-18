# 0030. What fills a request: contributors offer pieces, an allocator chooses

- Status: `Accepted`
- Date: 2026-12-18
- Affects: `crates/domain` (the pieces, the allocator and the first allocator), `crates/service`
  (the contributors, the turn they read, `context.rs`, the core's answer for context),
  `crates/server` (the room the host loop passes), `crates/protocol` and the screens (later: what
  went in, shown on the card)
- Spec: `specs/03-service.md` (`RUN-context`, `RUN-told-order`, and the `RUN-blocks` family, in
  later items)
- Research: `design/notes/2026-12-18-what-fills-a-request-research.md`
- Builds on decision 0029 and `design/notes/2026-12-18-working-memory.md`

## Context

The working memory note builds each request afresh from ordered blocks: the instructions, the
app's knowledge, the character, the card, the running summary, the newest turn. On main,
`shares(r, blocks)` gives each of four blocks at most an eighth of the room, and the newest turn
the rest. Every block is a fixed field of `Shares`, so each new source means a new field and a new
branch, and the rule that shares the room is the only rule there can be.

The owner's words, 2026-12-18:

> room shared - come up with the interface first. make it general enough so that many things can
> contribute to the context. include RAG query result, the character, the card, the system, and
> the user state, and operational context (world state). find some research that touches on all
> that, come up with an interface that would accomodate a variety of algorithms. pick something
> simple for now. lmk what interface gets settled on.

> don't change behavior for local vs hosted yet. keep everything local.

Earlier the same day the owner said that memory comes in layers (the card, then the character,
then the person and the whole app, then the system). The owner also said:

> Every view the user is in everything on the view really adds to the context of the memory

The program does not send the whole conversation. A running summary is the most recent thing,
and "above that is just a whole suite of information that is important and how we allocate space
for that all depends on what tools we have available". The request "interacts with prompt
caching a great deal".

The research note found four things that shape the interface:

- **Every memory design builds the request from parts of known kinds, each capped.** MemGPT,
  Letta, CoALA, and Aider all do this, and keep the history outside with a summary in its place.
- **What stays and where it goes are separate rules.** prompt-tsx drops by priority and keeps
  declaration order; Priompt warns that priorities make caching hard.
- **A cached start breaks at the first changed byte.** Anthropic's and OpenAI's docs agree, so
  the steadiest parts go first.
- **More text reads worse, and the middle reads worst.** That comes from lost in the middle, its
  calibration follow-up, RULER, and the context rot report. A share is a cap, not a target, and
  the newest words go last.

## Decision

1. **A contributor offers pieces; an allocator chooses among them; the code lays them out.** Three
   steps, in this order, once per turn:
   - Each contributor gathers its pieces. It may read through the ports.
   - The allocator, a pure function, says for each piece in, shortened, or out, and why.
   - A fixed, pure layout puts the chosen pieces in order.

   The pieces, the choices and the layout hold still for the whole run, as the note's part 2
   requires; during the run only the newest turn grows.
2. **The order belongs to the layout, never to the allocator.** Pieces go by how long they stay
   the same (`Lasts`), then by where they come from (`Origin`), then in the order their
   contributor gave them. An allocator returns one choice for each piece and no order, so no
   algorithm can move a piece ahead of a steadier one and break the cached start. A contributor
   puts its best piece first.
3. **One stated estimate counts room in tokens:** a token for every four bytes, rounded up
   (`BYTES_PER_TOKEN`, as `RUN-context` counts today). Every source, allocator and host uses the
   same estimate. No count differs between a local and a hosted model.
4. **The allocator does no IO and is deterministic.** It reads only the room and the pieces. It
   uses no clock, no randomness, and no floating point; a tie goes to the earlier piece. The same
   pieces and room give the same choices, and the same choices give the same request bytes.
5. **Everything that shapes a request shows.** Every piece carries a label a person reads, and
   every choice carries its reason. The fill names its allocator. The card's screen shows them (a
   later item); a trace line counts them by origin, with no text (`AGENTS.md`, traces).
6. **The first allocator is `Shares`,** below, and it keeps the numbers on main.

### The interface

The types and the allocator live in `crates/domain`, in a new `room.rs`, since they are records and
rules with no IO (as decision 0012 keeps dispatch's strategy beside the records it ranks). The
contributor lives in `crates/service`, since a contributor reads through the ports. `crates/ports`
gains nothing: contributors use the ports there are (the store, the knowledge port, the clock).
The server passes the room as it does today.

```rust
// crates/domain/src/room.rs: no IO.

/// Tokens, as `estimate` counts them.
pub type Tokens = usize;

/// The one estimate: a token for every four bytes, rounded up (`RUN-context`).
pub fn estimate(text: &str) -> Tokens { text.len().div_ceil(BYTES_PER_TOKEN) }

/// How long a piece stays the same. The layout puts the longer-lasting first,
/// so a prompt's cache keeps the longest start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Lasts {
    /// Until the program, the character, or a setting changes: rules, tools,
    /// the character's prompt, what is off on this device.
    Settings,
    /// Across turns, until something is found or changed: knowledge, memory
    /// layers, the card's facts.
    Turns,
    /// One turn: what is in view, the date and what is running, the summary.
    Turn,
}

/// Where a piece comes from. Within one `Lasts` the layout follows this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Origin {
    /// The rules, the told lines, the character's prompt, the tools.
    Rules,
    /// Passages a search found in a knowledge base (a RAG query's results).
    Knowledge,
    /// The character's layer of memory.
    Character,
    /// The card's facts and the card's layer of memory.
    Card,
    /// The person's layer, with what is in view.
    Person,
    /// The state of the world: the date, the device, what is running, what is off.
    World,
    /// The running summary of the card's conversation.
    Summary,
}

/// What a piece may lose when room is short.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shrink {
    /// All or nothing: a passage, a summary, a fact.
    Whole,
    /// Its first lines, ending with words that say it was cut.
    Lines,
}

/// What a source says a piece is worth, for allocators that weigh. Each is
/// in thousandths, 0 to 1,000, and absent when the source cannot say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Signals {
    /// How well it matches this turn's search, scaled within that search.
    pub relevance: Option<u16>,
    /// How much it matters whatever the search, as a source or a job rated it.
    pub importance: Option<u16>,
    /// Turns since it was found or last used.
    pub age: Option<u32>,
}

/// One thing a contributor offers for a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub origin: Origin,
    pub lasts: Lasts,
    /// What a person reads of where it comes from: "Thread Flow's guide, Weaves".
    pub label: String,
    /// Two pieces with one key are one passage; the later is left out.
    pub key: Option<String>,
    pub text: String,
    /// `estimate(&text)`, set by `Piece::new`.
    pub tokens: Tokens,
    /// It goes in whatever the room; a request it does not fit is refused.
    pub must: bool,
    pub shrink: Shrink,
    pub signals: Signals,
}

/// What the allocator chose for one piece, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    In,
    /// In, cut to this many tokens at a line's end (`Shrink::Lines` only).
    Shortened(Tokens),
    Out(Why),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Its origin's share was full.
    ShareFull,
    /// The room was full.
    NoRoom,
    /// An earlier piece is the same passage.
    Repeated,
    /// Its score was below what the allocator keeps.
    TooWeak,
}

/// The allocator's answer for one turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fill {
    /// The allocator's name, which a person reads.
    pub by: &'static str,
    pub room: Tokens,
    /// `choices[i]` is the choice for `pieces[i]`; one each, in order.
    pub choices: Vec<Choice>,
    /// What is left for the newest turn, which `fitted` fits each request into.
    pub newest: Tokens,
}

/// The `must` pieces alone are more than the room: refused in words (`RUN-context`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooLarge { pub need: Tokens, pub room: Tokens }

/// Chooses which pieces go in. Pure: no IO, no clock, no randomness.
pub trait Allocator {
    fn name(&self) -> &'static str;
    /// One choice per piece. Every `must` piece is `In`, the chosen tokens and
    /// `newest` together never pass `room`, and the same input gives the same `Fill`.
    fn allocate(&self, room: Tokens, pieces: &[Piece]) -> Result<Fill, TooLarge>;
}

/// The chosen pieces, in the one order: by `lasts`, then `origin`, then as offered.
pub fn lay_out<'a>(pieces: &'a [Piece], fill: &Fill) -> Vec<(&'a Piece, &'a Choice)>;
```

```rust
// crates/service/src/request.rs: a contributor may read through the ports.

/// What every contributor reads for one turn, read once, so that two
/// contributors never see two clocks.
pub struct Turn<'a> {
    pub card: TaskId,
    /// The person's newest words.
    pub words: &'a str,
    /// What the person has in view, as ids (empty until the app sends it).
    pub in_view: &'a [String],
    /// The service's clock, read once when the turn starts, and the device's offset.
    pub now: SystemTime,
    pub offset: i32,
    pub run: &'a Told,
}

/// A source of pieces for a request: the knowledge base, the character, the
/// card, the person, the world, the summary, the rules.
pub trait Contributor {
    fn origin(&self) -> Origin;
    /// This turn's pieces, best first. A source that cannot read says why in
    /// words, and the request goes on without it.
    fn gather(&self, turn: &Turn<'_>) -> Result<Vec<Piece>, String>;
}
```

The person's newest words and the run's own messages are not pieces. They are the newest turn,
which takes `Fill::newest`, last in every request. `fitted` fits them, request by request, as it
does today.

### How main maps onto it

| on main | becomes |
|---|---|
| `Block` (`Knowledge`, `Character`, `Card`, `Summary`) | `Origin`, which adds `Rules`, `Person` and `World` |
| `Shares` (a field for each block) | the first allocator, `Shares`, whose fields are its numbers: the share (1/8), the floor (1/2), the passage ceiling (2,000) |
| `shares(r, blocks)` | the cap of each origin inside `Shares::allocate`; its tests stay and gain the cases below |
| `BYTES_PER_TOKEN` | moves to `room.rs`, the estimate's one home; `context.rs` uses it from there |
| `budget(room)` | unchanged: the room the allocator gets, the model's room less 4,000 tokens for the answer, or 100,000 when the host states none |
| the subtraction of the instructions and tools in the host loop (`ours.rs`) | gone: they are `must` pieces of `Origin::Rules`, so the allocator counts them |
| `fitted(messages, room)` | `fitted(messages, fill.newest)`: the newest turn fitted into what the allocator left it, with today's refusal in words |
| `before_request` | unchanged: the cut within the newest turn (400 lines a result, the oldest results out first, the last four messages kept) |
| `told`, `system_with`, `prompt` | the text of the `Rules`, `World` and `Card` contributors' pieces |

### The simple algorithm for now: `Shares`

1. The `must` pieces go in first. When they alone pass the room, the core refuses the request in
   words, as `fitted` refuses today.
2. Of what remains, R, half is the newest turn's floor. The origins share out the other half in
   a fixed order of claim: summary, card, world, person, character, knowledge. Each origin may
   claim at most R/8, and at most 2,000 tokens for any origin but the summary.
3. Within an origin, pieces go in as offered while they fit. The allocator shortens the first that does
   not fit when its `Shrink` allows; otherwise it and every piece after it go out (`ShareFull`).
   A passage whose key came earlier is out (`Repeated`).
4. What the origins leave unused goes to the newest turn.

For the four blocks on main, each cap is what `shares()` gives that block, and four eighths fill
the half, so the order of claim never matters there. One thing differs: on main a block that
exists takes its whole share, while here it takes what its pieces use, and the rest goes to the
newest turn. The order of claim matters only once more origins exist than the half holds, and
then the summary is the last to go short.

**Why this one.** It needs no score, and Thread Flow's full-text scores compare only within one
search. A person can read it in one line ("each source gets at most an eighth"), its numbers
are already on main with their tests, and on a 16k local model there is little room to optimise.

**The alternatives:**

- **Priority tiers with floors** (prompt-tsx, Priompt) need a tier for every piece, a second set
  of numbers for the owner. Their own authors warn that they make caching harder.
- **A knapsack by value per token** (Lin and Bilmes) needs a value that compares across sources,
  which nothing here gives yet.
- **Relevance-scored selection** (Generative Agents' three signals, maximal marginal relevance)
  needs relevance for every piece and a measure of likeness. Each fits behind `Allocator` when the
  rubric shows that shares waste room, and `Signals` and `key` carry what they need.

**The numbers are the owner's to set:**

- the share, 1/8;
- the newest turn's floor, 1/2;
- the passage ceiling, 2,000 tokens;
- the order of claim.

## Consequences

- A new source means a new contributor and, for a new kind, one `Origin` variant. No
  allocator changes.
- A new algorithm is a new `Allocator`. One set of tests holds every allocator to the trait's
  rules: one choice per piece, every `must` in, never past the room, the same answer twice.
- Today's date moves out of the told lines into a `World` piece that `Lasts::Turn`, after the
  card. A run that crosses midnight then keeps its cached start up to the card. This changes
  `RUN-told-order` and `RUN-today`, in the item that builds the `World` contributor.
- The card's screen can show what went in and why from the `Fill` and the labels, with no second
  record. The session keeps what the contributors read, so the core can build the pieces again.
- The core fixes the pieces and the fill at a run's first request, so a passage found during a run
  waits for the next turn, as the working memory note already says.

## Not decided

- Whether a host's own token count replaces the estimate. If it does, it replaces it for every
  host at once.
- The person's layer, the character's layer, and what is in view. Their contributors wait until
  the card layer works and the rubric shows they help.
- Cache marks. No profile needs them yet.

## Refused

- **The allocator orders the pieces.** It would let one algorithm break every other's cached
  start.
- **A contributor sizes itself.** A source that knew the room would need to know every other
  source's claim. Capping belongs in one place.
- **Floating-point scores.** They make "the same input gives the same bytes" depend on the order
  of arithmetic. Thousandths in integers do not.
- **A different rule for local and hosted models.** The owner asked for none yet, and every model
  call stays on this device.
