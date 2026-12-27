//! The sandbox against hostile modules, written in the WebAssembly text
//! format, and against the real merge module of `plugins/merge`.
//!
//! The merge tests need `plugins/merge/module.wasm`, built by
//! `python tools/build_modules.py`. Without it they are skipped, unless
//! `FYP_REQUIRE_MODULES` is set (CI), which makes its absence a failure.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use fyp_core::document::Document;
use fyp_core::object::ObjRef;
use fyp_core::ops;
use fyp_host::{
    discover, Host, HostError, HostLimits, LoadedModule, ParamValue, RunOutput, SignatureProblem,
};
use fyp_plugin_api::exchange::Response;
use fyp_plugin_api::Manifest;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> Vec<u8> {
    let path = root().join("tests/fixtures").join(name);
    std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The modules written here are not signed: a host in developer mode.
fn developer_host() -> Host {
    Host::new().unwrap().accept_unsigned()
}

const DOCUMENTS: &str = r#"{ kind = "read_document" }, { kind = "write_document" }"#;

fn limits(timeout_ms: u64, memory_mib: u64, max_output_mib: u64) -> String {
    format!(
        "timeout_ms = {timeout_ms}\nmemory_mib = {memory_mib}\nmax_output_mib = {max_output_mib}"
    )
}

/// A test module's manifest: one action `run` taking any number of
/// documents, with the permissions, limits and parameter tables given.
fn manifest(permissions: &str, limits: &str, params: &str) -> Manifest {
    let text = format!(
        r#"
id = "org.example.hostile"
name = "Hostile"
version = "0.0.1"
api_version = "{api}"
license = "AGPL-3.0-or-later"
source = ""
runtime = "wasm"
permissions = [{permissions}]

[limits]
{limits}

[[actions]]
id = "run"
label = "Run"
category = "process"
min_inputs = 0
{params}
"#,
        api = fyp_plugin_api::API_VERSION
    );
    Manifest::from_toml(&text).unwrap()
}

fn default_manifest() -> Manifest {
    manifest(DOCUMENTS, &limits(10_000, 16, 4), "")
}

fn load(manifest: Manifest, wat: &str) -> Result<LoadedModule, HostError> {
    let wasm = wat::parse_str(wat).unwrap_or_else(|e| panic!("{e}\n{wat}"));
    developer_host().load_bytes(manifest, &wasm)
}

fn run(module: &LoadedModule, documents: &[&[u8]]) -> Result<RunOutput, HostError> {
    module.run("run", &BTreeMap::new(), documents)
}

const FD_WRITE: &str = r#"(import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))"#;
const PROC_EXIT: &str =
    r#"(import "wasi_snapshot_preview1" "proc_exit" (func $proc_exit (param i32)))"#;

/// A module whose `_start` writes `bytes` on its standard output at once.
fn writing(bytes: &[u8]) -> String {
    let escaped: String = bytes.iter().map(|b| format!("\\{b:02x}")).collect();
    format!(
        r#"(module
  {FD_WRITE}
  (memory (export "memory") {pages})
  (data (i32.const 16) "{escaped}")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const {len}))
    (drop (call $fd_write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#,
        pages = (bytes.len() + 16) / 65536 + 1,
        len = bytes.len()
    )
}

/// A module answering with `document`.
fn returning(document: &[u8]) -> String {
    writing(&Response::Document(document.to_vec()).encode().unwrap())
}

/// One-section PDF where `objects[i]` is object `i + 1` (as in the core's
/// tests).
fn build(objects: &[&str]) -> Vec<u8> {
    let mut out = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (i, body) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{body}\nendobj\n", i + 1).as_bytes());
    }
    let startxref = out.len();
    let size = offsets.len() + 1;
    out.extend_from_slice(format!("xref\n0 {size}\n0000000000 65535 f \n").as_bytes());
    for offset in &offsets {
        out.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{startxref}\n%%EOF\n")
            .as_bytes(),
    );
    out
}

// ---------------------------------------------------------------------------
// Time, memory, output
// ---------------------------------------------------------------------------

#[test]
fn a_module_past_its_time_limit_is_stopped() {
    let spinning = [
        // A plain endless loop.
        r#"(module (memory (export "memory") 1)
             (func (export "_start") (loop $spin (br $spin))))"#,
        // The same loop in the start section, run while instantiating.
        r#"(module (memory (export "memory") 1)
             (func $spin (loop $again (br $again)))
             (start $spin)
             (func (export "_start")))"#,
        // An endless stream of host calls.
        r#"(module
             (import "wasi_snapshot_preview1" "sched_yield" (func $yield (result i32)))
             (memory (export "memory") 1)
             (func (export "_start") (loop $spin (drop (call $yield)) (br $spin))))"#,
    ];
    for wat in spinning {
        let module = load(manifest(DOCUMENTS, &limits(300, 16, 4), ""), wat).unwrap();
        let started = Instant::now();
        let err = run(&module, &[]).unwrap_err();
        assert!(
            matches!(err, HostError::Timeout { limit_ms: 300, .. }),
            "{err}\n{wat}"
        );
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "stopped after {:?}",
            started.elapsed()
        );
    }
}

#[test]
fn a_module_past_its_memory_limit_is_stopped() {
    let growing = [
        // Grows page by page until refused.
        r#"(module (memory (export "memory") 1)
             (func (export "_start")
               (loop $grow (br_if $grow (i32.ne (memory.grow (i32.const 1)) (i32.const -1))))))"#,
        // Asks for more than the limit from the start.
        r#"(module (memory (export "memory") 100) (func (export "_start")))"#,
    ];
    for wat in growing {
        let module = load(manifest(DOCUMENTS, &limits(10_000, 2, 4), ""), wat).unwrap();
        let err = run(&module, &[]).unwrap_err();
        assert!(
            matches!(err, HostError::MemoryExceeded { limit_mib: 2, .. }),
            "{err}\n{wat}"
        );
    }
}

#[test]
fn a_module_writing_past_its_output_limit_is_stopped() {
    let wat = format!(
        r#"(module
  {FD_WRITE}
  (memory (export "memory") 2)
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const 65536))
    (loop $write
      (drop (call $fd_write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))
      (br $write))))"#
    );
    let module = load(manifest(DOCUMENTS, &limits(10_000, 16, 1), ""), &wat).unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(err, HostError::OutputTooLarge { limit_mib: 1, .. }),
        "{err}"
    );
}

// ---------------------------------------------------------------------------
// What all the runs of a host share
// ---------------------------------------------------------------------------

fn host_with(change: impl FnOnce(&mut HostLimits)) -> Host {
    let mut limits = HostLimits::default();
    change(&mut limits);
    Host::with_limits(limits).unwrap().accept_unsigned()
}

const IDLE: &str = r#"(module (memory (export "memory") 1) (func (export "_start")))"#;

#[test]
fn limits_above_the_host_ceilings_are_refused_at_load() {
    let idle = wat::parse_str(IDLE).unwrap();
    // The largest time limit TOML can spell: 292 million years.
    let endless = manifest(
        DOCUMENTS,
        &limits(u64::try_from(i64::MAX).unwrap(), 16, 4),
        "",
    );
    assert!(matches!(
        developer_host().load_bytes(endless, &idle),
        Err(HostError::LimitAboveCeiling {
            limit: "timeout_ms",
            ..
        })
    ));
    let host = host_with(|l| {
        l.memory_budget_mib = 64;
        l.max_output_mib = 8;
    });
    // More memory than the whole budget could never be given.
    assert!(matches!(
        host.load_bytes(manifest(DOCUMENTS, &limits(1000, 65, 4), ""), &idle),
        Err(HostError::LimitAboveCeiling {
            limit: "memory_mib",
            ceiling: 64,
            ..
        })
    ));
    assert!(matches!(
        host.load_bytes(manifest(DOCUMENTS, &limits(1000, 16, 9), ""), &idle),
        Err(HostError::LimitAboveCeiling {
            limit: "max_output_mib",
            ..
        })
    ));
    assert!(host
        .load_bytes(manifest(DOCUMENTS, &limits(1000, 64, 8), ""), &idle)
        .is_ok());
    // The merge module's own limits fit the default ceilings.
    let merge =
        Manifest::from_toml(&std::fs::read_to_string(root_path_of_merge_manifest()).unwrap())
            .unwrap();
    assert!(developer_host().load_bytes(merge, &idle).is_ok());
}

// The budget shared by two modules running at once is tested in
// `src/sandbox.rs`, where the test can wait on the budget itself instead
// of on a delay.

#[test]
fn the_answer_counts_in_the_memory_budget() {
    let host = host_with(|l| {
        l.memory_budget_mib = 8;
        l.max_concurrent_runs = 1;
    });
    // 5 MiB of memory, written out almost whole: about 10 MiB for one run,
    // each part within the module's own limits.
    let wat = format!(
        r#"(module {FD_WRITE} (memory (export "memory") 80)
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const 5000000))
    (drop (call $fd_write (i32.const 1) (i32.const 0) (i32.const 1) (i32.const 8)))))"#
    );
    let module = host
        .load_bytes(
            manifest(DOCUMENTS, &limits(10_000, 8, 8), ""),
            &wat::parse_str(wat).unwrap(),
        )
        .unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(err, HostError::HostMemoryExhausted { budget_mib: 8, .. }),
        "{err}"
    );
}

#[test]
fn revalidation_takes_its_share_of_the_budget_before_it_starts() {
    // A valid one-page document of about 1 MiB: the answer (1 MiB) and
    // its re-validation (6 MiB) do not fit a budget of 4 MiB.
    let pdf = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>",
        &format!("({})", "A".repeat(1 << 20)),
    ]);
    let wat = returning(&pdf);
    let tight = host_with(|l| {
        l.memory_budget_mib = 4;
        l.max_concurrent_runs = 1;
    });
    let module = tight
        .load_bytes(
            manifest(DOCUMENTS, &limits(10_000, 4, 4), ""),
            &wat::parse_str(&wat).unwrap(),
        )
        .unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(err, HostError::HostMemoryExhausted { budget_mib: 4, .. }),
        "{err}"
    );
    // With room for it, the same answer is accepted.
    let roomy = host_with(|l| l.memory_budget_mib = 16);
    let module = roomy
        .load_bytes(
            manifest(DOCUMENTS, &limits(10_000, 4, 4), ""),
            &wat::parse_str(&wat).unwrap(),
        )
        .unwrap();
    assert!(run(&module, &[]).is_ok());
}

#[test]
fn runs_past_the_concurrency_limit_wait_their_turn() {
    let host = host_with(|l| l.max_concurrent_runs = 1);
    let module = host
        .load_bytes(
            manifest(DOCUMENTS, &limits(400, 16, 4), ""),
            &wat::parse_str(
                r#"(module (memory (export "memory") 1) (func (export "_start") (loop $spin (br $spin))))"#,
            )
            .unwrap(),
        )
        .unwrap();
    let started = Instant::now();
    let results: Vec<(Result<RunOutput, HostError>, Duration)> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..2)
            .map(|_| s.spawn(|| (run(&module, &[]), started.elapsed())))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    // Each had its whole time limit, one after the other: the time limit
    // starts when a run starts, not when it is asked for.
    for (result, _) in &results {
        assert!(
            matches!(result, Err(HostError::Timeout { limit_ms: 400, .. })),
            "{result:?}"
        );
    }
    let last = results.iter().map(|(_, t)| *t).max().unwrap();
    assert!(last >= Duration::from_millis(790), "{last:?}");
}

// ---------------------------------------------------------------------------
// Capabilities
// ---------------------------------------------------------------------------

#[test]
fn a_module_calling_an_undeclared_capability_is_stopped() {
    let attempts = [
        (
            "wasi_snapshot_preview1",
            "path_open",
            "(param i32 i32 i32 i32 i32 i64 i64 i32 i32) (result i32)",
            "(drop (call $f (i32.const 3) (i32.const 0) (i32.const 0) (i32.const 0) (i32.const 0) (i64.const 0) (i64.const 0) (i32.const 0) (i32.const 0)))",
        ),
        (
            "wasi_snapshot_preview1",
            "sock_accept",
            "(param i32 i32 i32) (result i32)",
            "(drop (call $f (i32.const 3) (i32.const 0) (i32.const 0)))",
        ),
        (
            "wasi_snapshot_preview1",
            "clock_time_get",
            "(param i32 i64 i32) (result i32)",
            "(drop (call $f (i32.const 0) (i64.const 1) (i32.const 0)))",
        ),
        (
            "wasi_snapshot_preview1",
            "poll_oneoff",
            "(param i32 i32 i32 i32) (result i32)",
            "(drop (call $f (i32.const 0) (i32.const 64) (i32.const 1) (i32.const 128)))",
        ),
        ("env", "system", "(param i32) (result i32)", "(drop (call $f (i32.const 0)))"),
    ];
    for (namespace, function, signature, call) in attempts {
        let wat = format!(
            r#"(module
  (import "{namespace}" "{function}" (func $f {signature}))
  (memory (export "memory") 1)
  (func (export "_start") {call}))"#
        );
        // Loading succeeds: an import alone is harmless, calling it is not.
        let module = load(default_manifest(), &wat).unwrap();
        let err = run(&module, &[]).unwrap_err();
        let expected = format!("{namespace}::{function}");
        assert!(
            matches!(&err, HostError::CapabilityDenied { import, .. } if *import == expected),
            "{expected}: {err}"
        );
    }
}

#[test]
fn provided_wasi_functions_give_nothing_away() {
    // No preopened directory: fd_prestat_get on the first candidate (3)
    // answers EBADF (8), which the module turns into its exit code.
    let prestat = format!(
        r#"(module
  (import "wasi_snapshot_preview1" "fd_prestat_get" (func $prestat (param i32 i32) (result i32)))
  {PROC_EXIT}
  (memory (export "memory") 1)
  (func (export "_start") (call $proc_exit (call $prestat (i32.const 3) (i32.const 0)))))"#
    );
    let module = load(default_manifest(), &prestat).unwrap();
    assert!(matches!(
        run(&module, &[]),
        Err(HostError::Exited { code: 8, .. })
    ));

    // Empty environment and arguments: the sizes written over 7 and 7 are
    // zero, the exit code is 100 + their sum.
    let environment = format!(
        r#"(module
  (import "wasi_snapshot_preview1" "environ_sizes_get" (func $env (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "args_sizes_get" (func $args (param i32 i32) (result i32)))
  {PROC_EXIT}
  (memory (export "memory") 1)
  (data (i32.const 0) "\07\00\00\00\07\00\00\00\07\00\00\00\07\00\00\00")
  (func (export "_start")
    (drop (call $env (i32.const 0) (i32.const 4)))
    (drop (call $args (i32.const 8) (i32.const 12)))
    (call $proc_exit
      (i32.add (i32.const 100)
        (i32.add (i32.add (i32.load (i32.const 0)) (i32.load (i32.const 4)))
                 (i32.add (i32.load (i32.const 8)) (i32.load (i32.const 12))))))))"#
    );
    let module = load(default_manifest(), &environment).unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(matches!(err, HostError::Exited { code: 100, .. }), "{err}");

    // Writing to a descriptor other than 1 and 2 is EBADF.
    let other_fd = format!(
        r#"(module
  {FD_WRITE}
  {PROC_EXIT}
  (memory (export "memory") 1)
  (func (export "_start") (call $proc_exit (call $fd_write (i32.const 3) (i32.const 0) (i32.const 0) (i32.const 8)))))"#
    );
    let module = load(default_manifest(), &other_fd).unwrap();
    assert!(matches!(
        run(&module, &[]),
        Err(HostError::Exited { code: 8, .. })
    ));
}

#[test]
fn bad_pointers_are_errors_for_the_module_not_crashes_of_the_host() {
    // An iovec array past the end of memory: EFAULT (21).
    let iovecs = format!(
        r#"(module
  {FD_WRITE}
  {PROC_EXIT}
  (memory (export "memory") 1)
  (func (export "_start")
    (call $proc_exit (call $fd_write (i32.const 1) (i32.const -16) (i32.const 1) (i32.const 8)))))"#
    );
    // A read buffer of 100 bytes starting 6 bytes before the end of memory.
    let buffer = r#"(module
  (import "wasi_snapshot_preview1" "fd_read" (func $fd_read (param i32 i32 i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $proc_exit (param i32)))
  (memory (export "memory") 1)
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 65530))
    (i32.store (i32.const 4) (i32.const 100))
    (call $proc_exit (call $fd_read (i32.const 0) (i32.const 0) (i32.const 1) (i32.const 8)))))"#;
    // random_get over a range that wraps around the address space.
    let random = r#"(module
  (import "wasi_snapshot_preview1" "random_get" (func $random (param i32 i32) (result i32)))
  (import "wasi_snapshot_preview1" "proc_exit" (func $proc_exit (param i32)))
  (memory (export "memory") 1)
  (func (export "_start") (call $proc_exit (call $random (i32.const -1) (i32.const -1)))))"#;
    for wat in [iovecs.as_str(), buffer, random] {
        let module = load(default_manifest(), wat).unwrap();
        let err = run(&module, &[b"%PDF"]).unwrap_err();
        assert!(
            matches!(err, HostError::Exited { code: 21, .. }),
            "{err}\n{wat}"
        );
    }
}

/// Characters that act on a terminal or on the direction of text instead
/// of being shown.
fn hidden(c: char) -> bool {
    c.is_control() && c != '\n' && c != '\t'
        || matches!(c, '\u{200e}' | '\u{200f}' | '\u{061c}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

#[test]
fn text_from_a_module_is_bounded_and_inert() {
    // Clears the screen, retitles the terminal, reverses what follows.
    let escapes = "\u{1b}[2J\u{1b}]0;owned\u{7}\r\u{202e}fdp.exe";
    let long = format!("{escapes}{}", "A".repeat(1 << 20));

    // An error answer: the message a UI shows.
    let module = load(
        default_manifest(),
        &writing(&Response::Error(long.clone()).encode().unwrap()),
    )
    .unwrap();
    let err = run(&module, &[]).unwrap_err();
    let HostError::ModuleFailed { message, .. } = &err else {
        panic!("{err}")
    };
    assert!(message.len() <= 8 << 10, "{} bytes kept", message.len());
    assert!(!message.chars().any(hidden), "{message:?}");
    assert!(!err.to_string().chars().any(hidden));

    // Standard error, kept as diagnostics.
    let wat = format!(
        r#"(module
  {FD_WRITE}
  (memory (export "memory") 1)
  (data (i32.const 16) "{}")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const {}))
    (drop (call $fd_write (i32.const 2) (i32.const 0) (i32.const 1) (i32.const 8)))
    unreachable))"#,
        escapes
            .bytes()
            .map(|b| format!("\\{b:02x}"))
            .collect::<String>(),
        escapes.len()
    );
    let err = run(&load(default_manifest(), &wat).unwrap(), &[]).unwrap_err();
    let HostError::Trapped { diagnostics, .. } = &err else {
        panic!("{err}")
    };
    assert!(diagnostics.contains("fdp.exe"), "{diagnostics:?}");
    assert!(!diagnostics.chars().any(hidden), "{diagnostics:?}");
    assert!(!err.to_string().chars().any(hidden));

    // The name of an import the host denies.
    let wat = r#"(module (import "env" "\1b[2Jsystem" (func $f))
      (memory (export "memory") 1) (func (export "_start") (call $f)))"#;
    let err = run(&load(default_manifest(), wat).unwrap(), &[]).unwrap_err();
    let HostError::CapabilityDenied { import, .. } = &err else {
        panic!("{err}")
    };
    assert!(!import.chars().any(hidden), "{import:?}");

    // A manifest whose identity would carry the same: refused at load.
    let idle = r#"(module (memory (export "memory") 1) (func (export "_start")))"#;
    for field in ["id", "name", "version", "action", "label"] {
        let mut m = default_manifest();
        let evil = format!("org.example{escapes}");
        match field {
            "id" => m.id = evil,
            "name" => m.name = evil,
            "version" => m.version = evil,
            "action" => m.actions[0].id = evil,
            _ => m.actions[0].label = evil,
        }
        assert!(
            matches!(load(m, idle), Err(HostError::Manifest { .. })),
            "{field}"
        );
    }
}

#[test]
fn tables_past_the_host_ceiling_are_refused() {
    // One table of two million elements (the host allows 1 << 20).
    let wat =
        r#"(module (table 2000000 funcref) (memory (export "memory") 1) (func (export "_start")))"#;
    let module = load(default_manifest(), wat).unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(
            err,
            HostError::MemoryExceeded { .. } | HostError::Trapped { .. }
        ),
        "{err}"
    );
    // Nine tables (the host allows 8): refused at load.
    let wat = r#"(module (table 1 funcref) (table 1 funcref) (table 1 funcref) (table 1 funcref)
        (table 1 funcref) (table 1 funcref) (table 1 funcref) (table 1 funcref) (table 1 funcref)
        (memory (export "memory") 1) (func (export "_start")))"#;
    let err = load(default_manifest(), wat).unwrap_err();
    assert!(
        matches!(
            err,
            HostError::ModuleTooComplex {
                limit: "number of tables",
                value: 9,
                ceiling: 8,
                ..
            }
        ),
        "{err}"
    );
}

#[test]
fn permissions_are_checked_by_the_host() {
    let idle = r#"(module (memory (export "memory") 1) (func (export "_start")))"#;
    // A permission this host cannot grant: refused at load.
    let network = manifest(
        r#"{ kind = "read_document" }, { kind = "network", hosts = ["api.example.org"] }"#,
        &limits(1000, 16, 4),
        "",
    );
    assert!(matches!(
        load(network, idle),
        Err(HostError::PermissionUnavailable { .. })
    ));
    // Documents to a module that does not declare read_document.
    let module = load(
        manifest(r#"{ kind = "write_document" }"#, &limits(1000, 16, 4), ""),
        idle,
    )
    .unwrap();
    let err = run(&module, &[b"%PDF-1.7"]).unwrap_err();
    assert!(
        matches!(&err, HostError::PermissionNotDeclared { permission, .. } if permission == "read_document"),
        "{err}"
    );
    // A document from a module that does not declare write_document.
    let pdf = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] >>",
    ]);
    let module = load(
        manifest(r#"{ kind = "read_document" }"#, &limits(1000, 16, 4), ""),
        &returning(&pdf),
    )
    .unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(&err, HostError::PermissionNotDeclared { permission, .. } if permission == "write_document"),
        "{err}"
    );
}

#[test]
fn parameters_are_checked_before_the_module_starts() {
    let params = r#"
[[actions.params]]
id = "every"
kind = "integer"
required = true
min = 1
max = 100

[[actions.params]]
id = "title"
kind = "text"
"#;
    // The module traps as soon as it runs: any error but a trap proves the
    // host stopped the run before.
    let module = load(
        manifest(DOCUMENTS, &limits(1000, 16, 4), params),
        r#"(module (memory (export "memory") 1) (func (export "_start") unreachable))"#,
    )
    .unwrap();
    let given = |pairs: &[(&str, ParamValue)]| -> BTreeMap<String, ParamValue> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    };
    for (params, why) in [
        (given(&[]), "missing"),
        (given(&[("every", ParamValue::Integer(0))]), "below min"),
        (given(&[("every", ParamValue::Integer(101))]), "above max"),
        (
            given(&[("every", ParamValue::Text("3".into()))]),
            "wrong kind",
        ),
        (
            given(&[
                ("every", ParamValue::Integer(3)),
                ("other", ParamValue::Boolean(true)),
            ]),
            "unknown",
        ),
    ] {
        let err = module.run("run", &params, &[]).unwrap_err();
        assert!(
            matches!(err, HostError::BadParameter { .. }),
            "{why}: {err}"
        );
    }
    let accepted = given(&[
        ("every", ParamValue::Integer(3)),
        ("title", ParamValue::Text("x".into())),
    ]);
    let err = module.run("run", &accepted, &[]).unwrap_err();
    assert!(matches!(err, HostError::Trapped { .. }), "{err}");
    assert!(matches!(
        module.run("nothing", &BTreeMap::new(), &[]),
        Err(HostError::UnknownAction { .. })
    ));
}

#[test]
fn malformed_modules_are_refused_at_load() {
    let refused = [
        ("no _start", r#"(module (memory (export "memory") 1))"#.to_string()),
        ("no memory", r#"(module (func (export "_start")))"#.to_string()),
        (
            "shared memory",
            r#"(module (memory (export "memory") 1 1 shared) (func (export "_start")))"#
                .to_string(),
        ),
        (
            "imported memory",
            r#"(module (import "env" "memory" (memory 1)) (export "memory" (memory 0)) (func (export "_start")))"#
                .to_string(),
        ),
        (
            "WASI function with a wrong signature",
            r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32)))
                 (memory (export "memory") 1) (func (export "_start")))"#
                .to_string(),
        ),
    ];
    for (why, wat) in refused {
        let wasm = match wat::parse_str(&wat) {
            Ok(wasm) => wasm,
            // The text parser may refuse what the runtime would: fine.
            Err(_) => continue,
        };
        let err = developer_host()
            .load_bytes(default_manifest(), &wasm)
            .unwrap_err();
        assert!(matches!(err, HostError::BadModule { .. }), "{why}: {err}");
    }
    let err = developer_host()
        .load_bytes(default_manifest(), b"%PDF-1.7 is not WebAssembly")
        .unwrap_err();
    assert!(matches!(err, HostError::BadModule { .. }), "{err}");
}

/// A module around `body`: the memory and `_start` every module exports,
/// then the declarations and code that use one proposal.
fn module_with(body: &str) -> String {
    format!(r#"(module (memory (export "memory") 1) {body})"#)
}

/// Every WebAssembly proposal the sandbox does not use is turned off by
/// name in `Host::with_limits` (ADR 0003): a module that uses one is
/// refused when it is compiled, before it runs. Each case uses one
/// proposal, and the control module, which uses none, loads.
#[test]
fn modules_using_a_disabled_proposal_are_refused_at_load() {
    let start = r#"(func (export "_start"))"#;
    let refused: [(&str, String); 22] = [
        (
            "gc: rec group",
            module_with(&format!("(rec (type (func))) {start}")),
        ),
        (
            "gc: struct type",
            module_with(&format!("(type (struct (field i32))) {start}")),
        ),
        (
            "gc: open subtype",
            module_with(&format!("(type (sub (func))) {start}")),
        ),
        (
            "gc: ref.i31",
            module_with(r#"(func (export "_start") (drop (ref.i31 (i32.const 1))))"#),
        ),
        (
            "gc: i31.get_s",
            module_with(r#"(func (export "_start") (drop (i31.get_s (ref.i31 (i32.const 1)))))"#),
        ),
        (
            "gc: ref.eq",
            module_with(
                r#"(func (export "_start")
                     (drop (ref.eq (ref.null eq) (ref.null eq))))"#,
            ),
        ),
        (
            "gc types: externref",
            module_with(&format!("(table 1 externref) {start}")),
        ),
        ("exceptions: tag", module_with(&format!("(tag $e) {start}"))),
        (
            "exceptions: try_table",
            module_with(
                r#"(tag $e) (func (export "_start")
                     (block $out (try_table (catch $e $out) (throw $e))))"#,
            ),
        ),
        (
            "legacy exceptions: try",
            module_with(r#"(tag $e) (func (export "_start") try throw $e catch $e end)"#),
        ),
        (
            "function references: typed reference",
            module_with(&format!(
                "(type $t (func)) (func (local (ref null $t))) {start}"
            )),
        ),
        (
            "function references: call_ref",
            module_with(
                r#"(type $t (func)) (elem declare func $f) (func $f)
                   (func (export "_start") (call_ref $t (ref.func $f)))"#,
            ),
        ),
        (
            "tail calls: return_call",
            module_with(r#"(func $f) (func (export "_start") (return_call $f))"#),
        ),
        (
            "extended constants",
            module_with(&format!(
                "(global i32 (i32.add (i32.const 1) (i32.const 2))) {start}"
            )),
        ),
        (
            "multiple memories",
            module_with(&format!("(memory 1) {start}")),
        ),
        (
            "64-bit memory",
            format!(r#"(module (memory (export "memory") i64 1) {start})"#),
        ),
        (
            "threads: atomic instruction",
            module_with(r#"(func (export "_start") (drop (i32.atomic.load (i32.const 0))))"#),
        ),
        (
            "threads: atomic.fence",
            module_with(r#"(func (export "_start") atomic.fence)"#),
        ),
        (
            "custom page sizes",
            format!(r#"(module (memory (export "memory") 1 (pagesize 1)) {start})"#),
        ),
        (
            "wide arithmetic",
            module_with(
                r#"(func (export "_start")
                     (drop (drop (i64.add128 (i64.const 1) (i64.const 2)
                                             (i64.const 3) (i64.const 4)))))"#,
            ),
        ),
        (
            "stack switching: continuation type",
            module_with(&format!("(type $f (func)) (type $c (cont $f)) {start}")),
        ),
        ("component model", "(component)".to_string()),
    ];
    for (why, wat) in refused {
        let wasm = wat::parse_str(&wat).unwrap_or_else(|e| panic!("{why}: {e}\n{wat}"));
        let err = developer_host()
            .load_bytes(default_manifest(), &wasm)
            .map(|_| ())
            .unwrap_err();
        assert!(matches!(err, HostError::BadModule { .. }), "{why}: {err}");
    }
    let control = module_with(start);
    assert!(load(default_manifest(), &control).is_ok());
}

/// Known gap: `(sub final (func))` with no supertype is the plain
/// function type, and the text format writes both as `0x60`. Its explicit
/// binary form, `0x4F 0x00 0x60`, belongs to the GC proposal, yet the
/// validator of Wasmtime 48 accepts it with GC turned off. Nothing comes
/// of it: the type is final, has no supertype, and means exactly `0x60`
/// (what RUSTSEC-2026-0570 needed was a type left open, `sub` without
/// `final`, refused above). This test says so, and fails the day Wasmtime
/// refuses it too.
#[test]
fn known_gap_an_explicit_final_subtype_without_supertype_loads() {
    let plain = wat::parse_str(module_with(
        r#"(type (func)) (func (export "_start") (type 0))"#,
    ))
    .unwrap();
    let type_section: &[u8] = &[0x01, 0x04, 0x01, 0x60, 0x00, 0x00];
    let at = plain
        .windows(type_section.len())
        .position(|w| w == type_section)
        .unwrap();
    let mut explicit = plain[..at].to_vec();
    explicit.extend_from_slice(&[0x01, 0x06, 0x01, 0x4F, 0x00, 0x60, 0x00, 0x00]);
    explicit.extend_from_slice(&plain[at + type_section.len()..]);
    let host = developer_host();
    assert!(host.load_bytes(default_manifest(), &plain).is_ok());
    assert!(host.load_bytes(default_manifest(), &explicit).is_ok());
}

/// What the sandbox allows still loads: WebAssembly 2.0, which `rustc`
/// emits for `wasm32-wasip1` (bulk memory, reference types, sign
/// extension, saturating conversions, multi-value), SIMD and relaxed
/// SIMD.
#[test]
fn modules_using_an_allowed_proposal_still_load() {
    for (why, body) in [
        (
            "mutable global",
            r#"(global (mut i32) (i32.const 0)) (func (export "_start"))"#,
        ),
        (
            "bulk memory",
            r#"(func (export "_start") (memory.copy (i32.const 0) (i32.const 8) (i32.const 8)))"#,
        ),
        (
            "reference types",
            r#"(table 2 funcref) (elem declare func $f) (func $f)
               (func (export "_start") (table.set (i32.const 0) (ref.func $f)))"#,
        ),
        (
            "sign extension",
            r#"(func (export "_start") (drop (i32.extend8_s (i32.const 255))))"#,
        ),
        (
            "saturating conversion",
            r#"(func (export "_start") (drop (i32.trunc_sat_f32_s (f32.const 1e10))))"#,
        ),
        (
            "multi-value",
            r#"(func $two (result i32 i32) (i32.const 1) (i32.const 2))
               (func (export "_start") (drop (drop (call $two))))"#,
        ),
        (
            "SIMD",
            r#"(func (export "_start") (drop (i32x4.add (v128.const i32x4 1 2 3 4) (v128.const i32x4 1 2 3 4))))"#,
        ),
        (
            "relaxed SIMD",
            r#"(func (export "_start") (drop (f32x4.relaxed_madd (v128.const f32x4 1 2 3 4)
                 (v128.const f32x4 1 2 3 4) (v128.const f32x4 1 2 3 4))))"#,
        ),
    ] {
        let module =
            load(default_manifest(), &module_with(body)).unwrap_or_else(|e| panic!("{why}: {e}"));
        let err = run(&module, &[]).unwrap_err();
        // The module ran to its end without answering: it was compiled
        // and executed.
        assert!(
            matches!(&err, HostError::BadResponse { message, .. }
                if message == "ended without writing an answer"),
            "{why}: {err}"
        );
    }
}

// ---------------------------------------------------------------------------
// Re-validation
// ---------------------------------------------------------------------------

#[test]
fn a_corrupt_document_is_rejected_at_revalidation() {
    for corrupt in [
        b"this is not a PDF".to_vec(),
        // A catalog without a page tree.
        b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n"
            .to_vec(),
        // A page tree without a page.
        build(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [] /Count 0 >>",
        ]),
    ] {
        let module = load(default_manifest(), &returning(&corrupt)).unwrap();
        let err = run(&module, &[]).unwrap_err();
        assert!(matches!(err, HostError::Rejected { .. }), "{err}");
    }
}

#[test]
fn revalidating_the_deepest_document_fits_the_smallest_caller_stack() {
    // `run` re-validates on the caller's thread. A Windows main thread has
    // 1 MiB of stack; a stack overflow aborts the process. The core
    // parses and writes nesting up to parser::MAX_DEPTH (256).
    let depth = fyp_core::parser::MAX_DEPTH;
    let nested = format!("{}{}", "[".repeat(depth - 2), "]".repeat(depth - 2));
    let pdf = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        &format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Deep {nested} >>"),
    ]);
    let out = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || fyp_host::revalidate(&pdf).map(|(doc, _)| doc.len()))
        .unwrap()
        .join()
        .unwrap();
    assert!(out.is_ok(), "{out:?}");
}

#[test]
fn an_unreadable_object_never_reaches_the_caller() {
    // Object 4 is listed in a sound table but does not parse; the page
    // refers to it.
    let injected = build(&[
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 10 10] /Annots [4 0 R] >>",
        "<< /Subtype /Link /Oops (never closed",
    ]);
    let module = load(default_manifest(), &returning(&injected)).unwrap();
    let out = run(&module, &[]).unwrap();
    assert_ne!(out.document, injected);
    let doc = Document::open(&out.document).unwrap();
    assert_eq!(doc.reconstructed(), None);
    assert_eq!(doc.page_count(), Ok(1));
    assert_eq!(doc.get(ObjRef { num: 4, gen: 0 }), Ok(None));

    // A document without `startxref` is reconstructed by scanning, then
    // rewritten: accepted, and the repair is reported. (A wrong
    // `startxref` would not do: the core finds a table next to it.)
    let mut broken = injected.clone();
    let at = broken.windows(9).rposition(|w| w == b"startxref").unwrap();
    broken.truncate(at);
    broken.extend_from_slice(b"%%EOF\n");
    let module = load(default_manifest(), &returning(&broken)).unwrap();
    let out = run(&module, &[]).unwrap();
    assert!(out.reconstructed.is_some());
    let doc = Document::open(&out.document).unwrap();
    assert_eq!(doc.reconstructed(), None);
    assert_eq!(doc.page_count(), Ok(1));
}

#[test]
fn module_errors_and_missing_answers_are_reported() {
    let failing = writing(
        &Response::Error("pas de page à fusionner".into())
            .encode()
            .unwrap(),
    );
    let module = load(default_manifest(), &failing).unwrap();
    assert!(matches!(
        run(&module, &[]),
        Err(HostError::ModuleFailed { message, .. }) if message == "pas de page à fusionner"
    ));
    let silent = r#"(module (memory (export "memory") 1) (func (export "_start")))"#;
    let module = load(default_manifest(), silent).unwrap();
    assert!(matches!(
        run(&module, &[]),
        Err(HostError::BadResponse { .. })
    ));
    let garbage = writing(b"hello");
    let module = load(default_manifest(), &garbage).unwrap();
    assert!(matches!(
        run(&module, &[]),
        Err(HostError::BadResponse { .. })
    ));
    // A panic in Rust is an `unreachable` trap after a message on stderr.
    let panicking = r#"(module
  (import "wasi_snapshot_preview1" "fd_write" (func $fd_write (param i32 i32 i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 16) "panicked at src/main.rs")
  (func (export "_start")
    (i32.store (i32.const 0) (i32.const 16))
    (i32.store (i32.const 4) (i32.const 23))
    (drop (call $fd_write (i32.const 2) (i32.const 0) (i32.const 1) (i32.const 8)))
    unreachable))"#;
    let module = load(default_manifest(), panicking).unwrap();
    let err = run(&module, &[]).unwrap_err();
    assert!(
        matches!(&err, HostError::Trapped { diagnostics, .. } if diagnostics == "panicked at src/main.rs"),
        "{err}"
    );
}

// ---------------------------------------------------------------------------
// Discovery and provenance
// ---------------------------------------------------------------------------

/// An empty directory of its own under the system's temporary directory.
fn scratch_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fyp-host-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// `root/<name>/` holding `manifest` and a module answering `message` as
/// its error.
fn install(root: &Path, name: &str, manifest: &str, message: &str) {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.toml"), manifest).unwrap();
    let wat = writing(&Response::Error(message.into()).encode().unwrap());
    std::fs::write(
        dir.join(fyp_host::MODULE_FILE),
        wat::parse_str(wat).unwrap(),
    )
    .unwrap();
}

/// Writes the code of `tests/fixtures/signed-modules/`, whose README says
/// how to sign it again: a change here voids the signatures.
#[test]
#[ignore = "writes fixtures"]
fn write_signed_module_fixtures() {
    let fixtures = root().join("tests/fixtures/signed-modules");
    for (name, message) in [("merge", "signed fixture"), ("second", "second fixture")] {
        let path = fixtures.join(name).join("manifest.toml");
        let manifest = std::fs::read_to_string(path).unwrap();
        install(&fixtures, name, &manifest, message);
    }
}

#[test]
fn an_impostor_of_a_repository_module_is_refused() {
    // A module reusing the merge module's identifier and manifest: only its
    // code differs, and nobody signed it.
    let root = scratch_dir("impostor");
    let merge_manifest = std::fs::read_to_string(root_path_of_merge_manifest()).unwrap();
    install(&root, "impostor", &merge_manifest, "impostor answering");
    let load = |host: Host| {
        let (found, errors) = discover(&root);
        assert!(errors.is_empty(), "{errors:?}");
        let [impostor] = found.as_slice() else {
            panic!("{found:?}")
        };
        assert_eq!(impostor.manifest.id, "org.fouryoupdf.merge");
        host.load(impostor)
    };
    let missing = |result: Result<LoadedModule, HostError>| {
        assert!(
            matches!(&result, Err(HostError::Unsigned { module, problem: SignatureProblem::Missing })
                if module == "org.fouryoupdf.merge"),
            "{result:?}"
        );
    };
    missing(load(Host::new().unwrap()));
    missing(load(Host::with_limits(HostLimits::default()).unwrap()));
    // Code that comes without files has no signature to check.
    let wasm = std::fs::read(root.join("impostor").join(fyp_host::MODULE_FILE)).unwrap();
    let manifest = Manifest::from_toml(&merge_manifest).unwrap();
    missing(Host::new().unwrap().load_bytes(manifest, &wasm));

    // The published test key signs for the tests of the host only.
    let signed = self::root().join("tests/fixtures/signed-modules/merge");
    for file in ["manifest.toml", "module.wasm", fyp_host::SIGNATURE_FILE] {
        std::fs::copy(signed.join(file), root.join("impostor").join(file)).unwrap();
    }
    let result = load(Host::new().unwrap());
    assert!(
        matches!(
            result,
            Err(HostError::Unsigned {
                problem: SignatureProblem::NoProjectKey | SignatureProblem::OtherKey,
                ..
            })
        ),
        "{result:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A directory, then a named pipe, which nothing ever writes to: opening it
/// would wait forever, for `fyp modules` too.
#[test]
fn code_that_is_not_a_regular_file_is_refused_without_waiting() {
    let root = scratch_dir("not-a-file");
    let text = std::fs::read_to_string(root_path_of_merge_manifest()).unwrap();
    install(&root, "odd", &text, "never runs");
    let wasm = root.join("odd").join(fyp_host::MODULE_FILE);
    let refused = || {
        let (mut found, _) = discover(&root);
        let module = found.remove(0);
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = send.send((
                module.check_signature(),
                developer_host().load(&module).map(drop),
            ));
        });
        let (checked, loaded) = receive
            .recv_timeout(Duration::from_secs(20))
            .expect("an answer, without waiting on the file");
        assert!(matches!(checked, Err(HostError::Io { .. })), "{checked:?}");
        assert!(matches!(loaded, Err(HostError::Io { .. })), "{loaded:?}");
    };
    std::fs::remove_file(&wasm).unwrap();
    std::fs::create_dir(&wasm).unwrap();
    refused();
    #[cfg(unix)]
    {
        std::fs::remove_dir(&wasm).unwrap();
        let made = std::process::Command::new("mkfifo").arg(&wasm).status();
        assert!(made.unwrap().success());
        refused();
    }
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn the_developer_mode_loads_an_unsigned_module_and_says_so() {
    let root = scratch_dir("developer");
    let text = std::fs::read_to_string(root_path_of_merge_manifest()).unwrap();
    install(&root, "mine", &text, "mine answering");
    let (found, _) = discover(&root);
    let module = developer_host().load(&found[0]).unwrap();
    assert_eq!(module.signature_problem(), Some(SignatureProblem::Missing));
    let one = fixture("minimal.pdf");
    let err = module
        .run("merge", &BTreeMap::new(), &[&one, &one])
        .unwrap_err();
    assert!(
        matches!(&err, HostError::ModuleFailed { message, .. } if message == "mine answering"),
        "{err}"
    );
    // The manifest seen at discovery is the one that counts.
    std::fs::write(
        root.join("mine/manifest.toml"),
        text.replace("memory_mib = 512", "memory_mib = 1024"),
    )
    .unwrap();
    let err = developer_host().load(&found[0]).unwrap_err();
    assert!(err.to_string().contains("changed since"), "{err}");
    let _ = std::fs::remove_dir_all(&root);
}

fn root_path_of_merge_manifest() -> PathBuf {
    root().join("plugins/merge/manifest.toml")
}

#[test]
fn modules_sharing_an_identifier_are_all_refused() {
    let root = scratch_dir("duplicate");
    let text = std::fs::read_to_string(root_path_of_merge_manifest()).unwrap();
    // "a-" sorts before "merge": first in a directory listing on most
    // filesystems, the copy a careless lookup would pick.
    install(&root, "a-shadow", &text, "shadow");
    install(&root, "merge", &text, "real");
    let other = text.replace("org.fouryoupdf.merge", "org.example.other");
    install(&root, "other", &other, "other");
    let (found, errors) = discover(&root);
    let ids: Vec<&str> = found.iter().map(|m| m.manifest.id.as_str()).collect();
    assert_eq!(ids, ["org.example.other"]);
    assert!(
        matches!(errors.as_slice(), [HostError::DuplicateId { id, dirs }]
            if id == "org.fouryoupdf.merge" && dirs.len() == 2),
        "{errors:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_oversized_manifest_is_refused_without_reading_it_whole() {
    let root = scratch_dir("oversized");
    let text = std::fs::read_to_string(root_path_of_merge_manifest()).unwrap();
    // A valid manifest followed by a comment past the limit.
    let padded = format!(
        "{text}\n#{}\n",
        "x".repeat(usize::try_from(fyp_host::MAX_MANIFEST_BYTES).unwrap())
    );
    install(&root, "padded", &padded, "never runs");
    let (found, errors) = discover(&root);
    assert!(found.is_empty());
    assert!(
        matches!(errors.as_slice(), [HostError::Manifest { .. }]),
        "{errors:?}"
    );
    let _ = std::fs::remove_dir_all(&root);
}

// ---------------------------------------------------------------------------
// The real merge module
// ---------------------------------------------------------------------------

fn merge_module() -> Option<LoadedModule> {
    let plugins = root().join("plugins");
    if !plugins.join("merge").join(fyp_host::MODULE_FILE).is_file() {
        assert!(
            std::env::var_os("FYP_REQUIRE_MODULES").is_none(),
            "plugins/merge/module.wasm missing: run python tools/build_modules.py"
        );
        eprintln!("plugins/merge/module.wasm not built (python tools/build_modules.py): skipped");
        return None;
    }
    let (found, errors) = discover(&plugins);
    assert!(errors.is_empty(), "{errors:?}");
    let merge = found
        .iter()
        .find(|m| m.manifest.id == "org.fouryoupdf.merge")
        .expect("merge module discovered");
    Some(developer_host().load(merge).unwrap())
}

#[test]
fn the_merge_module_gives_the_same_bytes_as_a_direct_merge() {
    let Some(module) = merge_module() else {
        return;
    };
    let mut sets: Vec<Vec<(String, Vec<u8>)>> = [
        &["minimal.pdf", "xrefstream.pdf", "objstm.pdf"][..],
        &["objstm.pdf", "minimal.pdf"],
        &["incremental.pdf", "hybrid.pdf", "encrypted-aes256.pdf"],
    ]
    .iter()
    .map(|names| names.iter().map(|n| (n.to_string(), fixture(n))).collect())
    .collect();
    let corpus: Vec<(String, Vec<u8>)> =
        ["qpdf/outlines-with-actions.pdf", "pdfjs/tracemonkey.pdf"]
            .iter()
            .filter_map(|rel| {
                let bytes = std::fs::read(root().join("tests/corpus").join(rel)).ok()?;
                Some((rel.to_string(), bytes))
            })
            .collect();
    if corpus.len() == 2 {
        sets.push(corpus);
    }
    for set in sets {
        let names: Vec<&str> = set.iter().map(|(n, _)| n.as_str()).collect();
        let docs: Vec<Document<'_>> = set
            .iter()
            .map(|(_, bytes)| Document::open(bytes).unwrap())
            .collect();
        let direct = ops::merge(&docs).unwrap();
        let inputs: Vec<&[u8]> = set.iter().map(|(_, bytes)| bytes.as_slice()).collect();
        let started = Instant::now();
        let out = module
            .run("merge", &BTreeMap::new(), &inputs)
            .unwrap_or_else(|e| panic!("{names:?}: {e}"));
        eprintln!(
            "{names:?}: {} bytes in {:?}",
            out.document.len(),
            started.elapsed()
        );
        assert_eq!(out.reconstructed, None, "{names:?}");
        assert!(
            out.document == direct,
            "{names:?}: bytes differ from ops::merge"
        );
    }
}

#[test]
fn the_merge_module_refuses_what_its_manifest_does_not_allow() {
    let Some(module) = merge_module() else {
        return;
    };
    let one = fixture("minimal.pdf");
    assert!(matches!(
        module.run("merge", &BTreeMap::new(), &[&one]),
        Err(HostError::NotEnoughInputs {
            min: 2,
            given: 1,
            ..
        })
    ));
    let mut params = BTreeMap::new();
    params.insert("pages".to_string(), ParamValue::Integer(1));
    assert!(matches!(
        module.run("merge", &params, &[&one, &one]),
        Err(HostError::BadParameter { .. })
    ));
    // A document the module's core cannot open: its error, reported.
    let err = module
        .run("merge", &BTreeMap::new(), &[&one, b"not a pdf"])
        .unwrap_err();
    assert!(
        matches!(&err, HostError::ModuleFailed { message, .. } if message.contains("document 2")),
        "{err}"
    );
}
