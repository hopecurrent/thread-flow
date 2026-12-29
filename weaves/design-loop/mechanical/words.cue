// The words the mechanical checks look for, one word or phrase per line.
// Edit these lists freely: vale.cue, rules.cue and ears.cue read them and
// need no change. The lists of 5 to 12, 14 to 16 and 18
// are Vale's: vale.cue writes them out as Vale rules each time
// leaves/mechanical runs. ownersPaths (17) is read by rules.cue, and
// normative by ears.cue (21) too. Not verdicts (10): it is the org spec's
// list, and its comment says how it changes.
//
// Matching ignores case, and a word matches only as a whole word: "etc"
// is found in "etc." but not in "fetch". Words in code spans and fenced
// code blocks are not looked at. A space matches any run of spaces or
// line breaks. A * stands for one to three words: "add * library" finds
// "add a JSON library". A ' also finds the curly ’.
package mechanical

// 5. At least one of these, in capitals: the only list where case counts.
normative: [
	"MUST",
	"MUST NOT",
	"SHOULD",
	"SHOULD NOT",
	"MAY",
]

// 6. Said on a line of the "Done when" section, nobody can check it.
uncheckable: [
	"should work",
	"as expected",
	"properly",
	"correctly",
]

// 7. Vague.
vague: [
	"etc",
	"and so on",
	"various",
	"some kind of",
	"somehow",
	"as needed",
	"if possible",
	"as appropriate",
	"TBD",
	"TODO",
	"???",
]

// 8. Filler.
filler: [
	"simply",
	"just",
	"easily",
	"obviously",
	"basically",
	"of course",
]

// 9. Hedged.
hedged: [
	"might",
	"maybe",
	"probably",
	"try to",
	"ideally",
	"nice to have",
]

// 10. Verdicts and clever turns: the org spec's list, the tokens of its
// Vale rule HopeCurrent.Verdict (hopecurrent/spec,
// vale/styles/HopeCurrent/Verdict.yml, at the commit SPEC_COMMIT in the
// file `versions`), copied as they are there: regular expressions, not
// words written by the rules at the top of this file. All but those in
// verdictsLeftOut: a bug report must be able to say "the total is wrong"
// (the owner's choice, 2026-12-11, brief 30). test/mechanical fails when
// the spec's tokens are not these and verdictsLeftOut together: when
// SPEC_COMMIT moves and the spec's list has changed, change this one.
verdicts: [
	"however (?:clean|clever|elegant|good|well|tempting|nice|neat)",
	"however well",
	"even if (?:you|it|they) (?:think|seem|look|feel)s?",
	"no matter how",
	"make no mistake",
	"full stop",
	"plain and simple",
	"simply put",
	"let that sink in",
	"(?:that|this) is the point",
	"not a bug",
	"is not optional",
]
verdictsLeftOut: [
	"(?:is|are|was) wrong",
]

// 11. The words the stol glossary retires (hopecurrent/stol,
// design/glossary.md, its column "retired", at the release STOL_TAG in
// the file `versions`), each with the word that replaced it: the key is
// the glossary's word, `instead` what the reason says to write, and
// `forms` every form refused when it is not the key alone. Only the
// words that name one of stol's own ideas and have no ordinary sense an
// issue would use (the owner's "ok", 2026-12-11, brief 37); the rest of
// the column is in retiredLeftOut. test/retired fails when the column's
// words are not these and retiredLeftOut together: when STOL_TAG moves
// and the glossary retires a new word, place it here or there.
retired: {
	"draft":         {instead: "weave", forms: ["draft", "drafts"]}
	"definition":    {instead: "weave", forms: ["definition", "definitions"]}
	"host document": {instead: "threading", forms: ["host document", "host documents"]}
	"loom":          {instead: "stol", forms: ["loom", "looms"]}
	"loomcode":      {instead: "weavecode"}
	"loom2":         {instead: "stol"}
	"sto":           {instead: "stol", forms: ["sto", "stos"]}
	"stoe":          {instead: "stol", forms: ["stoe", "stoes"]}
	"Stoelzl":       {instead: "Stölzl"}
}

// A retired word inside one of these is ordinary English, and passes:
// "a first draft", "the definition of done". Matched in any case. The
// last two are names that are not stol's to change: the shared service
// clickhouse-loom, and the project it runs, ClickHouse/loom.
retiredExceptions: [
	"first draft",
	"rough draft",
	"final draft",
	"as a draft",
	"draft pull request",
	"draft pull requests",
	"draft PR",
	"draft PRs",
	"definition of done",
	"CUE definition",
	"CUE definitions",
	"type definition",
	"type definitions",
	"clickhouse-loom",
	"ClickHouse/loom",
]

// The rest of the glossary's column, not refused: each is ordinary
// English, or a word this loop uses in a sense of its own.
retiredLeftOut: [
	// Ordinary English, or this loop's own word for something else.
	"the engine",
	"core",
	"instance",
	"domain",
	"agent",
	"worker",
	"plugin",
	"framework",
	"library",
	// A field of this loop's issues ("item"), and a word for its work.
	"item",
	"task",
	"document",
	"rules",
	"policy",
	"config",
	"state machine",
	"step",
	"rule",
	"spec",
	"schema",
	"pipeline",
	"graph",
	"dag",
	"flow",
	"deployment",
	"trigger",
	"initial event",
	"inbox",
	"default entry state",
	"event",
	"signal",
	"message",
	"merge",
	"container",
	"tool",
	"invoke",
	"job",
	// As a way out's key it is written in code, which is not prose; in
	// prose "the test passed" is English. stol check refuses it in a weave.
	"passed",
	"return value",
	"reply",
	"response",
	"correlates",
	"parent",
	// A field of this loop's issues and records.
	"source",
	"dependency",
	"validator",
	"checker",
	"predicate",
	"action",
	"hook",
	"callback",
	"side effect",
	// This loop's own word: a rung refuses, and sends a refusal.
	"refusal",
	"rejection",
	"denial",
	"violation",
	"class",
	"category",
	"severity",
	"level",
	"runtime",
	"server",
	"scheduler",
	"pass",
	"tick",
	"cycle",
	"deliver",
	"descriptor",
	"metadata",
	// The language's own name: the glossary retires it only for the
	// number under it, the weavecode version (decision 0039).
	"weavecode",
	// The word with a capital (decision 0041): matching ignores case, so
	// "stoe" in `retired` refuses it already.
	"Stoe",
	// The folder beside this weave is still `leaves/`, and its commands
	// are called leaves here until stol renames the key and the folder
	// (decision 0046, point 16).
	"leaf",
	// Ordinary English, each retired for a word of stol's HTTP surface,
	// its cases or its trace (decisions 0042, 0044 and 0046).
	"messages",
	"update",
	"edit",
	"put",
	"removed",
	"cancelled",
	"dropped",
	"scenario",
	"fixture",
	"path",
	"route",
	"history",
	// Ordinary English, each retired for one of a weave's two keys that
	// decide nothing, `why` and `rests` (decision 0048).
	"description",
	"comment",
	"doc",
	"purpose",
	"status",
	"outcome",
	"terminal",
	"final state",
	// The events' old prefix, with its full stop: "Stoelzl" in `retired`
	// refuses the word.
	"stoelzl.",
]

// 12. Asks for more than one thing.
moreThanOne: [
	"and also",
	"as well as",
	"while we're at it",
	"in addition",
]

// 14. Adds a dependency: the owner's to decide.
dependency: [
	"new crate",
	"new service",
	"add * library",
]

// 15. Spends money or runs all the time: the owner's to decide.
cost: [
	"always on",
	"every second",
	"paid plan",
]

// 16. Touches a secret: the owner's to decide.
secret: [
	"token",
	"tokens",
	"secret",
	"secrets",
	"password",
	"passwords",
	"api key",
	"api keys",
]

// 17. A path in touches under one of these is the owner's to decide. A
// name matches itself and everything under it: "check" is the file or
// folder check, and check/anything, but not checklist.md.
ownersPaths: [
	".github/",
	"check",
	"design/decisions/",
	"roadmap/",
]

// 18. Changes what something else may rely on...
changes: [
	"rename",
	"renames",
	"renamed",
	"renaming",
	"remove",
	"removes",
	"removed",
	"removing",
	"replace",
	"replaces",
	"replaced",
	"replacing",
]

// ...and is refused unless it also says one of these.
saysWhatBreaks: [
	"breaks",
	"nothing relies",
]

// 19 and 20. The longest a sentence may be, and the most semicolons it
// may have: no numbers here. The checks are the org spec's Vale rules
// HopeCurrent.SentenceLength (at most 25 words) and HopeCurrent.Semicolons
// (at most 1), in hopecurrent/spec at vale/styles/HopeCurrent/, at the
// commit SPEC_COMMIT in the file `versions`. To change them, change the
// spec.
