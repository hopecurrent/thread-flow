// SPDX-License-Identifier: LicenseRef-Proprietary
//! How a knowledge file is cut into passages: the pieces the knowledge index
//! keeps, each knowing the lines it covers, so a hit can point at
//! `folder, path, lines` (`thread_flow_ports::knowledge::Lines`).
//!
//! Markdown is cut at headings, each heading kept with its section; any other
//! text is cut at blank-line-separated blocks. A piece longer than
//! [`PASSAGE_BYTES`] is cut further at blank lines, then hard at a line
//! boundary. Every line of the file lands in exactly one passage, in order,
//! and the passages' texts joined give the file back byte for byte.

use thread_flow_ports::knowledge::Lines;

/// The most bytes a passage holds, unless one line alone is longer: three
/// passages fit in about 1,500 bytes, so a few hits fit in a small answer.
pub const PASSAGE_BYTES: usize = 500;

/// One piece of a file: the lines it covers and their text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Passage {
    /// The lines it covers, numbered from 1, both ends included.
    pub lines: Lines,
    /// Its text as in the file, line endings kept.
    pub text: String,
}

/// Cuts `content` into passages. `extension` is the file's extension, with or
/// without its dot (`md`, `.markdown`); Markdown is cut at headings, anything
/// else at blank lines. A line ends at `\n`, so `\r\n` counts once, and a
/// last line without one still counts. An empty file has no passage. A line
/// is never cut, so a single line longer than [`PASSAGE_BYTES`] is a passage
/// of its own, longer than the limit.
#[must_use]
pub fn passages(content: &str, extension: &str) -> Vec<Passage> {
    let lines: Vec<&str> = content.split_inclusive('\n').collect();
    let sections = if is_markdown(extension) {
        sections(&lines)
    } else if lines.is_empty() {
        Vec::new()
    } else {
        std::iter::once(0..lines.len()).collect()
    };
    let mut cuts = Vec::new();
    for section in sections {
        if size(&lines[section.clone()]) <= PASSAGE_BYTES {
            cuts.push(section);
        } else {
            group(&lines, section, &mut cuts);
        }
    }
    cuts.into_iter()
        .map(|cut| Passage {
            lines: Lines::new(cut.start + 1, cut.end),
            text: lines[cut].concat(),
        })
        .collect()
}

type Cut = std::ops::Range<usize>;

fn is_markdown(extension: &str) -> bool {
    let bare = extension.strip_prefix('.').unwrap_or(extension);
    ["md", "markdown", "mdown", "mkd", "mdx"]
        .iter()
        .any(|known| bare.eq_ignore_ascii_case(known))
}

fn size(lines: &[&str]) -> usize {
    lines.iter().map(|line| line.len()).sum()
}

fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// Whether `line` opens or closes a fenced code block.
fn is_fence(line: &str) -> bool {
    let bare = line.trim_start();
    bare.starts_with("```") || bare.starts_with("~~~")
}

/// Whether `line` is an ATX heading: up to three spaces, one to six `#`, then
/// a space or the line's end.
fn is_heading(line: &str) -> bool {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return false;
    }
    let rest = &line[indent..];
    let hashes = rest.len() - rest.trim_start_matches('#').len();
    (1..=6).contains(&hashes)
        && rest[hashes..]
            .chars()
            .next()
            .is_none_or(|next| next.is_whitespace())
}

/// Markdown's sections: a new one starts at each heading outside a code
/// fence. A section that is only its heading (and blank lines) joins the one
/// after it while both fit, so a title stays with its first subsection.
fn sections(lines: &[&str]) -> Vec<Cut> {
    let mut starts = vec![0];
    let mut fenced = false;
    for (at, line) in lines.iter().enumerate() {
        if is_fence(line) {
            fenced = !fenced;
        } else if !fenced && at > 0 && is_heading(line) {
            starts.push(at);
        }
    }
    starts.push(lines.len());
    let mut cuts: Vec<Cut> = Vec::new();
    for pair in starts.windows(2) {
        let cut = pair[0]..pair[1];
        if cut.is_empty() {
            continue;
        }
        if let Some(last) = cuts.last_mut() {
            let bare = lines[last.clone()]
                .iter()
                .skip(1)
                .all(|line| is_blank(line));
            if is_heading(lines[last.start])
                && bare
                && size(&lines[last.start..cut.end]) <= PASSAGE_BYTES
            {
                last.end = cut.end;
                continue;
            }
        }
        cuts.push(cut);
    }
    cuts
}

/// Cuts `section` into blocks (lines up to and with the blank lines after
/// them), then groups blocks up to the limit; a block over the limit is cut
/// hard at line boundaries.
fn group(lines: &[&str], section: Cut, cuts: &mut Vec<Cut>) {
    let mut blocks: Vec<Cut> = Vec::new();
    let mut start = section.start;
    for at in section.clone() {
        let ends_block =
            is_blank(lines[at]) && lines.get(at + 1).is_none_or(|next| !is_blank(next));
        if ends_block || at + 1 == section.end {
            blocks.push(start..at + 1);
            start = at + 1;
        }
    }
    let mut open: Option<Cut> = None;
    for block in blocks {
        if let Some(current) = open.as_mut() {
            if size(&lines[current.start..block.end]) <= PASSAGE_BYTES {
                current.end = block.end;
                continue;
            }
            cuts.push(current.clone());
            open = None;
        }
        if size(&lines[block.clone()]) <= PASSAGE_BYTES {
            open = Some(block);
        } else {
            hard(lines, block, cuts);
        }
    }
    if let Some(current) = open {
        cuts.push(current);
    }
}

/// Cuts `block` at line boundaries, each piece at most the limit or one line.
fn hard(lines: &[&str], block: Cut, cuts: &mut Vec<Cut>) {
    let mut start = block.start;
    let mut bytes = 0;
    for at in block.clone() {
        let line = lines[at].len();
        if at > start && bytes + line > PASSAGE_BYTES {
            cuts.push(start..at);
            start = at;
            bytes = 0;
        }
        bytes += line;
    }
    cuts.push(start..block.end);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The promise every cut keeps: passages in order, from line 1 to the
    /// last line, no gap, no overlap, texts joining to the file, each within
    /// the limit unless it is one line.
    fn check(content: &str, extension: &str) -> Vec<Passage> {
        let cut = passages(content, extension);
        let count = content.split_inclusive('\n').count();
        let mut next = 1;
        for passage in &cut {
            assert_eq!(passage.lines.start(), next, "gap or overlap in {content:?}");
            assert!(passage.lines.start() <= passage.lines.end());
            assert_eq!(
                passage.text.split_inclusive('\n').count(),
                passage.lines.count(),
                "text and range disagree in {content:?}"
            );
            assert!(passage.text.len() <= PASSAGE_BYTES || passage.lines.count() == 1);
            next = passage.lines.end() + 1;
        }
        assert_eq!(next, count + 1, "lines left out of {content:?}");
        let joined: String = cut.iter().map(|passage| passage.text.as_str()).collect();
        assert_eq!(joined, content);
        cut
    }

    fn ranges(cut: &[Passage]) -> Vec<(usize, usize)> {
        cut.iter().map(|passage| passage.lines.into()).collect()
    }

    #[test]
    fn every_line_lands_in_one_passage_over_varied_files() {
        let pieces = [
            "# Title",
            "## Part",
            "### Deeper",
            "",
            "   ",
            "plain words in a line",
            "```",
            "# not a heading, in a fence",
            "fn main() {}",
            "key = \"value\"",
            "#hashtag, not a heading",
        ];
        let long = "x".repeat(700);
        let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
        for _ in 0..400 {
            let mut content = String::new();
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let count = (seed >> 33) % 120;
            let crlf = (seed >> 20).is_multiple_of(3);
            for _ in 0..count {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let pick = usize::try_from((seed >> 33) % 13).unwrap_or(0);
                let line = match pick {
                    11 => long.as_str(),
                    12 => "a somewhat longer line of prose that adds up quickly over a section",
                    other => pieces[other],
                };
                content.push_str(line);
                content.push_str(if crlf { "\r\n" } else { "\n" });
            }
            if (seed >> 40).is_multiple_of(2) {
                content.push_str("last line, no ending");
            }
            check(&content, "md");
            check(&content, "rs");
            check(&content, "toml");
        }
    }

    #[test]
    fn an_empty_file_has_no_passage() {
        assert!(check("", "md").is_empty());
        assert!(check("", "txt").is_empty());
    }

    #[test]
    fn one_very_long_line_is_one_passage() {
        let line = "y".repeat(5_000);
        for extension in ["md", "txt"] {
            let cut = check(&line, extension);
            assert_eq!(ranges(&cut), vec![(1, 1)]);
            assert_eq!(cut[0].text, line);
        }
    }

    #[test]
    fn crlf_lines_are_numbered_as_lf_lines_are() {
        let lf = "# One\nfirst\n\n# Two\nsecond\n";
        let crlf = lf.replace('\n', "\r\n");
        let cut = check(&crlf, "md");
        assert_eq!(ranges(&cut), vec![(1, 3), (4, 5)]);
        assert_eq!(ranges(&cut), ranges(&check(lf, "md")));
        assert_eq!(cut[1].text, "# Two\r\nsecond\r\n");
    }

    #[test]
    fn a_file_with_no_heading_is_cut_at_blank_lines() {
        let block = format!("{}\n", "word ".repeat(30));
        let content = format!("{block}{block}\n{block}{block}\n{block}{block}\n");
        let cut = check(&content, "md");
        assert_eq!(ranges(&cut), vec![(1, 3), (4, 6), (7, 9)]);
    }

    #[test]
    fn nested_headings_start_their_own_passages() {
        let content = "# Top\nintro\n## Child\nbody\n### Grandchild\nmore\n## Sibling\nend\n";
        let cut = check(content, "markdown");
        assert_eq!(ranges(&cut), vec![(1, 2), (3, 4), (5, 6), (7, 8)]);
        assert!(cut[2].text.starts_with("### Grandchild"));
    }

    #[test]
    fn a_heading_right_before_another_stays_with_it() {
        let content = "# Title\n## First\nbody\n## Second\nmore\n";
        let cut = check(content, ".MD");
        assert_eq!(ranges(&cut), vec![(1, 3), (4, 5)]);
        assert_eq!(cut[0].text, "# Title\n## First\nbody\n");
    }

    #[test]
    fn a_long_section_is_cut_at_blank_lines_then_hard() {
        let paragraph = format!("{}\n", "word ".repeat(60));
        let mut content = String::from("# Long\n");
        for _ in 0..3 {
            content.push_str(&paragraph);
            content.push('\n');
        }
        for _ in 0..4 {
            content.push_str(&paragraph);
        }
        let cut = check(&content, "md");
        assert!(cut.len() >= 4);
        assert!(cut[0].text.starts_with("# Long\n"));
    }

    #[test]
    fn code_is_grouped_by_blocks_and_fences_hide_headings() {
        let content = "fn a() {}\n\nfn b() {}\n";
        assert_eq!(ranges(&check(content, "rs")), vec![(1, 3)]);
        let fenced = "# Doc\n```\n# comment\n```\ntext\n";
        assert_eq!(ranges(&check(fenced, "md")), vec![(1, 5)]);
        assert_eq!(ranges(&check(fenced, "toml")), vec![(1, 5)]);
    }
}
