# A1: the app reads the design-loop weave from a place, not the build

Branch `work/A1`. Worktree `D:/hopecurrent/wt/tf-A1`.

## What changes

`crates/server/src/design_loop.rs` no longer compiles the weave into the app
with 33 `include_str!` calls. `FILES` becomes the weave's files by relative
path, and `lay_out` reads each from a **place** at run time and writes it under
`DATA/weaves/design-loop`.

## The place

- **The place.** A path to the folder that holds the weave, the folder a person
  opens the way they open a document. It holds `design-loop.stol.json` and its
  siblings (`leaves/`, `lib/`, `prompts/`, `mechanical/`, and the rest). A URL
  is the same seam: the files port's `read` is where a URL reader slots in.
- **Where it comes from.** The composition root (`crates/server/src/run.rs`)
  resolves it from the environment variable `THREAD_FLOW_DESIGN_LOOP` (the
  person's way of pointing at the weave). When that is unset it falls back to
  the copy in this tree, `weaves/design-loop`, so the app keeps working until C1
  removes that copy and points the place at the weave's own repository.
- **When the place is not there.** `lay_out` fails with a clear error naming the
  place and the missing file, and the start refuses with that message rather
  than running a half-laid-out weave.

## Decisions made (the plan does not make them)

1. The plan assumed a home folder named by convention. The person corrected
   that: a weave has no set home; the app takes a place. The place is an
   explicit argument, resolved from an environment variable with a temporary
   in-tree fallback. This reads the weave from a place at run time while the
   weave still sits in the tree.
2. The plan named `ship_design_loop` as the place to thread the home through,
   which changes its signature. That breaks the call in
   `crates/server/tests/registry.rs`, which B3 owns, and the pre-commit hook
   runs `cargo xtask lint` (it compiles the tests), so a broken test blocks the
   commit. To keep the tree green, `ship_design_loop` keeps its two-argument
   signature and resolves the place from `design_loop::place()`, and a new
   `ship_design_loop_at` takes the place the composition root names. B3 can
   still drop the file assertion.

## Acceptance

```
$ cargo test -p thread-flow-server --no-fail-fast
```

Every target passes on this change except four that fail the same way on
`origin/main` (checked by stashing the change and re-running): `accept` (no
sandbox runtime on this desk), `disk` and `files_contract` (Windows refuses the
symlinks the tests make), and `runner` (no sandbox runtime). The targets this
change touches pass:

```
tests\registry.rs     test result: ok. 32 passed; 0 failed
tests\weave.rs        test result: ok. 87 passed; 0 failed
tests\weave_runs.rs   test result: ok. 36 passed; 0 failed
tests\threading.rs    test result: ok. 31 passed; 0 failed
tests\supervisor.rs   test result: ok. 68 passed; 0 failed
```

```
$ cargo xtask lint
```

The shell, TypeScript, clone, prose, and Rust checks pass (the Rust check
compiles the tests, so the registry test compiles and passes).

No test caught the old behaviour and now fails. The registry test still asserts
the laid-out file, and the file is still laid out, from the place now. B3
removes that assertion, not because it fails, but because the file's provenance
moved to a place the test does not control.
