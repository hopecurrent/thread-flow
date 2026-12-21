// The mechanical checks that are CUE's: the first rung of the ladder, no
// agent.
//
// leaves/mechanical puts the issue under `issue` and exports `reasons`:
// for every rule the issue breaks, the number of its check and its
// sentence, {check, reason}, in the order of the list below, all of them.
// CUE holds checks 1 to 4, 17, 21 and 22.
//
// Checks 5 to 16 and 18 to 20 are Vale's: vale.cue writes them as Vale
// rules, and leaves/mechanical joins their alerts to these reasons by the
// number of the check.
//
// Each rule is a condition on the issue and its own sentence. No rule
// leans on CUE's own errors: an issue of the wrong shape breaks the shape
// rules and is still read by the rest.
package mechanical

import (
	"list"
	"regexp"
	"strings"
)

issue: {...}

// The most files and folders an issue's touches may name: check 22. The
// owner, 2026-12-11: an issue that names more is split, so no issue
// reaches lib/summaries with names it leaves out (its own cap, `most`,
// is the same number, and test/mechanical fails when the two differ).
mostTouches: 8

// The issue's fields, read safely: a field that is missing or of the
// wrong type is read as empty.
_title:   [if (issue.title & string) != _|_ {issue.title}, ""][0]
_body:    [if (issue.body & string) != _|_ {issue.body}, ""][0]
_size:    [if (issue.size & string) != _|_ {issue.size}, ""][0]
_touches: [if (issue.touches & [...string]) != _|_ {issue.touches}, []][0]

// The "Done when" headings, and the text under the first one up to the
// next heading: check 2's, and vale.cue's for check 6. The body is read as
// written, code and all: a "Done when" heading inside a fenced code block
// counts for check 2.
_doneHeading: "(?im)^#{1,6}[ \t]+done when\\b.*$"
_doneHeadings: [
	if regexp.Match(_doneHeading, _body) {regexp.FindAll(_doneHeading, _body, -1)},
	[],
][0]
_doneSection: "(?is)(?:^|\n)#{1,6}[ \t]+done when\\b[^\n]*(.*?)(?:\n#{1,6}[ \t]|$)"
_done: [
	if regexp.Match(_doneSection, _body) {regexp.FindSubmatch(_doneSection, _body)[1]},
	"",
][0]
_listLine: "(?m)^[ \t]*(?:[-*+]|[0-9]+[.)])[ \t]+\\S"

// The first words of a sentence, to say which one is meant: check 21's.
#Opening: {
	of:  string
	_w:  strings.Fields(of)
	out: strings.Join(list.Slice(_w, 0, list.Min([len(_w), 6])), " ") + [if len(_w) > 6 {" ..."}, ""][0]
}

// A path in touches that is under one of the owner's paths.
_ownersTouched: [for p in _touches for o in ownersPaths
if strings.TrimPrefix(p, "./") == strings.TrimSuffix(o, "/") ||
	strings.HasPrefix(strings.TrimPrefix(p, "./"), strings.TrimSuffix(o, "/")+"/") {
	"touches names \"\(p)\", under \"\(o)\": a change there is the owner's to decide."
}]

// The reasons of the checks CUE holds, each with the number of its check.
reasons: [for c in _checks for r in c.out {check: c.check, reason: r}]

_checks: [
	// Shape
	// 1. title is 1 to 120 characters; body is not empty.
	{check: 1, out: list.Concat([
		[if _title == "" {"The title is missing, empty or not text: give the issue a title of 1 to 120 characters."}],
		[if len(strings.Runes(_title)) > 120 {
			"The title is \(len(strings.Runes(_title))) characters long: keep it to 120 or fewer."
		}],
		[if strings.TrimSpace(_body) == "" {"The body is missing, empty or not text: write in the body what the issue asks for."}],
		[if issue.labels != _|_ && (issue.labels & [...string]) == _|_ {
			"labels is there and is not a list of strings."
		}],
	])},
	// 2. a "Done when" heading with at least one list line under it.
	{check: 2, out: list.Concat([
		[if strings.TrimSpace(_body) != "" && len(_doneHeadings) == 0 {
			"The body has no \"Done when\" heading: add one, with a list of what is true when the work is done."
		}],
		[if len(_doneHeadings) > 0 && !regexp.Match(_listLine, _done) {
			"The \"Done when\" section has no list line: say what is true when the work is done, one line each."
		}],
	])},
	// 3. size is XS or S.
	{check: 3, out: list.Concat([
		[if _size == "" {"The size is missing or not text: give XS or S."}],
		[if _size != "" && _size != "XS" && _size != "S" {
			"The size is \"\(_size)\", and the loop takes only XS or S: split it."
		}],
	])},
	// 4. touches names at least one file or folder.
	{check: 4, out: [if len([for p in _touches if strings.TrimSpace(p) != "" {p}]) == 0 {
		"touches is missing, empty or not a list of names: name at least one file or folder the issue touches."
	}]},

	// Normative keywords, 5 and 6; banned words, 7 to 12; one thing
	// only, 13; and 14 to 16 of the owner's call: Vale's (vale.cue).

	// The owner's call
	// 17. touches a path the owner keeps.
	{check: 17, out: _ownersTouched},
	// 18: Vale's (vale.cue).

	// Prose, 19 and 20: Vale's (vale.cue).

	// EARS
	// 21. each sentence with a keyword follows an EARS pattern: ears.cue.
	{check: 21, out: _earsReasons},

	// One thing only, again
	// 22. touches names at most mostTouches files or folders.
	{check: 22, out: [if len(_touches) > mostTouches {
		"touches names \(len(_touches)) files or folders, and the most is \(mostTouches): split the issue into smaller ones, each touching \(mostTouches) or fewer."
	}]},
]
