# The core's scenarios

Each `.json` file here is one scenario: what it shows (`about`), whether the core has a model
(`model`, true unless false), the files the device holds first (`files`), and the events the
core takes, in order (`events`), each as the core's `Event` reads from JSON. `baselines.rs`
plays each one into a core over the fakes with every port taped, and keeps the tape in
`baselines/` as an `insta` snapshot: every call through a port with its answer, and every
view, fault, and alarm. A change in what the core decides, writes, prompts or shows is a diff
there; review it with `cargo insta review`. The same test replays each tape into a fresh core
and expects the same outcome, and the program's `trace_baselines.rs` keeps each one's log.

A new scenario is a new file here. rstest finds the files when the test compiles, so touch
`baselines.rs` after adding one, then run the test once to write its baseline.
