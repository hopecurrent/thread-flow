# The research behind decision 0030, what fills a request

Written 2026-12-18 for decision 0030, which settles the interface by which many sources share one
request. It reads what others found about memory for agents built on a language model, about
building a prompt from parts under a token limit, about prompt caching, and about choosing what
to keep within a budget. It keeps only what bears on the interface.

The writer read every source here on the web on 2026-12-18, in the paper, the official page, or
the source file. Where a page did not say something, this note says so.

## Memory for agents

**MemGPT** (Packer et al., 2023, [arXiv:2310.08560](https://arxiv.org/abs/2310.08560), read in its
[HTML version](https://arxiv.org/html/2310.08560v2)) splits the prompt into three parts that
follow one another: read-only system instructions, a fixed-size working context that the model
may write, and a queue of recent messages. Outside the prompt sit recall storage (the whole
message history) and archival storage. When the prompt passes a warning count ("e.g. 70% of the
context window") the program warns the model; at the flush count it evicts messages and writes a
new summary from the old summary and the evicted messages. The evicted messages stay in recall
storage.

**Letta**, MemGPT's successor ([memory blocks](https://docs.letta.com/guides/agents/memory-blocks)),
gives each block a `label`, a `description`, a `value`, a `limit` in characters, and a
`read_only` flag. The blocks sit at the front of the prompt in every request. The page states no
default limit; its examples set 4,000 to 6,000 characters.

**Generative Agents** (Park et al., 2023, [arXiv:2304.03442](https://arxiv.org/abs/2304.03442),
section 4.1 of the [HTML version](https://arxiv.org/html/2304.03442v2)) scores each memory by
three signals, each scaled to 0 to 1: recency (an exponential decay, factor 0.995 a game hour
since last read), importance (a model's rating from 1 to 10 when the agent makes the memory), and
relevance (cosine similarity of embeddings to the query). The score is their sum, every weight 1,
and the best memories that fit the context window go in.

**CoALA** (Sumers et al., 2023, TMLR, [arXiv:2309.02427](https://arxiv.org/abs/2309.02427), read in
its [HTML version](https://arxiv.org/html/2309.02427v3)) names four memories: working memory for
the current decision, and three long-term ones: episodic (earlier experience), semantic
(knowledge of the world and the agent), and procedural (the model's weights and the agent's
code). "On each LLM call, the LLM input is synthesized from a subset of working memory."
Retrieval reads long-term memory into working memory; learning writes it back.

For the interface, every one of these builds a request from parts of known kinds,
each with a size limit, and keeps the history outside the request with a summary in its place.
Thread Flow's layers (card, character, person, system) are CoALA's episodic and semantic
memories at different scopes; the running summary is MemGPT's recursive summary. A source of
passages needs to carry signals like Generative Agents' three, so a later allocator can score by
them.

## Building a prompt from parts

**Aider**, a coding agent, puts a request together from fixed parts in a fixed order
([`chat_chunks.py`](https://github.com/Aider-AI/aider/blob/main/aider/coders/chat_chunks.py)):
system, examples, read-only files, the repository map, the earlier conversation, the files in
the chat, the current turn, and a reminder. It marks the last message of the system part, of the
repository map, and of the chat files for caching, so the most stable parts form the cached
start. Its repository map ([`repomap.py`](https://github.com/Aider-AI/aider/blob/main/aider/repomap.py))
ranks definitions by PageRank over the files' references and fits them to `max_map_tokens` (by
default 1,024) by a binary search over how many ranked entries to render. It counts tokens
exactly for short text and estimates long text from a sample.

**prompt-tsx**, the library VS Code's chat extensions build prompts with
([repository](https://github.com/microsoft/vscode-prompt-tsx), MIT, now archived), gives each
element a `priority`. Over the limit it drops the lowest priority first and keeps the rest "in
the order in which they were declared". `flexGrow` gives an element the room the others leave;
`flexReserve` reserves room for it first; `flexBasis` shares room in proportion; `TokenLimit`
caps a subtree. The ranking decides what stays, and the order of declaration decides where it
goes: the two never mix.

**Priompt**, Anysphere's library ([repository](https://github.com/anysphere/priompt)), gives each
scope a priority and renders the lowest cutoff whose prompt fits the limit, found by binary
search. `<isolate>` gives a section its own limit, and its README says that this keeps a
prompt's start stable for caching, and that heavy use of priorities makes a prompt hard to cache.

For the interface, the rule that decides what stays stands apart from the order in which parts
appear, and the code fixes the order, most stable first. A part may hold a reserve
and a cap. A token count can be an estimate, stated once.

## Context engineering and prompt caching

**Anthropic's guidance** ([Effective context engineering for AI
agents](https://www.anthropic.com/engineering/effective-context-engineering-for-ai-agents), Sep 29,
2025) calls context a finite "attention budget" and asks for "the smallest possible set of
high-signal tokens". It names compaction (a summary in place of old turns), notes kept outside
the window, and retrieval at the moment of need, and it advises the simplest thing that works.

**Anthropic's prompt caching** ([docs](https://platform.claude.com/docs/en/build-with-claude/prompt-caching))
caches tools, then system, then messages, in that order, up to a marked block. A change at one
level breaks that level and every level after it. A change to the tool definitions breaks all
three; a change to `tool_choice` or to images breaks the messages. A request holds at most four
marks, the cache lives five minutes by default, and a request shorter than the least length a
model caches (512 to 4,096 tokens by model) gets no cache, with no error.

**OpenAI's prompt caching** ([docs](https://developers.openai.com/api/docs/guides/prompt-caching))
needs "the entire rendered prefix to match". Its advice: put stable instructions and reference
material first, timestamps and per-user content last, and append new turns instead of rewriting
old ones. Changing the model, the tools, the output schema, or the reasoning effort, or editing
earlier messages, breaks the cached start.

A local host's prefix cache behaves the same way at the first changed byte (the working memory
note, part 2). For the interface, each part must say how long it stays the same, and
no rule that chooses may move a part ahead of a steadier one.

## Where in a long request

**Lost in the middle** (Liu et al., TACL, [arXiv:2307.03172](https://arxiv.org/abs/2307.03172)):
models do best when the relevant text sits at the start or the end of a long input, and worse in
the middle, long-context models included. **Found in the middle** (Hsieh et al., ACL Findings
2024, [arXiv:2406.16008](https://arxiv.org/abs/2406.16008)) traces this to a U-shaped bias in
attention toward both ends and corrects much of it by calibration, up to 15 points. **RULER**
(Hsieh et al., COLM 2024, [arXiv:2404.06654](https://arxiv.org/abs/2404.06654)) found that of 17
models claiming at least 32K tokens, only about half held up at 32K. **Context rot** (Hong,
Troynikov and Huber, Chroma, Jul 14, 2025,
[report](https://www.trychroma.com/research/context-rot)) found on 18 models that accuracy falls
as input grows even on simple tasks, and that distractors on the same topic make it worse.

This note did not find whether the newest models still lose the middle. For the
interface, less is better than more, so a share is a cap and not a target; the newest words and
the summary go last, where a model reads best; a source orders its own pieces best first.

## Choosing within a budget

Choosing passages under a token limit is a knapsack problem: each piece has a cost in tokens and
a value, and the total cost may not pass the budget. **Lin and Bilmes** (ACL 2011,
[paper](https://aclanthology.org/P11-1052/)) write extractive summarization as a knapsack
constraint, the sum of costs at most the budget, over a submodular measure of quality that
rewards both coverage and diversity. They cite a greedy rule that comes within (1 − 1/e) of the
best for a count limit, and a modified greedy rule for costs. **Maximal marginal relevance**
(Carbonell and Goldstein, SIGIR 1998,
[paper](https://www.cs.cmu.edu/~jgc/publication/MMR_DiversityBased_Reranking_SIGIR_1998.pdf))
picks next the piece that is most relevant to the query and least like the pieces already
chosen, with λ trading one for the other. This note could not read its PDF's text, so it takes
the formula from the abstract page and the papers that restate it.

For the interface, a knapsack rule needs a value per piece that is comparable across
sources; a diversity rule needs each piece's text and a key that says when two pieces are the
same passage. Thread Flow's full-text scores compare only within one search, so neither rule can
run well yet. Fixed shares and priority tiers need neither.
