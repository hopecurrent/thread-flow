# The wire's calls

Each `.json` file here is one call, as `inference_providers::Call` reads from JSON, with
`PROFILE` in place of a host's name. `wire_baselines.rs` sends each call to every host
thread-flow ships, through a recorded transport, and keeps what each host would receive in
`baselines/`: the address, the headers but the key, and the body; or the reason the host
refused the call before sending. A change in what goes to a model host is a diff there;
review it with `cargo insta review`. A new call is a new file here; touch
`wire_baselines.rs` after adding one.
