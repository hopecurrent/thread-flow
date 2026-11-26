// SPDX-License-Identifier: LicenseRef-Proprietary
//! The test record (T-record, K-records): one case per test, read from
//! cargo's or nextest's output, and written as JUnit XML. A case is a suite,
//! a name, a result, its seconds and a message.

/// One test's case.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    /// The suite the test belongs to.
    pub suite: String,
    /// The test's name.
    pub name: String,
    /// `passed`, `failed` or `skipped`.
    pub result: String,
    /// The seconds it took, as printed.
    pub seconds: String,
    /// Why it failed or was skipped, when it was.
    pub message: String,
}

/// The facts the run's record carries: when, where, and the commit's tree.
#[derive(Debug, Clone)]
pub struct Facts {
    /// When the run started, as ISO 8601.
    pub when: String,
    /// The machine's name, as the system reports it.
    pub machine: String,
    /// The commit's short hash.
    pub commit: String,
    /// `clean` or `changed`.
    pub tree: String,
}

/// Reads libtest's plain output as cases. `Running ...` and `Doc-tests ...`
/// start a target; `test NAME ... ok|FAILED|ignored` is one case in it.
#[must_use]
pub fn cargo_cases(text: &str) -> Vec<Case> {
    let mut suite = String::new();
    let mut cases = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("Running ") {
            suite = rest.split(" (").next().unwrap_or(rest).replace('\\', "/");
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("Doc-tests ") {
            suite = format!("doc-tests {rest}");
            continue;
        }
        let Some(rest) = trimmed.strip_prefix("test ") else {
            continue;
        };
        let Some((name, tail)) = rest.rsplit_once(" ... ") else {
            continue;
        };
        let result = match tail.trim() {
            "ok" => "passed",
            "FAILED" => "failed",
            "ignored" => "skipped",
            _ => continue,
        };
        cases.push(Case {
            suite: suite.clone(),
            name: name.to_owned(),
            result: result.to_owned(),
            seconds: String::from("0"),
            message: String::new(),
        });
    }
    cases
}

/// Reads nextest's default output as cases. One `PASS|FAIL [time] (i/n)
/// suite name` line is one case; the summary line is not.
#[must_use]
pub fn nextest_cases(text: &str) -> Vec<Case> {
    let mut cases = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let Some(first) = words.next() else {
            continue;
        };
        if first != "PASS" && first != "FAIL" {
            continue;
        }
        let rest: Vec<&str> = words.collect();
        let Some(at) = rest.iter().position(|word| {
            let inner = word.trim_start_matches('(').trim_end_matches(')');
            inner.contains('/') && inner.chars().all(|c| c.is_ascii_digit() || c == '/')
        }) else {
            continue;
        };
        let after = &rest[at + 1..];
        let Some((name, suite)) = after.split_last() else {
            continue;
        };
        cases.push(Case {
            suite: suite.join(" "),
            name: (*name).to_owned(),
            result: if first == "PASS" { "passed" } else { "failed" }.to_owned(),
            seconds: String::from("0"),
            message: String::new(),
        });
    }
    cases
}

/// Writes `cases` as one JUnit XML document, with `facts` in its properties.
#[must_use]
pub fn xml(cases: &[Case], facts: &Facts) -> String {
    let failures = cases.iter().filter(|case| case.result == "failed").count();
    let skipped = cases.iter().filter(|case| case.result == "skipped").count();
    let seconds: f64 = cases
        .iter()
        .filter_map(|case| case.seconds.parse::<f64>().ok())
        .sum();
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<testsuites tests=\"{}\" failures=\"{failures}\" skipped=\"{skipped}\" time=\"{seconds}\">\n",
        cases.len()
    ));
    out.push_str(&format!(
        "  <testsuite name=\"thread-flow\" tests=\"{}\" failures=\"{failures}\" skipped=\"{skipped}\" time=\"{seconds}\" timestamp=\"{}\">\n",
        cases.len(),
        esc(&facts.when)
    ));
    out.push_str("    <properties>\n");
    out.push_str(&format!(
        "      <property name=\"commit\" value=\"{}\"/>\n",
        esc(&facts.commit)
    ));
    out.push_str(&format!(
        "      <property name=\"tree\" value=\"{}\"/>\n",
        esc(&facts.tree)
    ));
    out.push_str(&format!(
        "      <property name=\"machine\" value=\"{}\"/>\n",
        esc(&facts.machine)
    ));
    out.push_str("    </properties>\n");
    for case in cases {
        out.push_str(&format!(
            "    <testcase classname=\"{}\" name=\"{}\" time=\"{}\">",
            esc(&case.suite),
            esc(&case.name),
            case.seconds
        ));
        if case.result == "failed" {
            out.push_str(&format!("<failure message=\"{}\"/>", esc(&case.message)));
        }
        if case.result == "skipped" {
            out.push_str(&format!("<skipped message=\"{}\"/>", esc(&case.message)));
        }
        out.push_str("</testcase>\n");
    }
    out.push_str("  </testsuite>\n");
    out.push_str("</testsuites>\n");
    out
}

/// Escapes XML's five special characters.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cargo_output_becomes_cases() {
        let text = "Running src/lib.rs\n\
                    test a_passes ... ok\n\
                    test a_fails ... FAILED\n\
                    Doc-tests thread-flow\n\
                    test a_doc ... ok\n";
        let cases = cargo_cases(text);
        assert_eq!(cases.len(), 3);
        assert_eq!(cases[0].suite, "src/lib.rs");
        assert_eq!(cases[0].name, "a_passes");
        assert_eq!(cases[0].result, "passed");
        assert_eq!(cases[1].result, "failed");
        assert_eq!(cases[2].suite, "doc-tests thread-flow");
    }

    #[test]
    fn nextest_output_becomes_cases() {
        let text = "        PASS [   0.001s] (  1/2) thread-flow-core a_passes\n\
                    \x20       FAIL [   0.002s] (  2/2) thread-flow-core a_fails\n";
        let cases = nextest_cases(text);
        assert_eq!(cases.len(), 2);
        assert_eq!(cases[0].suite, "thread-flow-core");
        assert_eq!(cases[0].name, "a_passes");
        assert_eq!(cases[0].result, "passed");
        assert_eq!(cases[1].result, "failed");
    }

    #[test]
    fn xml_escapes_and_counts() {
        let facts = Facts {
            when: String::from("2026-11-24T00:00:00Z"),
            machine: String::from("mac"),
            commit: String::from("abc123"),
            tree: String::from("clean"),
        };
        let cases = vec![
            Case {
                suite: String::from("s"),
                name: String::from("a & b"),
                result: String::from("passed"),
                seconds: String::from("0"),
                message: String::new(),
            },
            Case {
                suite: String::from("s"),
                name: String::from("c"),
                result: String::from("failed"),
                seconds: String::from("0"),
                message: String::from("<bad>"),
            },
        ];
        let xml = xml(&cases, &facts);
        assert!(xml.contains("tests=\"2\""));
        assert!(xml.contains("failures=\"1\""));
        assert!(xml.contains("a &amp; b"));
        assert!(xml.contains("&lt;bad&gt;"));
        assert!(xml.contains("timestamp=\"2026-11-24T00:00:00Z\""));
    }
}
