# 0022. `stol` is a pinned release, fetched and checked

- Status: Accepted
- Date: 2026-12-14
- Supersedes: 0021 in part (Thread Flow builds `stol` at a pinned commit)
- Affects: server (the pin and the binary's path), the tooling (`cargo xtask stol`)
- Specs: `specs/11-weaves.md` (`WEAVE-pin`); `specs/04-server.md` (`PROG-data-folder`)

## Context

0021 had Thread Flow build `stol` from one commit of its repository. That build takes minutes and
several gigabytes of build folder on every device and for every data folder, and it needs stol's
own toolchain there. stol now publishes releases, each with the built binary for macOS on arm64
and for Linux on x86_64 and arm64, and a `SHA256SUMS` beside them.

## Decision

1. **The pin is a release.** `stol.pin` holds the release's tag and, for each asset Thread Flow
   fetches, that asset's SHA-256. It is still one place. A branch and a bare commit are refused.
2. **`cargo xtask stol` fetches; it builds nothing.** It downloads the asset for the machine's
   platform with the device's own `gh`, and there is no build to fall back on. A platform with no
   asset is refused.
3. **The checksum is in this repository, and is checked before the binary is kept.** The
   release's own `SHA256SUMS` shows only that a download is whole. The pin's checksum shows it is
   the asset that was pinned, so an asset replaced under the same tag is refused. An asset whose
   SHA-256 is not the pin's is not unpacked, and nothing of it is kept.
4. **The binary is kept where it was,** as `DATA/stol/TAG/stol`, with the tag where the commit
   was. What is handed that path, the sandbox's allowance and the Supervisor, does not change.

## Consequences

- Getting `stol` takes seconds and one small download, on a device with no Rust toolchain.
- Moving the pin is a change to `stol.pin`: the new tag, and that release's `SHA256SUMS` under it.
- Thread Flow can run only a `stol` that was released. A change in stol reaches Thread Flow after
  stol releases it.
- A platform stol releases no binary for cannot run a weave until stol releases one for it.
- Each data folder keeps its own copy of the binary, as before.
