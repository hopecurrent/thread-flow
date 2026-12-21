// The checks Vale holds: the Vale style DesignLoop, written out of the
// lists in words.cue each time leaves/mechanical runs, and how each Vale
// rule's alerts are turned into reasons.
//
// leaves/mechanical exports `valeStyle` and writes each of its fields to
// styles/DesignLoop/<name>.yml in a scratch folder (JSON is YAML), beside
// vale.ini, and links the org spec's style HopeCurrent there. It writes
// `valeDone`, the text of the "Done when" section, to done.md there. It
// exports `valeSaid` to turn the alerts into reasons. A rule that is in
// valeSaid and not in vale.ini does not run; one in vale.ini and not in
// valeSaid is not read.
//
// It hands the command the text of the spec's rules it reads, by name,
// under `spec`: SentenceLength gives check 19 its most words and how a
// word is counted, and Semicolons how check 20 counts a semicolon.
package mechanical

import (
	"encoding/yaml"
	"regexp"
	"strings"
)

// The text of the org spec's rule files, by name ("SentenceLength"), and
// each read as YAML.
spec: [string]: string
_spec: {for name, text in spec {(name): yaml.Unmarshal(text)}}

// #Pattern turns one word or phrase of a list into a regular expression,
// with the rules written at the top of words.cue: a space matches any run
// of spaces or line breaks, a * one to three words, a ' also a curly ’,
// and a word matches only as a whole word. Case is left to whoever uses
// it: Vale's `ignorecase`, set by a rule's `cased` in valeSaid.
#Pattern: {
	word: string
	let quoted = regexp.QuoteMeta(word)
	let spaced = regexp.ReplaceAll(" +", quoted, "\\s+")
	let starred = strings.Replace(spaced, "\\*", "\\S+(?:\\s+\\S+){0,2}", -1)
	let curly = strings.Replace(starred, "'", "['’]", -1)
	let before = [if regexp.Match("^\\w", word) {"\\b"}, ""][0]
	let after = [if regexp.Match("\\w$", word) {"\\b"}, ""][0]
	out: before + curly + after
}

// The Vale rules, by name. Each has the number of the check it is, the
// list of words.cue it is written from (or its own `tokens`), and how the
// join turns its alerts into reasons, by `when`:
//   each  one reason for each word it finds, the word where %s is; with
//         `unless`, only when the rule `unless` names found nothing; with
//         `instead`, the word to say in its place where %i is, found by
//         the word found, in lower case.
//   none  one reason when it finds nothing in a body that is not empty.
//   many  one reason when it finds two or more, their count where %s is.
//   sentence  one reason for each alert, about the sentence it is in: the
//         match of the rule `in` names that holds the alert. %s is the
//         sentence's first words, %n how often `count` matches in it.
// A rule with no reason gives none: it is read only by another's `unless`
// or `in`.
// `cased` keeps case; `scope` is Vale's scope, the whole text when left out;
// `exceptions` are Vale's, regular expressions: a word found inside a
// match of one is dropped. Vale keeps their case unless one says (?i).
// DesignLoop.Verdict holds the org spec's HopeCurrent.Verdict but for
// one token (words.cue, `verdicts`): its tokens are the spec's regular
// expressions, each kept to whole words as the spec's rule is, which has
// no `nonword`.
valeSaid: [string]: {
	check:       int
	words?:      [...string]
	tokens?:     [...string]
	cased:       *false | true
	scope?:      string
	when:        *"each" | "none" | "many" | "sentence"
	unless?:     string
	exceptions?: [...string]
	instead?: [string]: string
	in?:     string
	count?:  string
	reason?: string
}
valeSaid: {
	"DesignLoop.Normative":       {check: 5, words: normative, cased: true, when: "none", reason: "The body has none of MUST, MUST NOT, SHOULD, SHOULD NOT or MAY in capitals: say what is required with one of them."}
	"DesignLoop.Uncheckable":     {check: 6, words: uncheckable, reason: "A \"Done when\" line says \"%s\", which nobody can check: say what is seen when it is done."}
	"DesignLoop.Vague":           {check: 7, words: vague, reason: "The issue says \"%s\", which is vague: say exactly what is meant."}
	"DesignLoop.Filler":          {check: 8, words: filler, reason: "The issue says \"%s\", which is filler: take it out."}
	"DesignLoop.Hedged":          {check: 9, words: hedged, reason: "The issue says \"%s\", which hedges: say what is wanted, or leave it out."}
	"DesignLoop.Verdict":         {check: 10, tokens: [for t in verdicts {"\\b(?:\(t))\\b"}], reason: "The issue says \"%s\", a verdict or a clever turn: say the plain fact instead."}
	"DesignLoop.Retired":         {check: 11, words: [for _, fs in _retiredForms for f in fs {f}], exceptions: [for e in retiredExceptions {"(?i)" + (#Pattern & {word: e}).out + _alone[e]}], instead: _retiredInstead, reason: "The issue says \"%s\", a word the stol glossary retires: say \"%i\"."}
	"DesignLoop.MoreThanOne":     {check: 12, words: moreThanOne, reason: "The issue says \"%s\", so it may ask for more than one thing: split it into one issue each."}
	"DesignLoop.DoneWhen":        {check: 13, tokens: ["^" + (#Pattern & {word: "done when"}).out], scope: "heading", when: "many", reason: "The body has %s \"Done when\" headings, and an issue asks for one thing: split it."}
	"DesignLoop.Dependency":      {check: 14, words: dependency, reason: "The issue says \"%s\": adding a dependency is the owner's to decide."}
	"DesignLoop.Cost":            {check: 15, words: cost, reason: "The issue says \"%s\": spending money or running all the time is the owner's to decide."}
	"DesignLoop.Secret":          {check: 16, words: secret, reason: "The issue says \"%s\": anything that touches a secret is the owner's to decide."}
	"DesignLoop.Changes":         {check: 18, words: changes, unless: "DesignLoop.SaysWhatBreaks", reason: "The issue says \"%s\" and says neither what breaks nor that nothing relies on it: changing what others may rely on is the owner's to decide."}
	"DesignLoop.SaysWhatBreaks":  {check: 18, words: saysWhatBreaks}
	"DesignLoop.Sentence":        {check: 19, tokens: ["(?s)" + _sentenceStart + ".*"], scope: "sentence"}
	"HopeCurrent.SentenceLength": {check: 19, when: "sentence", in: "DesignLoop.Sentence", count: _spec.SentenceLength.token, reason: "A sentence has %n words, more than \(_spec.SentenceLength.max): \"%s\". Split it."}
	"HopeCurrent.Semicolons":     {check: 20, when: "sentence", in: "DesignLoop.Sentence", count: _spec.Semicolons.token, reason: "A sentence has %n semicolons: \"%s\". Split it."}
}

// Check 11's list, words.cue's `retired`: each word of the glossary, the
// word to say instead, and the forms refused, the word alone when none
// are given. _retiredInstead finds the word to say by the form found,
// whatever its case: the reason's %i.
retired: [string]: {
	instead: string
	forms?:  [...string]
}
// Vale holds an exception against the words around what it found only
// when the exception has white space in it; one with none it holds
// against the word found alone, so "clickhouse-loom" would not let its
// "loom" pass. Such an exception is given `\s*` at its end: Vale then
// reads it as a phrase, and it matches the same words as before.
_alone:          {for e in retiredExceptions {(e): [if strings.Contains(e, " ") {""}, "\\s*"][0]}}
_retiredForms:   {for w, r in retired {(w): [if r.forms != _|_ {r.forms}, [w]][0]}}
_retiredInstead: {for w, r in retired for f in _retiredForms[w] {(strings.ToLower(f)): r.instead}}

// The text under the first "Done when" heading up to the next heading,
// with code taken out (rules.cue), for DesignLoop.Uncheckable: the command
// writes it to done.md, the one file that rule reads.
valeDone: _done

// Whether the body has anything in it, for a rule whose `when` is none.
valeBody: strings.TrimSpace(_body) != ""

// Where a sentence starts, for DesignLoop.Sentence: its first character
// that is not a space and not code. Vale gives code as a run of *, and a
// match that starts in code it drops, or gives the wrong place, so a
// sentence that opens with a code span is matched from after it.
_sentenceStart: "[^\\s*]"

// The style DesignLoop: one existence rule for each rule of valeSaid with
// tokens, its own or made from its list. A list that is empty writes no
// rule, as Vale refuses an existence rule with no tokens. The message is
// not read: valeSaid gives the reason.
valeStyle: {
	for name, s in valeSaid
	if strings.HasPrefix(name, "DesignLoop.")
	let t = [
		if s.tokens != _|_ {s.tokens},
		if s.words != _|_ {[for w in s.words {(#Pattern & {word: w}).out}]},
		[],
	][0]
	if len(t) > 0 {
		(strings.TrimPrefix(name, "DesignLoop.")): {
			extends:    "existence"
			message:    "%s"
			level:      "error"
			ignorecase: !s.cased
			nonword:    true
			if s.scope != _|_ {
				scope: s.scope
			}
			if s.exceptions != _|_ {
				exceptions: s.exceptions
			}
			tokens: t
		}
	}
}
