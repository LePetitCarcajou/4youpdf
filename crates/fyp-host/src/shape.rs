//! What a module may look like to be compiled (ADR 0003, « Limites
//! connues »).
//!
//! Nothing interrupts Cranelift, and what it takes depends on the shape of
//! the code far more than on its size: a function of 24 KiB may cost a
//! hundredth of a second or minutes. [`check`] walks the module once,
//! before any of it is compiled, and refuses a shape past the ceilings
//! below.
//!
//! The walk validates as it goes, with the validator Wasmtime itself uses:
//! the height of the operand stack is only known to it. Every ceiling is
//! checked as soon as its count passes it, before the validator keeps
//! anything of that size, so the walk stays linear in the module and its
//! memory bounded whatever the module is.
//!
//! The ceilings of a function bound each count on its own; the work of the
//! module ([`work`]) bounds what they cost together. Most real modules of
//! a few MiB pass (qpdf, Tesseract, SQLite, resvg), not all: PDFium and an
//! AVIF decoder do not. They were chosen by measuring hostile modules (ADR 0003; `tools/bench_host`,
//! `compile worst`): they bound what was found, they prove nothing about a
//! shape nobody has tried.

use wasmparser::{
    BinaryReaderError, BlockType, CompositeInnerType, ElementItems, ElementSectionReader,
    FuncToValidate, FuncValidatorAllocations, FunctionBody, Operator, Parser, Payload,
    TypeSectionReader, ValidPayload, Validator, ValidatorResources, WasmFeatures,
};

/// What a module declares besides code. Each is laid out in memory or
/// compiled at load, for far more than the few bytes it takes in the
/// module.
const MAX_TYPES: u64 = 1024;
const MAX_IMPORTS: u64 = 1024;
const MAX_FUNCTIONS: u64 = 8192;
/// The most a run accepts too (`wasi.rs`).
const MAX_TABLES: u64 = 8;
const MAX_GLOBALS: u64 = 1024;
const MAX_EXPORTS: u64 = 8192;
const MAX_ELEMENT_SEGMENTS: u64 = 1024;
/// Entries of all the element segments together.
const MAX_ELEMENTS: u64 = 64 << 10;
const MAX_DATA_SEGMENTS: u64 = 4096;
/// Of a function type.
const MAX_PARAMETERS: u64 = 32;
const MAX_RESULTS: u64 = 4;

const MAX_FUNCTION_BYTES: u64 = 256 << 10;
const MAX_FUNCTION_INSTRUCTIONS: u64 = 128 << 10;
/// Locals a function declares, its parameters included.
const MAX_LOCALS: u64 = 512;
const MAX_STACK: u64 = 256;
const MAX_NESTING: u64 = 512;
const MAX_LOOP_NESTING: u64 = 64;
/// `block`, `loop` and `if` of a function.
const MAX_BLOCKS: u64 = 6144;
const MAX_LOOPS: u64 = 1024;
/// `br`, `br_if`, and each target of a `br_table`.
const MAX_BRANCHES: u64 = 8192;
const MAX_TABLE_TARGETS: u64 = 1024;
/// Calls, and the instructions compiled as one ([`is_call`]).
const MAX_CALLS: u64 = 4096;
/// Blocks and branches, which each start a block of the compiler, times
/// values (locals and the highest operand stack): what may have to be kept
/// across each of them.
const MAX_BLOCK_VALUES: u64 = 1 << 20;
/// Calls and loops times values: what may have to be saved around each of
/// them, for a loop checks at its head, by a call, whether the time of the
/// run is up. Most of what decides of the memory of the compiler.
const MAX_CALL_VALUES: u64 = 1 << 20;
/// Values merged where branches meet ([`Joins`]).
const MAX_MERGES: u64 = 32 << 10;
/// The same, counted once for each way in.
const MAX_MERGE_INPUTS: u64 = 128 << 10;

/// Sums over the module: they bound the time it takes, function after
/// function.
const MAX_MODULE_INSTRUCTIONS: u64 = 3 << 19;
const MAX_MODULE_BRANCHES: u64 = 128 << 10;
const MAX_MODULE_CALLS: u64 = 64 << 10;
/// Of [`work`]: at most some 30 s on one core. The most a real module had
/// was 213 million (resvg).
const MAX_MODULE_WORK: u64 = 224_000_000;
/// `table.copy`, `table.init`, `table.fill` and `table.grow`, each compiled
/// as a loop. No module we looked at has one.
const MAX_MODULE_TABLE_LOOPS: u64 = 16;

/// Why a module is not compiled.
#[derive(Debug)]
pub(crate) enum Refusal {
    /// Not a WebAssembly module the sandbox accepts.
    Invalid(BinaryReaderError),
    /// Past a ceiling.
    TooComplex {
        /// What is counted, in words.
        limit: &'static str,
        /// The count when the walk stopped: the module may hold more.
        value: u64,
        /// The most the host compiles.
        ceiling: u64,
    },
}

impl From<BinaryReaderError> for Refusal {
    fn from(error: BinaryReaderError) -> Refusal {
        Refusal::Invalid(error)
    }
}

fn within(limit: &'static str, value: u64, ceiling: u64) -> Result<(), Refusal> {
    if value > ceiling {
        return Err(Refusal::TooComplex {
            limit,
            value,
            ceiling,
        });
    }
    Ok(())
}

/// Walk `wasm` once and refuse it if it is not valid with `features`, or
/// past a ceiling. Nothing is compiled.
pub(crate) fn check(wasm: &[u8], features: WasmFeatures) -> Result<(), Refusal> {
    let mut validator = Validator::new_with_features(features);
    let mut allocations = FuncValidatorAllocations::default();
    let mut totals = Totals::default();
    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload?;
        declared(&payload)?;
        if let ValidPayload::Func(function, body) = validator.payload(&payload)? {
            allocations = walk(function, &body, allocations, &mut totals)?;
        }
    }
    Ok(())
}

/// The ceilings on what `payload` declares, before it is validated.
fn declared(payload: &Payload<'_>) -> Result<(), Refusal> {
    let (limit, count, ceiling) = match payload {
        Payload::TypeSection(types) => {
            within("number of types", types.count().into(), MAX_TYPES)?;
            return signatures(types.clone());
        }
        Payload::ElementSection(segments) => return elements(segments.clone()),
        Payload::ImportSection(s) => ("number of imports", s.count(), MAX_IMPORTS),
        Payload::FunctionSection(s) => ("number of functions", s.count(), MAX_FUNCTIONS),
        Payload::TableSection(s) => ("number of tables", s.count(), MAX_TABLES),
        Payload::GlobalSection(s) => ("number of globals", s.count(), MAX_GLOBALS),
        Payload::ExportSection(s) => ("number of exports", s.count(), MAX_EXPORTS),
        Payload::DataSection(s) => ("number of data segments", s.count(), MAX_DATA_SEGMENTS),
        _ => return Ok(()),
    };
    within(limit, count.into(), ceiling)
}

fn signatures(types: TypeSectionReader<'_>) -> Result<(), Refusal> {
    for group in types {
        for ty in group?.into_types() {
            if let CompositeInnerType::Func(ty) = ty.composite_type.inner {
                within(
                    "number of parameters of a function type",
                    ty.params().len() as u64,
                    MAX_PARAMETERS,
                )?;
                within(
                    "number of results of a function type",
                    ty.results().len() as u64,
                    MAX_RESULTS,
                )?;
            }
        }
    }
    Ok(())
}

fn elements(segments: ElementSectionReader<'_>) -> Result<(), Refusal> {
    within(
        "number of element segments",
        segments.count().into(),
        MAX_ELEMENT_SEGMENTS,
    )?;
    let mut entries = 0u64;
    for segment in segments {
        entries += u64::from(match segment?.items {
            ElementItems::Functions(items) => items.count(),
            ElementItems::Expressions(_, items) => items.count(),
        });
        within("number of table elements", entries, MAX_ELEMENTS)?;
    }
    Ok(())
}

/// Locals of a function, one bit each.
type LocalSet = [u64; (MAX_LOCALS as usize).div_ceil(64)];

/// A block the walk is in.
struct Open {
    is_loop: bool,
    /// Locals written inside it.
    written: LocalSet,
    /// Ways to where its branches lead: the end of a block, the head of a
    /// loop.
    ways: u64,
}

/// What a function merges. Where several ways meet, the compiler gives a
/// new value to every local that may differ between them: each one written
/// inside the block. A block nobody branches to merges nothing, and this is
/// what tells real code, full of branches over few locals, from hostile.
#[derive(Default)]
struct Joins {
    /// At most [`MAX_NESTING`] of them.
    open: Vec<Open>,
    merges: u64,
    inputs: u64,
}

impl Joins {
    fn enter(&mut self, is_loop: bool, ways: u64) {
        self.open.push(Open {
            is_loop,
            written: LocalSet::default(),
            ways,
        });
    }

    /// The block an `end` closes: none for the last one of a function.
    fn leave(&mut self) -> Option<Open> {
        let block = self.open.pop()?;
        if block.ways > 1 {
            let written: u64 = block
                .written
                .iter()
                .map(|w| u64::from(w.count_ones()))
                .sum();
            // One more: what the block may leave on the stack.
            self.merges += written + 1;
            self.inputs += (written + 1) * block.ways;
        }
        if let Some(around) = self.open.last_mut() {
            for (outer, inner) in around.written.iter_mut().zip(&block.written) {
                *outer |= inner;
            }
        }
        Some(block)
    }

    fn write(&mut self, local: u32) {
        let local = local as usize;
        let block = self.open.last_mut();
        if let Some(word) = block.and_then(|b| b.written.get_mut(local / 64)) {
            *word |= 1 << (local % 64);
        }
    }

    /// A branch to the block `depth` out; past them all, it leaves the
    /// function.
    fn branch(&mut self, depth: u32) {
        let target = self.open.len().checked_sub(depth as usize + 1);
        if let Some(block) = target.and_then(|at| self.open.get_mut(at)) {
            block.ways += 1;
        }
    }
}

/// Sums over the functions of a module.
#[derive(Default)]
struct Totals {
    instructions: u64,
    branches: u64,
    calls: u64,
    work: u64,
    table_loops: u64,
}

/// What a function may cost to compile: `values` (locals and the highest
/// operand stack) may each be carried through every way into a merge and
/// saved around every call and at the head of every loop (`call_values`),
/// and the register allocator is quadratic in a function that never lets go
/// of a value.
///
/// It is a bound, not a forecast. One unit took at most 0.14 microseconds
/// in some 2,000 hostile functions, drawn at random within the ceilings
/// above or searched for the longest module (ADR 0003).
fn work(instructions: u64, values: u64, call_values: u64, merge_inputs: u64) -> u64 {
    values * merge_inputs + 16 * call_values + instructions * instructions / 80
}

fn walk(
    function: FuncToValidate<ValidatorResources>,
    body: &FunctionBody<'_>,
    allocations: FuncValidatorAllocations,
    totals: &mut Totals,
) -> Result<FuncValidatorAllocations, Refusal> {
    within(
        "size of a function in bytes",
        body.range().len() as u64,
        MAX_FUNCTION_BYTES,
    )?;
    let mut validator = function.into_validator(allocations);
    // The parameters are already there.
    let mut locals = u64::from(validator.len_locals());
    for group in body.get_locals_reader()? {
        locals = locals.saturating_add(group?.0.into());
        within("number of locals of a function", locals, MAX_LOCALS)?;
    }
    validator.read_locals(&mut body.get_binary_reader())?;

    let (mut instructions, mut blocks, mut loops) = (0u64, 0u64, 0u64);
    let (mut branches, mut calls, mut highest) = (0u64, 0u64, 0u64);
    // Blocks and branching instructions.
    let mut splits = 0u64;
    let mut open_loops = 0u64;
    let mut joins = Joins::default();
    let mut reader = body.get_operators_reader()?;
    while !reader.eof() {
        let (operator, offset) = reader.read_with_offset()?;
        instructions += 1;
        within(
            "number of instructions of a function",
            instructions,
            MAX_FUNCTION_INSTRUCTIONS,
        )?;
        match &operator {
            Operator::Block { blockty } | Operator::Loop { blockty } | Operator::If { blockty } => {
                // What enters a block through its type has a quadratic cost
                // no other ceiling sees; no module we looked at does it.
                if matches!(blockty, BlockType::FuncType(_)) {
                    within("number of blocks typed by a function type", 1, 0)?;
                }
                let is_loop = matches!(operator, Operator::Loop { .. });
                blocks += 1;
                splits += 1;
                // An `if` has two ways to its end from the start.
                let ways = 1 + u64::from(matches!(operator, Operator::If { .. }));
                joins.enter(is_loop, ways);
                within("number of blocks of a function", blocks, MAX_BLOCKS)?;
                within("nesting of blocks", joins.open.len() as u64, MAX_NESTING)?;
                if is_loop {
                    loops += 1;
                    open_loops += 1;
                    within("number of loops of a function", loops, MAX_LOOPS)?;
                    within("nesting of loops", open_loops, MAX_LOOP_NESTING)?;
                }
            }
            Operator::End => {
                if joins.leave().is_some_and(|block| block.is_loop) {
                    open_loops -= 1;
                }
                within(
                    "values merged by the branches of a function",
                    joins.merges,
                    MAX_MERGES,
                )?;
                within(
                    "inputs of the values merged in a function",
                    joins.inputs,
                    MAX_MERGE_INPUTS,
                )?;
            }
            Operator::LocalSet { local_index } | Operator::LocalTee { local_index } => {
                joins.write(*local_index);
            }
            Operator::Br { relative_depth } | Operator::BrIf { relative_depth } => {
                branches += 1;
                splits += 1;
                joins.branch(*relative_depth);
            }
            Operator::BrTable { targets } => {
                let count = u64::from(targets.len());
                within("number of targets of a br_table", count, MAX_TABLE_TARGETS)?;
                branches += count + 1;
                splits += 1;
                for depth in targets.targets() {
                    joins.branch(depth?);
                }
                joins.branch(targets.default());
            }
            Operator::TableCopy { .. }
            | Operator::TableInit { .. }
            | Operator::TableFill { .. }
            | Operator::TableGrow { .. } => {
                totals.table_loops += 1;
                within(
                    "number of table.copy, table.init, table.fill and table.grow",
                    totals.table_loops,
                    MAX_MODULE_TABLE_LOOPS,
                )?;
            }
            operator if is_call(operator) => calls += 1,
            _ => {}
        }
        within("number of branches of a function", branches, MAX_BRANCHES)?;
        within("number of calls of a function", calls, MAX_CALLS)?;
        validator.op(offset, &operator)?;
        highest = highest.max(validator.operand_stack_height().into());
        within("height of the operand stack", highest, MAX_STACK)?;
    }
    reader.finish()?;

    let values = locals + highest;
    within(
        "blocks and branches times values of a function",
        splits * values,
        MAX_BLOCK_VALUES,
    )?;
    let call_values = (calls + loops) * values;
    within(
        "calls and loops times values of a function",
        call_values,
        MAX_CALL_VALUES,
    )?;
    totals.instructions += instructions;
    totals.branches += branches;
    totals.calls += calls;
    totals.work += work(instructions, values, call_values, joins.inputs);
    for (limit, value, ceiling) in [
        (
            "number of instructions of the module",
            totals.instructions,
            MAX_MODULE_INSTRUCTIONS,
        ),
        (
            "number of branches of the module",
            totals.branches,
            MAX_MODULE_BRANCHES,
        ),
        (
            "number of calls of the module",
            totals.calls,
            MAX_MODULE_CALLS,
        ),
        (
            "estimated work to compile the module",
            totals.work,
            MAX_MODULE_WORK,
        ),
    ] {
        within(limit, value, ceiling)?;
    }
    Ok(validator.into_allocations())
}

/// Instructions Cranelift compiles as a call, of the module or of the
/// runtime: each one spills what is live around it.
fn is_call(operator: &Operator<'_>) -> bool {
    matches!(
        operator,
        Operator::Call { .. }
            | Operator::CallIndirect { .. }
            | Operator::MemoryGrow { .. }
            | Operator::MemoryCopy { .. }
            | Operator::MemoryFill { .. }
            | Operator::MemoryInit { .. }
            | Operator::DataDrop { .. }
            | Operator::RefFunc { .. }
            | Operator::TableGet { .. }
            | Operator::TableSet { .. }
            | Operator::ElemDrop { .. }
    )
}
