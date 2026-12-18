// SPDX-License-Identifier: LicenseRef-Proprietary
#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "a test fails loudly with expect and panic; this crate is test code, not shipped source (ADR 0016)"
)]
//! The shell is built for a phone and a tablet first: the owner's direction
//! is that the app is phone and tablet first, and Tauri 2 builds the shell's
//! one library for Android and iOS. This guard protects the four things
//! that build needs from the shell's own files, so that removing one fails a
//! test the day it is removed, and not on the day someone builds for a
//! phone:
//!
//! - the library is linked as Tauri's mobile targets link it: a static
//!   library (iOS), a dynamic one (Android), and a Rust library (the
//!   desktop binary and these tests), in `Cargo.toml`'s `crate-type`;
//! - a phone starts the library's entry, `run`, the function `main.rs`
//!   calls on a desktop: a public function of `src/one_system.rs` carries
//!   Tauri's mobile entry point,
//!   `#[cfg_attr(mobile, tauri::mobile_entry_point)]`, and calls
//!   `crate::run`. It is there, not in `lib.rs`, so that every `mobile`
//!   configuration stays in the one file of the shell that names a system;
//! - `src/one_system.rs` answers for Android and iOS: decision 0025 (point
//!   1, and point 3's "a system with neither file does not compile") makes
//!   that file the shell's one place that names a system, and a system it
//!   does not answer for refuses to compile, so a `compile_error!` that is
//!   not excluded for `target_os = "android"` and `"ios"` stops the mobile
//!   build;
//! - the workspace's lock holds no OpenSSL and no `native-tls`, for any
//!   target: Android has no OpenSSL to build against, and TLS is rustls on
//!   every system (decision 0028). The lock names every package of every
//!   target, so one that comes back through a feature fails here.
//!
//! The manifest is read as TOML and the sources as Rust's syntax (`syn`),
//! never as lines: a comment, a string, or a form spread over lines does not
//! fool it. A `compile_error!` refuses a system unless the `cfg` over it,
//! with every `cfg` of the modules, functions and blocks around it, is false
//! there; a `cfg` the guard cannot decide for that system counts as true,
//! since it may be. The companion tests plant each form in a text of their
//! own and show the reader is right about it.

use std::path::PathBuf;

use syn::punctuated::Punctuated;
use syn::visit::Visit;
use syn::{Attribute, Expr, ImplItem, Item, Meta, Stmt, Token};

/// The shell's folder, `app/src-tauri`.
fn shell() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// The text of the shell's file at `path`, under its folder.
fn read(path: &str) -> String {
    std::fs::read_to_string(shell().join(path)).expect("the shell's file can be read")
}

/// The kinds the manifest's `[lib]` is linked as, in its order.
fn crate_types(manifest: &str) -> Vec<String> {
    let table: toml::Table = manifest.parse().expect("the manifest is TOML");
    table
        .get("lib")
        .and_then(|lib| lib.get("crate-type"))
        .and_then(toml::Value::as_array)
        .map(|kinds| {
            kinds
                .iter()
                .filter_map(toml::Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// The packages of TLS in C that a phone cannot build, or that pull one in
/// (decision 0028).
const TLS_IN_C: [&str; 3] = ["openssl", "openssl-sys", "native-tls"];

/// The names of the packages `lock` holds that are in [`TLS_IN_C`].
fn tls_in_c(lock: &str) -> Vec<String> {
    let table: toml::Table = lock.parse().expect("the lock is TOML");
    table
        .get("package")
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|package| package.get("name").and_then(toml::Value::as_str))
        .filter(|name| TLS_IN_C.contains(name))
        .map(str::to_owned)
        .collect()
}

/// Whether every kind of `wanted` is among `kinds`.
fn holds_all(kinds: &[String], wanted: &[&str]) -> bool {
    wanted
        .iter()
        .all(|kind| kinds.iter().any(|held| held == kind))
}

/// The names of the library's functions `main_rs` calls, as
/// `thread_flow_shell_lib::NAME(…)`.
fn entries_called(main_rs: &str) -> Vec<String> {
    struct Calls(Vec<String>);
    impl<'ast> Visit<'ast> for Calls {
        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            if let Expr::Path(path) = call.func.as_ref() {
                let names: Vec<String> = path
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.to_string())
                    .collect();
                if let [library, name] = names.as_slice()
                    && library == "thread_flow_shell_lib"
                {
                    self.0.push(name.clone());
                }
            }
            syn::visit::visit_expr_call(self, call);
        }
    }
    let file = syn::parse_file(main_rs).expect("main.rs is Rust");
    let mut calls = Calls(Vec::new());
    calls.visit_file(&file);
    calls.0
}

/// The public functions of `source`, by their path in the file, that carry
/// `#[cfg_attr(mobile, tauri::mobile_entry_point)]` and call `crate::run`:
/// at the top of the file or in its public modules.
fn phone_entries(source: &str) -> Vec<String> {
    let file = syn::parse_file(source).expect("the source is Rust");
    let mut found = Vec::new();
    public_entries(&file.items, "", &mut found);
    found
}

fn public_entries(items: &[Item], above: &str, found: &mut Vec<String>) {
    for item in items {
        match item {
            Item::Fn(function)
                if matches!(function.vis, syn::Visibility::Public(_))
                    && function.attrs.iter().any(is_the_mobile_entry_point)
                    && calls_the_librarys_run(&function.block) =>
            {
                found.push(format!("{above}{}", function.sig.ident));
            }
            Item::Mod(module) if matches!(module.vis, syn::Visibility::Public(_)) => {
                if let Some((_, inner)) = &module.content {
                    public_entries(inner, &format!("{above}{}::", module.ident), found);
                }
            }
            _ => {}
        }
    }
}

/// Whether `block` calls `crate::run`.
fn calls_the_librarys_run(block: &syn::Block) -> bool {
    struct Run(bool);
    impl<'ast> Visit<'ast> for Run {
        fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
            if let Expr::Path(path) = call.func.as_ref() {
                let names: Vec<String> = path
                    .path
                    .segments
                    .iter()
                    .map(|segment| segment.ident.to_string())
                    .collect();
                self.0 |= names == ["crate", "run"];
            }
            syn::visit::visit_expr_call(self, call);
        }
    }
    let mut run = Run(false);
    run.visit_block(block);
    run.0
}

/// Whether `attribute` is `#[cfg_attr(mobile, tauri::mobile_entry_point)]`,
/// however it is spaced.
fn is_the_mobile_entry_point(attribute: &Attribute) -> bool {
    if !attribute.path().is_ident("cfg_attr") {
        return false;
    }
    let Ok(parts) = attribute.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
    else {
        return false;
    };
    let parts: Vec<&Meta> = parts.iter().collect();
    match parts.as_slice() {
        [Meta::Path(predicate), Meta::Path(applied)] => {
            let applied: Vec<String> = applied
                .segments
                .iter()
                .map(|segment| segment.ident.to_string())
                .collect();
            predicate.is_ident("mobile") && applied == ["tauri", "mobile_entry_point"]
        }
        _ => false,
    }
}

/// What a `cfg` is on one system: true, false, or not known to the guard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Is {
    Yes,
    No,
    Unknown,
}

impl Is {
    fn not(self) -> Is {
        match self {
            Is::Yes => Is::No,
            Is::No => Is::Yes,
            Is::Unknown => Is::Unknown,
        }
    }

    /// Every one of `all` together: false if one is, else not known if one
    /// is, else true.
    fn all(all: impl IntoIterator<Item = Is>) -> Is {
        all.into_iter()
            .fold(Is::Yes, |held, next| match (held, next) {
                (Is::No, _) | (_, Is::No) => Is::No,
                (Is::Unknown, _) | (_, Is::Unknown) => Is::Unknown,
                (Is::Yes, Is::Yes) => Is::Yes,
            })
    }

    /// Any one of `any`: true if one is, else not known if one is, else
    /// false.
    fn any(any: impl IntoIterator<Item = Is>) -> Is {
        Is::all(any.into_iter().map(Is::not)).not()
    }
}

/// A phone's system, as Rust's `cfg` knows it.
#[derive(Clone, Copy, Debug)]
struct Phone {
    /// Its `target_os`.
    target_os: &'static str,
    /// Its `target_vendor`, as every target of the system has it: Rust's
    /// Android targets name none (`unknown`), its iOS targets `apple`.
    vendor: Option<&'static str>,
}

const ANDROID: Phone = Phone {
    target_os: "android",
    vendor: Some("unknown"),
};

const IOS: Phone = Phone {
    target_os: "ios",
    vendor: Some("apple"),
};

impl Phone {
    /// What the `cfg` predicate `predicate` is on this system. Both phones'
    /// systems are of Unix's family, and Tauri's build sets `mobile` on them
    /// and `desktop` on no phone.
    fn holds(self, predicate: &Meta) -> Is {
        let named = |yes: bool| if yes { Is::Yes } else { Is::No };
        match predicate {
            Meta::Path(path) => match path.get_ident().map(ToString::to_string).as_deref() {
                Some("unix" | "mobile") => Is::Yes,
                Some("windows" | "desktop") => Is::No,
                _ => Is::Unknown,
            },
            Meta::NameValue(pair) => {
                let Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(value),
                    ..
                }) = &pair.value
                else {
                    return Is::Unknown;
                };
                let value = value.value();
                match pair.path.get_ident().map(ToString::to_string).as_deref() {
                    Some("target_os") => named(value == self.target_os),
                    Some("target_family") => named(value == "unix"),
                    Some("target_vendor") => self
                        .vendor
                        .map_or(Is::Unknown, |vendor| named(value == vendor)),
                    _ => Is::Unknown,
                }
            }
            Meta::List(list) => {
                let Ok(inner) =
                    list.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
                else {
                    return Is::Unknown;
                };
                let inner = inner.iter().map(|each| self.holds(each));
                match list.path.get_ident().map(ToString::to_string).as_deref() {
                    Some("all") => Is::all(inner),
                    Some("any") => Is::any(inner),
                    Some("not") => Is::all(inner).not(),
                    _ => Is::Unknown,
                }
            }
        }
    }

    /// What the `cfg` attributes among `attributes` say together on this
    /// system: true when there are none.
    fn kept(self, attributes: &[Attribute]) -> Is {
        Is::all(
            attributes
                .iter()
                .filter(|attribute| attribute.path().is_ident("cfg"))
                .map(|attribute| {
                    attribute
                        .parse_args::<Meta>()
                        .map_or(Is::Unknown, |predicate| self.holds(&predicate))
                }),
        )
    }

    /// The `compile_error!`s of `source` this system may compile, each by
    /// its message: in the file, its modules, its functions, its impls and
    /// their blocks, under every `cfg` around it.
    fn refusals(self, source: &str) -> Vec<String> {
        let file = syn::parse_file(source).expect("the source is Rust");
        let mut found = Vec::new();
        self.items(&file.items, self.kept(&file.attrs), &mut found);
        found
    }

    fn items(self, items: &[Item], around: Is, found: &mut Vec<String>) {
        for item in items {
            match item {
                Item::Macro(call) => self.call(&call.mac, &call.attrs, around, found),
                Item::Mod(module) => {
                    if let Some((_, inner)) = &module.content {
                        self.items(inner, Is::all([around, self.kept(&module.attrs)]), found);
                    }
                }
                Item::Fn(function) => {
                    let here = Is::all([around, self.kept(&function.attrs)]);
                    self.statements(&function.block.stmts, here, found);
                }
                Item::Impl(block) => {
                    let here = Is::all([around, self.kept(&block.attrs)]);
                    for inner in &block.items {
                        match inner {
                            ImplItem::Fn(function) => self.statements(
                                &function.block.stmts,
                                Is::all([here, self.kept(&function.attrs)]),
                                found,
                            ),
                            ImplItem::Macro(call) => {
                                self.call(&call.mac, &call.attrs, here, found);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn statements(self, statements: &[Stmt], around: Is, found: &mut Vec<String>) {
        for statement in statements {
            match statement {
                Stmt::Macro(call) => self.call(&call.mac, &call.attrs, around, found),
                Stmt::Item(item) => self.items(std::slice::from_ref(item), around, found),
                Stmt::Expr(Expr::Block(block), _) => self.statements(
                    &block.block.stmts,
                    Is::all([around, self.kept(&block.attrs)]),
                    found,
                ),
                _ => {}
            }
        }
    }

    fn call(self, mac: &syn::Macro, attributes: &[Attribute], around: Is, found: &mut Vec<String>) {
        let is_compile_error = mac
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "compile_error");
        if is_compile_error && Is::all([around, self.kept(attributes)]) != Is::No {
            found.push(mac.tokens.to_string());
        }
    }
}

#[test]
fn the_library_is_linked_as_a_static_a_dynamic_and_a_rust_library() {
    let kinds = crate_types(&read("Cargo.toml"));
    assert!(
        holds_all(&kinds, &["staticlib", "cdylib", "rlib"]),
        "app/src-tauri/Cargo.toml's [lib] crate-type is {kinds:?}; Tauri's mobile targets link \
         staticlib (iOS) and cdylib (Android), and the desktop binary and the tests rlib"
    );
}

#[test]
fn main_calls_the_librarys_entry_run() {
    assert_eq!(entries_called(&read("src/main.rs")), ["run"]);
}

#[test]
fn a_phone_starts_the_librarys_run_through_tauris_mobile_entry_point() {
    let entries = phone_entries(&read("src/one_system.rs"));
    assert_eq!(
        entries.len(),
        1,
        "app/src-tauri/src/one_system.rs has {entries:?} as the public functions that carry \
         #[cfg_attr(mobile, tauri::mobile_entry_point)] and call crate::run; a phone starts \
         the app through exactly one"
    );
}

#[rstest::rstest]
#[case::android(ANDROID)]
#[case::ios(IOS)]
fn one_system_compiles_for_a_phone(#[case] phone: Phone) {
    let refusals = phone.refusals(&read("src/one_system.rs"));
    assert!(
        refusals.is_empty(),
        "app/src-tauri/src/one_system.rs refuses to compile for {}: {refusals:?}",
        phone.target_os
    );
}

#[test]
fn the_workspace_locks_no_openssl_and_no_native_tls() {
    let found = tls_in_c(&read("../../Cargo.lock"));
    assert!(
        found.is_empty(),
        "Cargo.lock holds {found:?}; Android has no OpenSSL to build against, and TLS is rustls \
         on every system (design/decisions/0028-one-tls-in-rust-on-every-system.md): find the \
         crate that pulls it with `cargo tree -i NAME --target all -e features` and turn its \
         rustls feature on instead"
    );
}

#[rstest::rstest]
#[case::openssl_sys(
    "version = 4\n[[package]]\nname = \"openssl-sys\"\nversion = \"0.9.118\"\n",
    &["openssl-sys"]
)]
#[case::native_tls_and_openssl(
    "[[package]]\nname = \"native-tls\"\n[[package]]\nname = \"openssl\"\n",
    &["native-tls", "openssl"]
)]
#[case::a_name_that_starts_alike("[[package]]\nname = \"openssl-probe\"\n", &[])]
#[case::named_as_a_dependency_alone(
    "[[package]]\nname = \"imap\"\ndependencies = [\"native-tls\"]\n",
    &[]
)]
#[case::in_a_comment("# name = \"openssl-sys\"\n[[package]]\nname = \"rustls\"\n", &[])]
#[case::no_packages("version = 4\n", &[])]
fn the_lock_reader_finds_tls_in_c_only_as_a_package(#[case] lock: &str, #[case] found: &[&str]) {
    assert_eq!(tls_in_c(lock), found);
}

#[rstest::rstest]
#[case::kinds_in_another_order(
    "[lib]\nname = \"x\"\ncrate-type = [\"rlib\", \"cdylib\", \"staticlib\"]\n",
    true
)]
#[case::kinds_over_lines(
    "[lib]\ncrate-type = [\n  \"staticlib\",\n  \"cdylib\",\n  \"rlib\",\n]\n",
    true
)]
#[case::the_rust_library_alone("[lib]\nname = \"x\"\n", false)]
#[case::no_static_library("[lib]\ncrate-type = [\"cdylib\", \"rlib\"]\n", false)]
#[case::the_kinds_in_a_comment(
    "[lib]\n# crate-type = [\"staticlib\", \"cdylib\", \"rlib\"]\n",
    false
)]
#[case::the_kinds_on_another_table(
    "[lib]\nname = \"x\"\n[package]\ncrate-type = [\"staticlib\", \"cdylib\", \"rlib\"]\n",
    false
)]
fn the_manifest_reader_finds_the_kinds_only_on_lib(#[case] manifest: &str, #[case] held: bool) {
    let kinds = crate_types(manifest);
    assert_eq!(holds_all(&kinds, &["staticlib", "cdylib", "rlib"]), held);
}

#[rstest::rstest]
#[case::as_one_system_writes_it(
    "pub mod phone {\n    #[cfg_attr(mobile, tauri::mobile_entry_point)]\n    pub fn start() {\n        let _status = crate::run();\n    }\n}",
    &["phone::start"]
)]
#[case::at_the_top_spaced_over_lines(
    "#[cfg_attr(\n    mobile,\n    tauri :: mobile_entry_point\n)]\n/// Starts.\npub fn start() { drop(crate::run()) }",
    &["start"]
)]
#[case::among_other_attributes(
    "#[inline]\n#[cfg_attr(mobile, tauri::mobile_entry_point)]\n#[allow(unused)]\npub fn start() { crate::run(); }",
    &["start"]
)]
#[case::no_attribute("pub fn start() { crate::run(); }", &[])]
#[case::in_a_comment(
    "// #[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn start() { crate::run(); }",
    &[]
)]
#[case::on_desktop(
    "#[cfg_attr(desktop, tauri::mobile_entry_point)]\npub fn start() { crate::run(); }",
    &[]
)]
#[case::another_macro(
    "#[cfg_attr(mobile, tauri::command)]\npub fn start() { crate::run(); }",
    &[]
)]
#[case::not_public(
    "#[cfg_attr(mobile, tauri::mobile_entry_point)]\nfn start() { crate::run(); }",
    &[]
)]
#[case::in_a_private_module(
    "mod phone {\n#[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn start() { crate::run(); }\n}",
    &[]
)]
#[case::calling_nothing("#[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn start() {}", &[])]
#[case::calling_another_run(
    "#[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn start() { other::run(); }",
    &[]
)]
#[case::naming_run_in_a_string(
    "#[cfg_attr(mobile, tauri::mobile_entry_point)]\npub fn start() { drop(\"crate::run()\"); }",
    &[]
)]
fn the_entry_reader_finds_a_public_function_that_starts_the_librarys_run(
    #[case] source: &str,
    #[case] entries: &[&str],
) {
    assert_eq!(phone_entries(source), entries);
}

#[rstest::rstest]
#[case::desktops_alone(
    "#[cfg(not(any(target_os = \"macos\", target_os = \"linux\", target_os = \"windows\")))]\ncompile_error!(\"no\");",
    1
)]
#[case::with_no_cfg("compile_error!(\"no\");", 1)]
#[case::under_a_cfg_not_known("#[cfg(not(feature = \"x\"))]\ncompile_error!(\"no\");", 1)]
#[case::in_a_function_of_unix("#[cfg(unix)]\nfn f() { compile_error!(\"no\"); }", 1)]
#[case::phones_excluded(
    "#[cfg(not(any(target_os = \"macos\", target_os = \"linux\", target_os = \"windows\", target_os = \"android\", target_os = \"ios\")))]\ncompile_error!(\"no\");",
    0
)]
#[case::mobile_excluded(
    "#[cfg(not(any(target_os = \"macos\", target_os = \"linux\", target_os = \"windows\", mobile)))]\ncompile_error!(\"no\");",
    0
)]
#[case::in_a_module_of_desktops("#[cfg(desktop)]\nmod m {\n    compile_error!(\"no\");\n}", 0)]
#[case::in_a_function_of_windows("#[cfg(windows)]\nfn f() { compile_error!(\"no\"); }", 0)]
#[case::in_a_file_of_desktops("#![cfg(desktop)]\ncompile_error!(\"no\");", 0)]
#[case::in_a_comment("// compile_error!(\"no\");\nfn f() {}", 0)]
#[case::in_a_string("const NO: &str = \"compile_error!(no)\";", 0)]
fn the_source_reader_finds_each_refusal_of_android(#[case] source: &str, #[case] refusals: usize) {
    assert_eq!(ANDROID.refusals(source).len(), refusals);
}

#[rstest::rstest]
#[case::apples_alone("#[cfg(target_vendor = \"apple\")]\ncompile_error!(\"no\");", 1, 0)]
#[case::android_alone("#[cfg(target_os = \"android\")]\ncompile_error!(\"no\");", 0, 1)]
#[case::in_an_impl_of_neither(
    "struct S;\n#[cfg(not(unix))]\nimpl S { fn f() { compile_error!(\"no\"); } }",
    0,
    0
)]
fn the_source_reader_tells_the_two_phones_apart(
    #[case] source: &str,
    #[case] on_ios: usize,
    #[case] on_android: usize,
) {
    assert_eq!(
        (IOS.refusals(source).len(), ANDROID.refusals(source).len()),
        (on_ios, on_android)
    );
}
