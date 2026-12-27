//! The ceilings on the shape of a module (`src/shape.rs`, ADR 0003):
//! for each, a module at the ceiling loads and one just past it is refused
//! at once, by name. Modules are encoded by hand: most of them are too
//! large to be written as text, and the last tests need malformed ones.

#![allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]

use std::time::{Duration, Instant};

use fyp_host::{Host, HostError};
use fyp_plugin_api::Manifest;

fn manifest() -> Manifest {
    Manifest::from_toml(&format!(
        r#"
id = "org.example.shape"
name = "Shape"
version = "0.0.1"
api_version = "{}"
license = "AGPL-3.0-or-later"
source = ""
runtime = "wasm"
permissions = [{{ kind = "read_document" }}, {{ kind = "write_document" }}]

[limits]
timeout_ms = 1000
memory_mib = 16
max_output_mib = 1

[[actions]]
id = "run"
label = "Run"
category = "process"
min_inputs = 0
"#,
        fyp_plugin_api::API_VERSION
    ))
    .unwrap()
}

const END: u8 = 0x0b;
const BLOCK: [u8; 2] = [0x02, 0x40];
const LOOP: [u8; 2] = [0x03, 0x40];
const IF: [u8; 2] = [0x04, 0x40];
/// `br_if 0`.
const BR_IF: [u8; 2] = [0x0d, 0];
/// `br_table` without targets, whose default is 0.
const BR_TABLE: [u8; 3] = [0x0e, 0, 0];
const NOP: u8 = 0x01;
const DROP: u8 = 0x1a;
/// `i32.const 0`.
const ZERO: [u8; 2] = [0x41, 0x00];

fn uleb(mut value: usize, out: &mut Vec<u8>) {
    loop {
        let byte = u8::try_from(value & 0x7f).unwrap();
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    uleb(payload.len(), out);
    out.extend_from_slice(payload);
}

/// A WASI command to encode. Every function is of type 0, `() -> ()`, but
/// the last if `last_type` says so; the first is `_start`.
#[derive(Default)]
struct Module {
    /// Parameters and results of the types after type 0.
    types: Vec<(usize, usize)>,
    last_type: u8,
    imports: usize,
    /// Tables of one function reference.
    tables: usize,
    /// Globals holding a reference to function 0.
    globals: usize,
    /// Exports besides `memory` and `_start`.
    exports: usize,
    /// Entries of each element segment, passive, all function 0; as
    /// expressions if `expressions`.
    elements: Vec<usize>,
    expressions: bool,
    /// Empty passive data segments.
    data: usize,
    /// `i32` locals and instructions, the last `end` included.
    functions: Vec<(usize, Vec<u8>)>,
}

impl Module {
    fn new(functions: Vec<(usize, Vec<u8>)>) -> Module {
        Module {
            functions,
            ..Module::default()
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = b"\0asm\x01\0\0\0".to_vec();
        let mut payload = Vec::new();
        uleb(self.types.len() + 1, &mut payload);
        payload.extend_from_slice(&[0x60, 0, 0]);
        for &(params, results) in &self.types {
            payload.push(0x60);
            for count in [params, results] {
                uleb(count, &mut payload);
                payload.resize(payload.len() + count, 0x7f);
            }
        }
        section(1, &payload, &mut out);
        payload.clear();
        uleb(self.imports, &mut payload);
        for _ in 0..self.imports {
            payload.extend_from_slice(&[1, b'a', 1, b'b', 0, 0]);
        }
        section(2, &payload, &mut out);
        payload.clear();
        uleb(self.functions.len(), &mut payload);
        payload.resize(payload.len() + self.functions.len() - 1, 0);
        payload.push(self.last_type);
        section(3, &payload, &mut out);
        payload.clear();
        uleb(self.tables, &mut payload);
        payload.extend_from_slice(&[0x70, 0, 1].repeat(self.tables));
        section(4, &payload, &mut out);
        section(5, &[1, 0, 1], &mut out);
        payload.clear();
        uleb(self.globals, &mut payload);
        payload.extend_from_slice(&[0x70, 0, 0xd2, 0, END].repeat(self.globals));
        section(6, &payload, &mut out);
        payload.clear();
        uleb(self.exports + 2, &mut payload);
        payload.extend_from_slice(b"\x06memory\x02\0\x06_start\0");
        uleb(self.imports, &mut payload);
        for i in 0..self.exports {
            payload.push(4);
            payload.extend_from_slice(format!("{i:04}").as_bytes());
            payload.extend_from_slice(&[0, 0]);
        }
        section(7, &payload, &mut out);
        payload.clear();
        uleb(self.elements.len(), &mut payload);
        for &entries in &self.elements {
            if self.expressions {
                payload.extend_from_slice(&[5, 0x70]);
                uleb(entries, &mut payload);
                payload.extend_from_slice(&[0xd2, 0, END].repeat(entries));
            } else {
                payload.extend_from_slice(&[1, 0]);
                uleb(entries, &mut payload);
                payload.resize(payload.len() + entries, 0);
            }
        }
        section(9, &payload, &mut out);
        payload.clear();
        uleb(self.data, &mut payload);
        section(12, &payload, &mut out);
        payload.clear();
        uleb(self.functions.len(), &mut payload);
        for (locals, code) in &self.functions {
            let mut body = Vec::new();
            if *locals == 0 {
                body.push(0);
            } else {
                body.push(1);
                uleb(*locals, &mut body);
                body.push(0x7f);
            }
            body.extend_from_slice(code);
            uleb(body.len(), &mut payload);
            payload.extend_from_slice(&body);
        }
        section(10, &payload, &mut out);
        payload.clear();
        uleb(self.data, &mut payload);
        payload.extend_from_slice(&[1, 0].repeat(self.data));
        section(11, &payload, &mut out);
        out
    }
}

/// `n` times `code`, then `end`.
fn repeat(code: &[u8], n: usize) -> Vec<u8> {
    let mut out = code.repeat(n);
    out.push(END);
    out
}

/// `n` blocks opened by `open`, one in the other.
fn nested(open: [u8; 2], n: usize) -> Vec<u8> {
    let mut out = open.repeat(n);
    out.resize(out.len() + n + 1, END);
    out
}

/// `n` blocks opened by `open`, one after the other.
fn sequence(open: [u8; 2], n: usize) -> Vec<u8> {
    repeat(&[open[0], open[1], END], n)
}

/// `n` conditional branches out of one block.
fn branches(n: usize) -> Vec<u8> {
    let mut out = BLOCK.to_vec();
    out.extend_from_slice(&[ZERO[0], ZERO[1], 0x0d, 0].repeat(n));
    out.extend_from_slice(&[END, END]);
    out
}

fn one(code: Vec<u8>) -> Vec<u8> {
    Module::new(vec![(0, code)]).encode()
}

/// `full` functions at a ceiling of theirs, and `extra` more.
fn many(full: (usize, Vec<u8>), count: usize, extra: Option<(usize, Vec<u8>)>) -> Vec<u8> {
    let mut functions = vec![full; count];
    functions.extend(extra);
    Module::new(functions).encode()
}

/// A body of exactly `size` bytes in few instructions.
fn body_of(size: usize) -> Vec<u8> {
    // i64.const with a ten-byte immediate, drop.
    let mut wide = vec![0x42];
    wide.extend_from_slice(&[0x80; 9]);
    wide.extend_from_slice(&[0, DROP]);
    // The count of local groups and the last `end` take a byte each.
    let mut code = wide.repeat((size - 2) / wide.len());
    code.resize(size - 2, NOP);
    code.push(END);
    code
}

fn load(wasm: &[u8]) -> Result<(), HostError> {
    Host::new()
        .unwrap()
        .accept_unsigned()
        .load_bytes(manifest(), wasm)
        .map(drop)
}

/// Loads `wasm`, which must be refused before compilation, and returns the
/// ceiling it is past. The walk is measured on an optimized build, as the
/// host ships; a debug build only checks that nothing is compiled.
fn refusal(wasm: &[u8]) -> (&'static str, u64, u64) {
    let host = Host::new().unwrap().accept_unsigned();
    let started = Instant::now();
    let result = host.load_bytes(manifest(), wasm);
    let elapsed = started.elapsed();
    let allowed = Duration::from_millis(if cfg!(debug_assertions) { 3000 } else { 100 });
    match result {
        Err(HostError::ModuleTooComplex {
            limit,
            value,
            ceiling,
            ..
        }) => {
            assert!(elapsed < allowed, "{limit}: refused after {elapsed:?}");
            (limit, value, ceiling)
        }
        other => panic!("not refused for its shape: {other:?}"),
    }
}

/// `at` loads; `past` is refused for `limit`, counted at `value`.
fn bounded(limit: &str, ceiling: u64, value: u64, at: &[u8], past: &[u8]) {
    if let Err(e) = load(at) {
        panic!("{limit}: refused at the ceiling: {e}");
    }
    assert_eq!(refusal(past), (limit, value, ceiling));
}

/// A ceiling on the count `n` of `module(n)`.
fn counted(limit: &str, ceiling: usize, module: impl Fn(usize) -> Vec<u8>) {
    let n = u64::try_from(ceiling).unwrap();
    bounded(limit, n, n + 1, &module(ceiling), &module(ceiling + 1));
}

/// A module of one empty function, with `change` made to it.
fn idle(change: impl FnOnce(&mut Module)) -> Vec<u8> {
    let mut module = Module::new(vec![(0, vec![END])]);
    change(&mut module);
    module.encode()
}

#[test]
fn the_declarations_of_a_module_are_bounded() {
    counted("number of types", 1024, |n| {
        idle(|m| m.types = vec![(0, 0); n - 1])
    });
    counted("number of imports", 1024, |n| idle(|m| m.imports = n));
    counted("number of functions", 8192, |n| {
        many((0, vec![END]), n, None)
    });
    counted("number of tables", 8, |n| idle(|m| m.tables = n));
    // Without a ceiling, 65,536 of these made Cranelift panic.
    counted("number of globals", 1024, |n| idle(|m| m.globals = n));
    counted("number of exports", 8192, |n| idle(|m| m.exports = n - 2));
    counted("number of data segments", 4096, |n| idle(|m| m.data = n));
    counted("number of parameters of a function type", 32, |n| {
        idle(|m| m.types = vec![(n, 0)])
    });
    counted("number of results of a function type", 4, |n| {
        idle(|m| m.types = vec![(0, n)])
    });
}

#[test]
fn the_table_elements_of_a_module_are_bounded() {
    counted("number of element segments", 1024, |n| {
        idle(|m| m.elements = vec![1; n])
    });
    // Over all the segments, whichever way they are written. Four million
    // of them took more memory than the machine had.
    for expressions in [false, true] {
        counted("number of table elements", 64 << 10, |n| {
            idle(|m| {
                m.elements = vec![40_000, n - 40_000];
                m.expressions = expressions;
            })
        });
    }
}

#[test]
fn the_size_of_a_function_is_bounded() {
    counted("size of a function in bytes", 256 << 10, |n| {
        one(body_of(n))
    });
    counted("number of instructions of a function", 128 << 10, |n| {
        one(repeat(&[NOP], n - 1))
    });
    counted("number of locals of a function", 512, |n| {
        many((n, vec![END]), 1, None)
    });
    // The parameters are locals too.
    let with_parameters = |locals: usize| {
        idle(|m| {
            m.types = vec![(32, 0)];
            m.functions.push((locals, vec![END]));
            m.last_type = 1;
        })
    };
    bounded(
        "number of locals of a function",
        512,
        513,
        &with_parameters(480),
        &with_parameters(481),
    );
    counted("height of the operand stack", 256, |n| {
        let mut code = ZERO.repeat(n);
        code.resize(code.len() + n, DROP);
        code.push(END);
        one(code)
    });
}

#[test]
fn the_blocks_of_a_function_are_bounded() {
    counted("nesting of blocks", 512, |n| one(nested(BLOCK, n)));
    counted("nesting of loops", 64, |n| one(nested(LOOP, n)));
    counted("number of blocks of a function", 6144, |n| {
        one(sequence(BLOCK, n))
    });
    counted("number of loops of a function", 1024, |n| {
        one(sequence(LOOP, n))
    });
    // 512 locals: each block past the 2048th adds 512 to the product.
    bounded(
        "blocks and branches times values of a function",
        1 << 20,
        2049 * 512,
        &many((512, sequence(BLOCK, 2048)), 1, None),
        &many((512, sequence(BLOCK, 2049)), 1, None),
    );
    // A branch counts as a block: 1025 of each.
    for branch in [&BR_IF[..], &BR_TABLE[..]] {
        let each = [&BLOCK[..], &ZERO[..], branch, &[END]].concat();
        let (limit, value, _) = refusal(&many((511, repeat(&each, 1025)), 1, None));
        assert_eq!(
            (limit, value),
            ("blocks and branches times values of a function", 2050 * 512)
        );
    }
    // 511 locals and a value on the stack: 1024 loops and as many calls.
    let around = |calls: usize| {
        let mut code = [LOOP[0], LOOP[1], END].repeat(1024);
        code.extend_from_slice(&[0x10, 0].repeat(calls));
        code.extend_from_slice(&[ZERO[0], ZERO[1], DROP, END]);
        many((511, code), 1, None)
    };
    bounded(
        "calls and loops times values of a function",
        1 << 20,
        2049 * 512,
        &around(1024),
        &around(1025),
    );
    // A block typed by function type 0, which is `() -> ()`.
    assert_eq!(
        refusal(&one(sequence([0x02, 0x00], 1))),
        ("number of blocks typed by a function type", 1, 0)
    );
}

#[test]
fn the_branches_and_calls_of_a_function_are_bounded() {
    counted("number of branches of a function", 8192, |n| {
        one(branches(n))
    });
    counted("number of targets of a br_table", 1024, |n| {
        let mut code = BLOCK.to_vec();
        code.extend_from_slice(&ZERO);
        code.push(0x0e);
        uleb(n, &mut code);
        code.resize(code.len() + n + 1, 0);
        code.extend_from_slice(&[END, END]);
        one(code)
    });
    counted("number of calls of a function", 4096, |n| {
        one(repeat(&[0x10, 0], n))
    });
    // Each target of a `br_table` counts, and its default.
    let mut table = [ZERO[0], ZERO[1], 0x0e].to_vec();
    uleb(1023, &mut table);
    table.resize(table.len() + 1024, 0);
    let tables = |n: usize, more: usize| {
        let mut code = BLOCK.to_vec();
        code.extend_from_slice(&table.repeat(n));
        code.extend_from_slice(&[0x0c, 0].repeat(more));
        code.extend_from_slice(&[END, END]);
        one(code)
    };
    load(&tables(8, 0)).unwrap();
    assert_eq!(
        refusal(&tables(8, 1)),
        ("number of branches of a function", 8193, 8192)
    );
    // An unconditional branch counts as well.
    let mut code = BLOCK.to_vec();
    code.extend_from_slice(&[0x0c, 0].repeat(8193));
    code.extend_from_slice(&[END, END]);
    let (limit, value, _) = refusal(&one(code));
    assert_eq!((limit, value), ("number of branches of a function", 8193));
    // What the runtime does for a module is a call too.
    for (name, code) in [
        ("call_indirect", &[0x41, 0, 0x11, 0, 0][..]),
        ("table.get", &[0x41, 0, 0x25, 0, DROP]),
        ("table.set", &[0x41, 0, 0xd2, 0, 0x26, 0]),
        ("memory.init", &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 8, 0, 0]),
        ("data.drop", &[0xfc, 9, 0]),
        ("elem.drop", &[0xfc, 13, 0]),
        ("memory.grow", &[0x41, 0, 0x40, 0, DROP]),
        ("ref.func", &[0xd2, 0, DROP]),
        (
            "memory.copy",
            &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0a, 0, 0],
        ),
        ("memory.fill", &[0x41, 0, 0x41, 0, 0x41, 0, 0xfc, 0x0b, 0]),
    ] {
        // `table.set` makes its reference with `ref.func`, a call as well.
        let before = if name == "table.set" { 4095 } else { 4096 };
        let code = [&[0x10, 0].repeat(before)[..], code, &[END]].concat();
        let (limit, value, _) = refusal(&with_table(code));
        assert_eq!(
            (limit, value),
            ("number of calls of a function", 4097),
            "{name}"
        );
    }
}

/// One function, with a table, an element segment and a data segment for
/// it to use.
fn with_table(code: Vec<u8>) -> Vec<u8> {
    idle(|m| {
        m.functions = vec![(0, code)];
        m.tables = 1;
        m.elements = vec![1];
        m.data = 1;
    })
}

#[test]
fn the_table_instructions_compiled_as_loops_are_bounded() {
    let zero = |n: usize| ZERO.repeat(n);
    for (name, code) in [
        ("table.copy", [&zero(3)[..], &[0xfc, 14, 0, 0]].concat()),
        ("table.init", [&zero(3)[..], &[0xfc, 12, 0, 0]].concat()),
        (
            "table.fill",
            [&zero(1)[..], &[0xd0, 0x70], &zero(1), &[0xfc, 17, 0]].concat(),
        ),
        (
            "table.grow",
            [&[0xd0, 0x70][..], &zero(1), &[0xfc, 15, 0, DROP]].concat(),
        ),
    ] {
        if let Err(e) = load(&with_table(repeat(&code, 16))) {
            panic!("{name}: {e}");
        }
        assert_eq!(
            refusal(&with_table(repeat(&code, 17))),
            (
                "number of table.copy, table.init, table.fill and table.grow",
                17,
                16
            ),
            "{name}"
        );
    }
}

/// Zero in each of 511 locals, by `local.set` or `local.tee`.
fn written(tee: bool) -> Vec<u8> {
    let mut code = Vec::new();
    for local in 0..511 {
        code.extend_from_slice(&ZERO);
        code.push(if tee { 0x22 } else { 0x21 });
        uleb(local, &mut code);
        if tee {
            code.push(DROP);
        }
    }
    code
}

/// `depth` nested `if`, and `branches` more out of the innermost, which
/// writes 511 locals: with what a block may leave on the stack, each block
/// merges 512 values.
fn merging(depth: usize, branches: usize) -> (usize, Vec<u8>) {
    let out = [&ZERO[..], &BR_IF[..]].concat().repeat(branches);
    merging_by(depth, &written(false), &out)
}

fn merging_by(depth: usize, written: &[u8], out: &[u8]) -> (usize, Vec<u8>) {
    let mut code = [ZERO, IF].concat().repeat(depth);
    code.extend_from_slice(written);
    code.extend_from_slice(out);
    code.resize(code.len() + depth + 1, END);
    (511, code)
}

const MERGES: &str = "values merged by the branches of a function";
const MERGE_INPUTS: &str = "inputs of the values merged in a function";

#[test]
fn the_values_merged_by_branches_are_bounded() {
    let module = |depth, branches| many(merging(depth, branches), 1, None);
    bounded(MERGES, 32 << 10, 65 * 512, &module(64, 0), &module(65, 0));
    // Two ways to the end of each `if`, and one for each branch.
    bounded(
        MERGE_INPUTS,
        128 << 10,
        (2 * 64 + 129) * 512,
        &module(64, 128),
        &module(64, 129),
    );
    // Nobody branches to these blocks and loops: nothing is merged,
    // whatever is written.
    let mut quiet = LOOP.repeat(64);
    quiet.extend_from_slice(&BLOCK.repeat(400));
    quiet.extend_from_slice(&written(false));
    quiet.resize(quiet.len() + 465, END);
    load(&many((511, quiet), 1, None)).unwrap();
}

/// Every way to write a local or to branch counts the same.
#[test]
fn every_write_and_every_branch_counts_in_the_merges() {
    let refused = |function| refusal(&many(function, 1, None));
    assert_eq!(
        refused(merging_by(65, &written(true), &[])),
        (MERGES, 65 * 512, 32 << 10)
    );
    // One `br_table` of 128 targets and a default, then 129 of a default.
    let mut table = [ZERO[0], ZERO[1], 0x0e].to_vec();
    uleb(128, &mut table);
    table.resize(table.len() + 129, 0);
    let defaults = [&ZERO[..], &BR_TABLE[..]].concat().repeat(129);
    let br = [0x0c, 0].repeat(129);
    for out in [table, defaults, br] {
        assert_eq!(
            refused(merging_by(64, &written(false), &out)),
            (MERGE_INPUTS, (2 * 64 + 129) * 512, 128 << 10)
        );
    }
    // A loop merges at its head what its branches back bring: 64 of them,
    // and an `if`.
    let mut code = LOOP.repeat(64);
    code.extend_from_slice(&[ZERO, IF].concat());
    code.extend_from_slice(&written(false));
    code.push(END);
    code.extend_from_slice(&[ZERO[0], ZERO[1], BR_IF[0], BR_IF[1], END].repeat(64));
    code.push(END);
    assert_eq!(refused((511, code)), (MERGES, 65 * 512, 32 << 10));
}

/// Functions each within every ceiling, whose costs add up: values times
/// ways into the merges, values times sixteen calls or loops, and the
/// square of the instructions over eighty. Without the loops, 430 functions
/// of 1,020 empty ones over 500 locals took 113 s.
#[test]
fn the_work_to_compile_a_module_is_bounded() {
    let squared = |instructions: u64| instructions * instructions / 80;
    let merges = (512 * (128 << 10)) + squared(64 * 2 + 511 * 2 + 128 * 2 + 65);
    let calls = 512 * 16 * 2048 + squared(2049);
    let loops = 512 * 16 * 1024 + squared(2049);
    let large = squared(128 << 10);
    let nothing = squared(128 << 9);
    for (function, each, count) in [
        (merging(64, 128), merges, 3),
        ((512, repeat(&[0x10, 0], 2048)), calls, 13),
        ((512, sequence(LOOP, 1024)), loops, 26),
        ((0, repeat(&[NOP], (128 << 10) - 1)), large, 1),
    ] {
        // Half a function of instructions takes each past the ceiling.
        assert!(each * count <= 224_000_000 && each * count + nothing > 224_000_000);
        let half = (0, repeat(&[NOP], (128 << 9) - 1));
        let count = usize::try_from(count).unwrap();
        bounded(
            "estimated work to compile the module",
            224_000_000,
            each * u64::try_from(count).unwrap() + nothing,
            &many(function.clone(), count, None),
            &many(function, count, Some(half)),
        );
    }
}

/// 24 KiB that took 104 s to compile: branches out of 500 blocks, chosen
/// at random, over 500 locals.
#[test]
fn a_small_function_full_of_merges_is_refused() {
    let mut code = BLOCK.repeat(500);
    for i in 0..1024usize {
        code.extend_from_slice(&[0x20, 0, 0x0d]);
        uleb(i * 7919 % 500, &mut code);
        code.extend_from_slice(&[0x20, 1, 0x21]);
        uleb(i % 500, &mut code);
    }
    code.resize(code.len() + 501, END);
    let (limit, _, _) = refusal(&many((500, code), 1, None));
    assert_eq!(limit, MERGES);
}

/// 36 KiB of additions, each fed by the others, and an `if` every eight:
/// within every ceiling, and what the optimizer of Cranelift copied without
/// end. It is off (`Host::with_limits`).
#[test]
fn additions_between_branches_are_compiled_at_once() {
    const LOCALS: usize = 13;
    let mut code = Vec::new();
    for local in 0..LOCALS {
        code.extend_from_slice(&[ZERO[0], ZERO[1], 0x28, 2]); // i32.load
        uleb(4 * local, &mut code);
        code.push(0x21);
        uleb(local, &mut code);
    }
    // SplitMix64, for locals taken in no order.
    let mut state = 1u64;
    let mut any = |op: u8, code: &mut Vec<u8>| {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        code.push(op);
        uleb((z >> 33) as usize % LOCALS, code);
    };
    for i in 0..4000 {
        any(0x20, &mut code);
        any(0x20, &mut code);
        code.extend_from_slice(&[0x6a, 0x21]);
        uleb(i % LOCALS, &mut code);
        if i % 8 == 0 {
            code.extend_from_slice(&[ZERO[0], ZERO[1], 0x28, 2, 0, IF[0], IF[1]]);
            any(0x20, &mut code);
            any(0x21, &mut code);
            code.push(0x05); // else
            any(0x20, &mut code);
            any(0x21, &mut code);
            code.push(END);
        }
    }
    for local in 0..LOCALS {
        code.extend_from_slice(&[ZERO[0], ZERO[1], 0x20]);
        uleb(local, &mut code);
        code.extend_from_slice(&[0x36, 2]); // i32.store
        uleb(4 * local, &mut code);
    }
    code.push(END);
    let wasm = many((LOCALS, code), 1, None);
    let started = Instant::now();
    load(&wasm).unwrap();
    let elapsed = started.elapsed();
    let allowed = Duration::from_secs(if cfg!(debug_assertions) { 15 } else { 4 });
    assert!(elapsed < allowed, "{elapsed:?}");
}

/// Functions each within their own ceilings, too many of them.
#[test]
fn the_sums_over_a_module_are_bounded() {
    let sum = |limit: &str, each: usize, count: usize, full: Vec<u8>, last: Vec<u8>, more: u64| {
        let ceiling = u64::try_from(each * count).unwrap();
        bounded(
            limit,
            ceiling,
            ceiling + more,
            &many((0, full.clone()), count, None),
            &many((0, full), count, Some((0, last))),
        );
    };
    sum(
        "number of instructions of the module",
        8192,
        192,
        repeat(&[NOP], 8191),
        vec![END],
        1,
    );
    sum(
        "number of branches of the module",
        4096,
        32,
        branches(4096),
        branches(1),
        1,
    );
    sum(
        "number of calls of the module",
        4096,
        16,
        repeat(&[0x10, 0], 4096),
        repeat(&[0x10, 0], 1),
        1,
    );
}

#[test]
fn the_size_of_a_module_is_bounded() {
    let padded = |size: usize| {
        let mut wasm = one(vec![END]);
        // A custom section named "p": its identifier, a four-byte length.
        let payload = size - wasm.len() - 5;
        wasm.push(0);
        for shift in [0, 7, 14] {
            wasm.push(u8::try_from(payload >> shift & 0x7f).unwrap() | 0x80);
        }
        wasm.push(u8::try_from(payload >> 21).unwrap());
        wasm.extend_from_slice(&[1, b'p']);
        wasm.resize(size, 0);
        wasm
    };
    load(&padded(8 << 20)).unwrap();
    let (host, past) = (
        Host::new().unwrap().accept_unsigned(),
        padded((8 << 20) + 1),
    );
    let started = Instant::now();
    let refused = host.load_bytes(manifest(), &past).unwrap_err();
    assert!(started.elapsed() < Duration::from_millis(100));
    assert!(refused.to_string().contains("8 MiB"), "{refused}");
}

/// The hostile modules of ADR 0003, « Limites connues », which took up to
/// minutes and gigabytes to compile: at the largest size the validator or
/// the host takes, each is refused in less than a second.
#[test]
fn the_hostile_modules_of_the_adr_are_refused() {
    const LARGEST: usize = 7_654_321 - 32;
    let arithmetic = [0x20, 0, 0x20, 1, 0x6a, 0x21, 2];
    let mut table = BLOCK.to_vec();
    table.extend_from_slice(&ZERO);
    table.push(0x0e);
    uleb(LARGEST - 16, &mut table);
    table.resize(table.len() + LARGEST - 15, 0);
    table.extend_from_slice(&[END, END]);
    let choice = [
        0x20, 0, 0x04, 0x40, 0x20, 1, 0x21, 2, 0x05, 0x20, 3, 0x21, 4, END,
    ];
    let choices = |size: usize| {
        let mut code = LOOP.to_vec();
        code.extend_from_slice(&choice.repeat(size / choice.len()));
        code.extend_from_slice(&[0x20, 0, 0x0d, 0, END, END]);
        code
    };
    const BYTES: &str = "size of a function in bytes";
    const FUNCTIONS: &str = "number of functions";
    let dead = |count| many((0, repeat(&[0x41, 1, DROP], 18)), count, None);
    let sums = (1000, repeat(&arithmetic, LARGEST / arithmetic.len()));
    let hostile = [
        // The ceiling each is past; the size of the module for `None`.
        ("arithmetic", Some(BYTES), many(sums, 1, None)),
        ("br_table", Some(BYTES), one(table)),
        (
            "nested blocks",
            Some(BYTES),
            one(nested(BLOCK, LARGEST / 3)),
        ),
        (
            "choices",
            Some(BYTES),
            many((1000, choices(LARGEST)), 1, None),
        ),
        (
            "eight choices",
            None,
            many((1000, choices(LARGEST)), 8, None),
        ),
        // 64 KiB of the same took 0.3 s and 296 MiB.
        (
            "small choices",
            Some("number of locals of a function"),
            many((1000, choices(64 << 10)), 1, None),
        ),
        ("functions of dead code", None, dead(1_000_000)),
        (
            "fewer functions of dead code",
            Some(FUNCTIONS),
            dead(100_000),
        ),
    ];
    let host = Host::new().unwrap().accept_unsigned();
    for (name, expected, wasm) in hostile {
        let started = Instant::now();
        let result = host.load_bytes(manifest(), &wasm);
        let elapsed = started.elapsed();
        match (expected, result) {
            (Some(expected), Err(HostError::ModuleTooComplex { limit, .. })) => {
                assert_eq!(limit, expected, "{name}");
            }
            (None, Err(HostError::BadModule { message, .. })) => {
                assert!(message.contains("8 MiB"), "{name}: {message}");
            }
            (_, result) => panic!("{name}: {result:?}"),
        }
        assert!(elapsed < Duration::from_secs(1), "{name}: {elapsed:?}");
    }
}

/// The walk reads what nobody has checked yet: cut anywhere, or with any
/// byte changed, a module is loaded or refused, never a panic.
#[test]
fn a_damaged_module_is_an_error_not_a_panic() {
    let mut code = BLOCK.to_vec();
    code.extend_from_slice(&[ZERO[0], ZERO[1], 0x0e, 1, 0, 1, END]);
    code.extend_from_slice(&[ZERO[0], ZERO[1], 0x40, 0, DROP, END]);
    let wasm = Module {
        types: vec![(3, 1)],
        imports: 1,
        tables: 1,
        globals: 1,
        exports: 1,
        elements: vec![2, 1],
        data: 1,
        functions: vec![(2, code), (0, vec![END])],
        ..Module::default()
    }
    .encode();
    load(&wasm).unwrap();
    let host = Host::new().unwrap().accept_unsigned();
    for len in 0..wasm.len() {
        // A module that stops between two sections may still be valid, but
        // not a command.
        assert!(host.load_bytes(manifest(), &wasm[..len]).is_err(), "{len}");
    }
    for at in 0..wasm.len() {
        for value in [0, 1, 0x0b, 0x40, 0x7f, 0x80, 0xff] {
            let mut damaged = wasm.clone();
            damaged[at] = value;
            let _ = host.load_bytes(manifest(), &damaged);
        }
    }
}
