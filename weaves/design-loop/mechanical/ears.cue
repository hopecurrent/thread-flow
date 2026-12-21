// Check 21: every sentence of the body with a keyword in capitals follows
// an EARS pattern (the Easy Approach to Requirements Syntax, Mavin et al.,
// 2009), with the keywords of RFC 2119 where EARS writes "shall".
//
// Edit the patterns freely. In each one:
//   - "MUST <response>" ends it, and MUST stands for any keyword of the
//     list `normative` in words.cue, in capitals.
//   - <thing> is one or more words naming what the sentence is about,
//     with no comma; "the" before it may be left out.
//   - Any other <word> is a clause: one or more words, with no comma.
//   - The words of the pattern itself ("When", "then") match in any case.
// A sentence is read up to its first keyword, and that part must be the
// whole of one pattern. Words in code are not looked at (below).
package mechanical

import (
	"list"
	"regexp"
	"strings"
)

earsPatterns: [
	"The <thing> MUST <response>",
	"When <trigger>, the <thing> MUST <response>",
	"While <state>, the <thing> MUST <response>",
	"If <trigger>, then the <thing> MUST <response>",
	"Where <feature>, the <thing> MUST <response>",
	"While <state>, when <trigger>, the <thing> MUST <response>",
]

// The thing may not start with one of these: "When the build ends the
// stol MUST" is a clause with its comma missing, not a thing.
earsClauseWords: ["when", "while", "if", "then", "where"]

// The keywords, in capitals, as a regular expression.
_earsKeyword: "(?-i:(?:" + strings.Join([for w in normative {regexp.QuoteMeta(w)}], "|") + ")\\b)"

// Each pattern as a regular expression for a sentence up to its first
// keyword.
_earsRegexps: [for p in earsPatterns
let head = strings.TrimSuffix(p, " MUST <response>")
let marked = regexp.ReplaceAll("(?:[Tt]he +)?<thing>", head, "\u0002")
let spaced = regexp.ReplaceAll(" +", regexp.QuoteMeta(marked), "\\s+")
let clauses = regexp.ReplaceAll("<[a-z]+>", spaced, "[^,]+?")
let thing = strings.Replace(clauses, "\u0002", "(?:the\\s+)?(?P<thing>[^\\s,]+(?:\\s+[^\\s,]+)*?)", 1)
{"(?is)^" + thing + "\\s+" + _earsKeyword}]

// The sentences of the body, check 21's alone. Vale finds the sentences
// of checks 19 and 20, but cannot hand back one that opens with a code
// span: it drops it, or gives it the wrong place. "`status` MUST print"
// would then lose its subject. So this check keeps its own split.
//
// The body with fenced code blocks gone and each code span read as the
// word "code", so words inside code are not looked at. Headings, list
// items and paragraphs each start a new sentence, and so does a ., ! or ?
// before a space. Each start is marked with \u0001, and the body is split
// there.
_code:      regexp.ReplaceAll("(?s)(```|~~~).*?(```|~~~)", _body, "\n")
_bodyText:  regexp.ReplaceAll("`[^`\n]*`", _code, "code")
_starts:    regexp.ReplaceAll("(?m)^[ \t]*(?:#{1,6}|[-*+>]|[0-9]+[.)])[ \t]+", _bodyText, "\u0001")
_paragraph: regexp.ReplaceAll("\n[ \t]*\n", _starts, "\u0001")
_marked:    regexp.ReplaceAll("([.!?])\\s+", _paragraph, "$1\u0001")
_sentences: [for s in strings.Split(_marked, "\u0001") if strings.TrimSpace(s) != "" {
	strings.TrimSpace(s)
}]

// A sentence's part up to and including its first keyword, when it has one.
_earsChecked: [for s in _sentences if regexp.Match("\\b"+_earsKeyword, s) {
	sentence: s
	head:     regexp.Find("(?s)^.*?\\b"+_earsKeyword, s)
}]

_earsReasons: [for c in _earsChecked
let fits = [for r in _earsRegexps
	if regexp.Match(r, c.head)
	let first = strings.ToLower(strings.Fields(regexp.FindNamedSubmatch(r, c.head).thing)[0])
	if !list.Contains(earsClauseWords, first) {r}]
if len(fits) == 0 {
	"A sentence with a keyword in capitals follows none of the EARS patterns: \"\((#Opening & {of: c.sentence}).out)\". Rewrite it as one of the five: \"The <thing> MUST ...\", or start it with \"When <trigger>,\", \"While <state>,\", \"If <trigger>, then\" or \"Where <feature>,\"."
}]
