# 0028. One TLS, in Rust, on every system

- Status: Accepted
- Date: 2026-12-18
- Affects: `crates/channels` (its IMAP connection), the workspace's `Cargo.lock`,
  `app/src-tauri/tests/mobile.rs`, `.github/workflows/mobile.yml`

## Context

Thread Flow is meant first for phones and tablets, and the pipeline's mobile check builds the
shell's library for Android and iOS. On Android it failed: `openssl-sys` has no OpenSSL to build
against there. It came in through the mail channel alone: `imap` 2.4's default feature `tls` pulls
`native-tls`, which is OpenSSL on Linux and Android, Schannel on Windows and Security.framework on
Apple systems, and the IMAP adapter called `native-tls` itself.

HTTP was already rustls: the workspace takes `reqwest` with its `rustls` feature, which is rustls
with aws-lc-rs and `rustls-platform-verifier`. So the product had two TLS stacks, and mail behaved
differently on each system.

## Decision

1. **TLS is rustls on every system and for every connection.** No crate in the workspace's tree
   pulls OpenSSL or `native-tls`, on any target. `imap` is taken without its default features, and
   the IMAP adapter hands it a rustls stream it made itself. No mail library is swapped.
2. **Its crypto is aws-lc-rs**, the provider `reqwest`'s `rustls` already uses, named explicitly
   where the adapter builds its configuration, so one process holds one provider.
3. **A server's certificate is checked by `rustls-platform-verifier`, stated once:** the system's
   own verifier where the system has one, as `reqwest` already does. Windows, macOS, iOS and
   Android check with their own trust store and their own rules (distrust, revocation where the
   system does it). Linux has no system verifier: there the system's CA bundle is read and webpki
   checks it. `webpki-roots`, a copy of Mozilla's roots built into the binary, is not used: it
   would need a release of Thread Flow for every change to the roots, and would trust what the
   person's system does not.
4. **A test holds it.** `app/src-tauri/tests/mobile.rs` fails when `Cargo.lock` names `openssl`,
   `openssl-sys` or `native-tls`. The lock holds every package of every target, so a feature that
   brings one back fails on any desk, not only in the mobile check.

## Consequences

- The mail channel builds for a phone without OpenSSL; the pipeline's mobile check is the proof.
- The same TLS code, and the same protocol versions, run on every system.
- What a person may notice: the roots trusted are the system's own, as before on Windows and Apple
  systems, and on Linux the CA bundle the system keeps, which OpenSSL read too; a certificate the
  person added to the system is trusted, and one the system distrusts is refused. A mail server
  that offers only TLS 1.0 or 1.1 is refused: rustls speaks 1.2 and 1.3.
- On Android the system's verifier is reached through the JVM: before the core connects anywhere
  on a phone, the shell must hand the verifier the app's context
  (`rustls_platform_verifier::android::init_with_env`) and ship its small Kotlin part. Until then a
  check of a certificate there stops the program. No connection is made on a phone today: the
  core does not run there (`design/seams/screens.md`, "On a phone or tablet").
