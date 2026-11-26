# Views kept from the app's dumps

Each file here is a view the app drew, kept from its dumps by `cargo xtask keep-dump`, so a
fault a person saw in the window stays a regression test. `test/rendered.test.ts` draws each
one and keeps its HTML in `test/rendered/kept/`. A kept view holds what the person and the
models wrote that day, so keep only a dump whose words may go into the repo.
