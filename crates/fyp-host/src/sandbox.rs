//! Loading and running a module in the WebAssembly sandbox (ADR 0003).
//!
//! One run, from the host's side:
//!
//! 1. The action, its parameters (checked against the manifest) and the
//!    documents are encoded ([`fyp_plugin_api::exchange`]) and become the
//!    module's standard input.
//! 2. A fresh store gets the manifest's limits: a memory ceiling enforced
//!    by a [`wasmtime::ResourceLimiter`] on every growth, a wall-clock
//!    deadline checked at every epoch tick, an output ceiling enforced on
//!    every write to standard output.
//! 3. `_start` runs on a dedicated thread while a second thread ticks the
//!    engine's epoch, so an endless loop is interrupted, never waited for.
//! 4. The answer is decoded. A document goes through [`revalidate`]: only
//!    the core's rewrite of it reaches the caller.
//!
//! The documents given to a run are borrowed read-only: whatever the
//! module does, they are untouched.
//!
//! Every run of a host also shares its run slots and memory budget with
//! the others ([`HostLimits`], `budget.rs`).

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::Read;
use std::panic::{self, AssertUnwindSafe};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use fyp_core::document::Document;
use fyp_core::writer::{Writer, XrefStyle};
use fyp_plugin_api::exchange::{self, ParamValue, Response};
use fyp_plugin_api::{Action, Limits, Manifest, Permission, Runtime};
use wasmtime::{
    Config, Engine, ExternType, InstancePre, Module, OptLevel, Store, Trap, UpdateDeadline,
    WasmFeatures,
};

use crate::budget::{Held, Shared};
use crate::wasi::{self, Sandbox, Stop};
use crate::{inert, shape, DiscoveredModule, HostError};

/// File holding a module's code, next to its `manifest.toml`.
pub const MODULE_FILE: &str = "module.wasm";

const MIB: u64 = 1 << 20;
/// A wasm32 module addresses 4 GiB at most. Also the host's ceiling on
/// the answer it buffers, whatever a manifest says.
const WASM32_MAX: u64 = 4 << 30;
/// Room for the frame of an answer beyond the document itself.
const ANSWER_OVERHEAD: usize = 64 << 10;
/// Largest `module.wasm` the host compiles: compilation cannot be
/// interrupted, so its input is bounded instead, in size here and in shape
/// by [`shape::check`].
const MAX_MODULE_BYTES: u64 = 8 << 20;
/// Memory the core's re-validation takes, per byte of the answer, beyond
/// the answer itself: parsing, rewriting, reopening the rewrite. Measured
/// at 5.6 on a document of empty objects, the worst case found.
const REVALIDATION_FACTOR: usize = 6;
/// How often the epoch advances: the precision of the time limit.
const EPOCH_TICK: Duration = Duration::from_millis(10);
/// Stack for WebAssembly frames; deeper recursion is a trap.
const MAX_WASM_STACK: usize = 2 << 20;
/// Native stack of the thread running a module: room for the WebAssembly
/// stack above plus the host frames around it.
const RUN_THREAD_STACK: usize = 16 << 20;

/// What a host allows, whatever manifests declare: ceilings on each
/// module's limits, and what all its runs share.
///
/// A manifest's limits bound one run. Without these, a module could
/// declare an endless time limit, and modules running together could take
/// all the memory of the machine, each within its own limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostLimits {
    /// Largest `timeout_ms` a manifest may declare.
    pub max_timeout_ms: u64,
    /// Largest `memory_mib` a manifest may declare (and never more than
    /// the memory budget).
    pub max_memory_mib: u64,
    /// Largest `max_output_mib` a manifest may declare.
    pub max_output_mib: u64,
    /// Runs executing at once, all modules of the host together. A run
    /// past it waits for another to end; its time limit starts when it
    /// runs.
    pub max_concurrent_runs: usize,
    /// Memory the running modules hold together: their WebAssembly
    /// memories, their tables, the answers they write, and six times each
    /// answer while the core re-validates it. A growth past it stops the
    /// module that asked ([`HostError::HostMemoryExhausted`]). Not
    /// counted: the documents given to a run and their encoding, which
    /// the caller chose.
    pub memory_budget_mib: u64,
}

impl Default for HostLimits {
    /// Ten minutes and a wasm32 memory for one module; at most 8 runs at
    /// once (fewer on a machine with fewer threads) sharing 4 GiB.
    fn default() -> HostLimits {
        HostLimits {
            max_timeout_ms: 10 * 60 * 1000,
            max_memory_mib: WASM32_MAX / MIB,
            max_output_mib: WASM32_MAX / MIB,
            max_concurrent_runs: thread::available_parallelism().map_or(1, |n| n.get().min(8)),
            memory_budget_mib: 4096,
        }
    }
}

/// The WebAssembly engine, shared by the modules of a session, with the
/// run slots and memory budget of [`HostLimits`]. Clones share them.
#[derive(Clone)]
pub struct Host {
    engine: Engine,
    limits: HostLimits,
    shared: Arc<Shared>,
}

impl fmt::Debug for Host {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Host")
            .field("limits", &self.limits)
            .finish_non_exhaustive()
    }
}

/// The WebAssembly proposals a module may use (ADR 0003): WebAssembly 2.0
/// (mutable globals, bulk memory, reference types, sign extension,
/// saturating float-to-int, multi-value, SIMD) and relaxed SIMD, made
/// deterministic in [`Host::with_limits`]. That is what `rustc` emits for
/// `wasm32-wasip1`, with or without `simd128`. `GC_TYPES` is taken out of
/// WebAssembly 2.0: it is not a proposal but the validator's gate on
/// `externref` and the GC heap types, which need a collector the host is
/// built without.
const ALLOWED_PROPOSALS: WasmFeatures = WasmFeatures::WASM2
    .union(WasmFeatures::RELAXED_SIMD)
    .difference(WasmFeatures::GC_TYPES);

impl Host {
    /// A host with the default [`HostLimits`].
    pub fn new() -> Result<Host, HostError> {
        Host::with_limits(HostLimits::default())
    }

    /// An engine configured for the sandbox: epoch interruption on, 32-bit
    /// memories only, bounded WebAssembly stack, deterministic floating
    /// point (NaN bits and relaxed SIMD would otherwise depend on the CPU),
    /// and no WebAssembly proposal beyond `ALLOWED_PROPOSALS`.
    pub fn with_limits(limits: HostLimits) -> Result<Host, HostError> {
        let mut config = Config::new();
        // Every proposal not allowed is turned off by name, those Wasmtime
        // enables by default (GC, exceptions, tail calls, threads…) as
        // well as those a later Wasmtime would: a module using one is
        // refused when it is compiled.
        config.wasm_features(WasmFeatures::all().difference(ALLOWED_PROPOSALS), false);
        config.epoch_interruption(true);
        config.max_wasm_stack(MAX_WASM_STACK);
        config.wasm_memory64(false);
        // The optimizer of Cranelift may copy a chain of operations into
        // every branch that reads its end: 38 KiB of a hostile module took
        // it more than 40 s and 5 GiB. A module comes optimized by its own
        // compiler; plugins/merge runs about 10 % slower without this one.
        config.cranelift_opt_level(OptLevel::None);
        config.cranelift_nan_canonicalization(true);
        config.relaxed_simd_deterministic(true);
        let engine = Engine::new(&config).map_err(|e| HostError::Engine(format!("{e:#}")))?;
        let budget =
            usize::try_from(limits.memory_budget_mib.saturating_mul(MIB)).unwrap_or(usize::MAX);
        Ok(Host {
            engine,
            shared: Shared::new(limits.max_concurrent_runs, budget),
            limits,
        })
    }

    /// What this host allows.
    pub fn limits(&self) -> &HostLimits {
        &self.limits
    }

    /// The engine, configured as above: the fuzz harness links against it.
    #[cfg(any(test, feature = "fuzzing"))]
    pub(crate) fn engine(&self) -> &Engine {
        &self.engine
    }

    /// Compile the `module.wasm` of a discovered module.
    pub fn load(&self, module: &DiscoveredModule) -> Result<LoadedModule, HostError> {
        let path = module.dir.join(MODULE_FILE);
        let io = |source| HostError::Io {
            path: path.clone(),
            source,
        };
        let mut wasm = Vec::new();
        File::open(&path)
            .map_err(io)?
            .take(MAX_MODULE_BYTES + 1)
            .read_to_end(&mut wasm)
            .map_err(io)?;
        self.load_bytes(module.manifest.clone(), &wasm)
    }

    /// Check `manifest`, compile `wasm` and link it. Refused here, before
    /// any of its code runs: a manifest that does not validate, a native
    /// runtime, a permission the host cannot grant yet, code that is not a
    /// WASI command (see [`HostError::BadModule`]), code whose shape could
    /// cost too much to compile ([`HostError::ModuleTooComplex`]).
    pub fn load_bytes(&self, manifest: Manifest, wasm: &[u8]) -> Result<LoadedModule, HostError> {
        manifest
            .validate(false)
            .and_then(|()| inert::check_manifest(&manifest))
            .map_err(|source| HostError::Manifest {
                path: "manifest.toml".into(),
                source: inert::manifest_error(source),
            })?;
        // Wasmtime's messages quote the module: names of imports, exports.
        let refuse = |message: String| HostError::BadModule {
            module: manifest.id.clone(),
            message: inert::lines(&message, inert::MAX_MESSAGE),
        };
        if manifest.runtime != Runtime::Wasm {
            return Err(refuse(
                "declares the native runtime: the sandbox only runs WebAssembly".into(),
            ));
        }
        // Only the document permissions exist in this host. A module that
        // needs a directory, the network or a program would not work
        // without them: refusing it says so up front.
        if let Some(permission) = manifest
            .permissions
            .iter()
            .find(|p| !matches!(p, Permission::ReadDocument | Permission::WriteDocument))
        {
            return Err(HostError::PermissionUnavailable {
                module: manifest.id.clone(),
                permission: permission_name(permission),
            });
        }
        let (declared, allowed) = (&manifest.limits, &self.limits);
        for (limit, value, ceiling) in [
            ("timeout_ms", declared.timeout_ms, allowed.max_timeout_ms),
            (
                "memory_mib",
                declared.memory_mib,
                allowed.max_memory_mib.min(allowed.memory_budget_mib),
            ),
            (
                "max_output_mib",
                declared.max_output_mib,
                allowed.max_output_mib,
            ),
        ] {
            if value > ceiling {
                return Err(HostError::LimitAboveCeiling {
                    module: manifest.id.clone(),
                    limit,
                    declared: value,
                    ceiling,
                });
            }
        }
        if u64::try_from(wasm.len()).map_or(true, |n| n > MAX_MODULE_BYTES) {
            return Err(refuse(format!(
                "{MODULE_FILE} is larger than the {} MiB the host compiles",
                MAX_MODULE_BYTES / MIB
            )));
        }
        shape::check(wasm, ALLOWED_PROPOSALS).map_err(|refusal| match refusal {
            shape::Refusal::Invalid(e) => refuse(format!("not a valid WebAssembly module: {e:#}")),
            shape::Refusal::TooComplex {
                limit,
                value,
                ceiling,
            } => HostError::ModuleTooComplex {
                module: manifest.id.clone(),
                limit,
                value,
                ceiling,
            },
        })?;
        let module = contained(|| Module::from_binary(&self.engine, wasm))
            .ok_or_else(|| refuse("the WebAssembly compiler failed on it".into()))?
            .map_err(|e| refuse(format!("not a valid WebAssembly module: {e:#}")))?;
        check_exports(&module).map_err(refuse)?;
        let linker = wasi::linker(&self.engine, &module).map_err(refuse)?;
        let pre = linker
            .instantiate_pre(&module)
            .map_err(|e| refuse(format!("{e:#}")))?;
        Ok(LoadedModule {
            manifest,
            engine: self.engine.clone(),
            pre,
            shared: Arc::clone(&self.shared),
            budget_mib: self.limits.memory_budget_mib,
        })
    }
}

/// A module ready to run: manifest checked, code compiled and linked.
pub struct LoadedModule {
    manifest: Manifest,
    engine: Engine,
    pre: InstancePre<Sandbox>,
    shared: Arc<Shared>,
    budget_mib: u64,
}

impl fmt::Debug for LoadedModule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LoadedModule")
            .field("id", &self.manifest.id)
            .field("version", &self.manifest.version)
            .finish_non_exhaustive()
    }
}

/// What a successful run gives back.
#[derive(Debug, Clone)]
pub struct RunOutput {
    /// The returned document after [`revalidate`]: the core's rewrite, not
    /// the module's bytes.
    pub document: Vec<u8>,
    /// Why the module's document needed a reconstruction before it could
    /// be rewritten, when it did.
    pub reconstructed: Option<fyp_core::Error>,
    /// What the module wrote on its standard error (first 64 KiB).
    pub diagnostics: String,
}

/// What the store holds when `_start` is over.
struct Finished {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    exit: Option<i32>,
    /// The budget the answer holds, until the run is over.
    answer: Held,
}

/// The manifest's limits in the units the runtime counts.
struct RunLimits {
    timeout: Duration,
    memory: usize,
    output: usize,
}

impl RunLimits {
    fn of(limits: &Limits) -> RunLimits {
        let bytes = |mib: u64| {
            usize::try_from(mib.saturating_mul(MIB).min(WASM32_MAX)).unwrap_or(usize::MAX)
        };
        RunLimits {
            timeout: Duration::from_millis(limits.timeout_ms),
            memory: bytes(limits.memory_mib),
            output: bytes(limits.max_output_mib),
        }
    }
}

impl LoadedModule {
    /// The module's manifest.
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// Run `action` on `documents` with `params`. Everything the manifest
    /// declares is checked before the module starts (action, number of
    /// documents, parameters, `read_document`); the limits apply while it
    /// runs; the returned document is re-validated after.
    pub fn run(
        &self,
        action: &str,
        params: &BTreeMap<String, ParamValue>,
        documents: &[&[u8]],
    ) -> Result<RunOutput, HostError> {
        let module = || self.manifest.id.clone();
        let spec = self
            .manifest
            .actions
            .iter()
            .find(|a| a.id == action)
            .ok_or_else(|| HostError::UnknownAction {
                module: module(),
                action: action.to_string(),
            })?;
        if usize::try_from(spec.min_inputs).map_or(true, |min| documents.len() < min) {
            return Err(HostError::NotEnoughInputs {
                module: module(),
                action: action.to_string(),
                min: spec.min_inputs,
                given: documents.len(),
            });
        }
        check_params(spec, params).map_err(|message| HostError::BadParameter {
            module: module(),
            action: action.to_string(),
            message,
        })?;
        if !documents.is_empty() {
            self.require(&Permission::ReadDocument)?;
        }
        // Held until the answer is re-validated: that work is bounded by
        // the number of runs, not by the budget.
        let _slot = self.shared.enter();
        let request = exchange::encode_request(action, params, documents)
            .map_err(|e| HostError::Internal(format!("cannot encode the request: {e}")))?;
        let limits = RunLimits::of(&self.manifest.limits);
        // `_answer` keeps the answer's share of the budget to the end.
        let Finished {
            stdout,
            stderr,
            exit,
            answer: _answer,
        } = self.execute(request, &limits)?;
        let diagnostics = diagnostics(&stderr);
        let wrote = !stdout.is_empty();
        // Decoded in place: a copy would double the largest allocation a
        // module controls.
        let answer = Response::decode_owned(stdout);
        match (answer, exit.filter(|&code| code != 0)) {
            (Ok(Response::Error(message)), _) => Err(HostError::ModuleFailed {
                module: module(),
                message: inert::lines(&message, inert::MAX_MESSAGE),
            }),
            (Ok(Response::Document(bytes)), None) => self.accept(&bytes, &limits, diagnostics),
            (_, Some(code)) => Err(HostError::Exited {
                module: module(),
                code,
                diagnostics,
            }),
            (Err(_), None) if !wrote => Err(HostError::BadResponse {
                module: module(),
                message: "ended without writing an answer".into(),
                diagnostics,
            }),
            (Err(e), None) => Err(HostError::BadResponse {
                module: module(),
                message: format!("unreadable answer: {e}"),
                diagnostics,
            }),
        }
    }

    fn require(&self, permission: &Permission) -> Result<(), HostError> {
        if self.manifest.permissions.contains(permission) {
            Ok(())
        } else {
            Err(HostError::PermissionNotDeclared {
                module: self.manifest.id.clone(),
                permission: permission_name(permission),
            })
        }
    }

    fn accept(
        &self,
        bytes: &[u8],
        limits: &RunLimits,
        diagnostics: String,
    ) -> Result<RunOutput, HostError> {
        self.require(&Permission::WriteDocument)?;
        if bytes.len() > limits.output {
            return Err(HostError::OutputTooLarge {
                module: self.manifest.id.clone(),
                limit_mib: self.manifest.limits.max_output_mib,
            });
        }
        // Re-validation cannot be interrupted: what it may take is taken
        // from the budget before it starts.
        let mut revalidation = Held::new(&self.shared);
        if !revalidation.grow(bytes.len().saturating_mul(REVALIDATION_FACTOR)) {
            return Err(HostError::HostMemoryExhausted {
                module: self.manifest.id.clone(),
                budget_mib: self.budget_mib,
            });
        }
        let (document, reconstructed) =
            revalidate(bytes).map_err(|reason| HostError::Rejected {
                module: self.manifest.id.clone(),
                reason,
            })?;
        Ok(RunOutput {
            document,
            reconstructed,
            diagnostics,
        })
    }

    /// Run `_start` on its own thread, with the epoch ticker beside it.
    fn execute(&self, stdin: Vec<u8>, limits: &RunLimits) -> Result<Finished, HostError> {
        let (stop_ticker, ticks) = mpsc::channel::<()>();
        thread::scope(|scope| {
            let engine = self.engine.clone();
            let ticker = thread::Builder::new()
                .name("fyp-module-epoch".into())
                .spawn_scoped(scope, move || {
                    while let Err(RecvTimeoutError::Timeout) = ticks.recv_timeout(EPOCH_TICK) {
                        engine.increment_epoch();
                    }
                })
                .map_err(|e| HostError::Internal(format!("cannot start the epoch thread: {e}")))?;
            let result = thread::Builder::new()
                .name("fyp-module".into())
                .stack_size(RUN_THREAD_STACK)
                .spawn_scoped(scope, move || self.start(stdin, limits))
                .map_err(|e| HostError::Internal(format!("cannot start the module thread: {e}")))
                .and_then(|worker| {
                    worker.join().unwrap_or_else(|_| {
                        Err(HostError::Internal("the module thread panicked".into()))
                    })
                });
            let _ = stop_ticker.send(());
            let _ = ticker.join();
            result
        })
    }

    fn start(&self, stdin: Vec<u8>, limits: &RunLimits) -> Result<Finished, HostError> {
        let mut store = Store::new(
            &self.engine,
            Sandbox::new(
                stdin,
                limits.output.saturating_add(ANSWER_OVERHEAD),
                limits.memory,
                &self.shared,
            ),
        );
        store.limiter(|sandbox| sandbox);
        // The deadline is checked at each tick rather than set as a number
        // of ticks: other runs on the same engine tick it too.
        let (started, timeout) = (Instant::now(), limits.timeout);
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(move |_| {
            if started.elapsed() >= timeout {
                Err(wasmtime::Error::new(Stop::Timeout))
            } else {
                Ok(UpdateDeadline::Continue(1))
            }
        });
        let outcome = match self.pre.instantiate(&mut store) {
            Ok(instance) => match instance.get_typed_func::<(), ()>(&mut store, "_start") {
                Ok(start) => start.call(&mut store, ()),
                Err(e) => Err(e),
            },
            Err(e) => Err(e),
        };
        let exit = match outcome {
            Ok(()) => None,
            Err(error) => match error.downcast_ref::<Stop>() {
                Some(Stop::Exit(code)) => Some(*code),
                _ => return Err(self.classify(&error, &store.data().stderr)),
            },
        };
        // The store, and with it the module's memory, is gone here: only
        // the answer keeps its share of the budget.
        let (stdout, stderr, answer) = store.into_data().finish();
        Ok(Finished {
            stdout,
            stderr,
            exit,
            answer,
        })
    }

    fn classify(&self, error: &wasmtime::Error, stderr: &[u8]) -> HostError {
        let module = self.manifest.id.clone();
        let limits = &self.manifest.limits;
        let diagnostics = diagnostics(stderr);
        match error.downcast_ref::<Stop>() {
            Some(Stop::Timeout) => HostError::Timeout {
                module,
                limit_ms: limits.timeout_ms,
            },
            Some(Stop::Memory) => HostError::MemoryExceeded {
                module,
                limit_mib: limits.memory_mib,
            },
            Some(Stop::HostMemory) => HostError::HostMemoryExhausted {
                module,
                budget_mib: self.budget_mib,
            },
            Some(Stop::Output) => HostError::OutputTooLarge {
                module,
                limit_mib: limits.max_output_mib,
            },
            Some(Stop::Denied(import)) => HostError::CapabilityDenied {
                module,
                import: inert::line(import),
            },
            Some(Stop::NoMemory) => HostError::BadModule {
                module,
                message: "exports no memory".into(),
            },
            Some(Stop::Exit(code)) => HostError::Exited {
                module,
                code: *code,
                diagnostics,
            },
            // A backtrace quotes the names of the module's functions.
            None => HostError::Trapped {
                module,
                message: inert::lines(
                    &match error.downcast_ref::<Trap>() {
                        Some(trap) => trap.to_string(),
                        None => format!("{error:#}"),
                    },
                    inert::MAX_DIAGNOSTICS,
                ),
                diagnostics,
            },
        }
    }
}

/// The module's standard error as a person may read it.
fn diagnostics(stderr: &[u8]) -> String {
    inert::lines(&String::from_utf8_lossy(stderr), inert::MAX_DIAGNOSTICS)
}

/// The host's gate on every document a module returns (ADR 0003, point 3).
///
/// The bytes are opened by [`Document::open`], which reconstructs the
/// cross-reference table when it is unusable, then rewritten by the core's
/// writer. Only that rewrite is handed on: an object the parser cannot
/// read, a stray byte, an extra update section never survive it. The
/// rewrite must reopen without repair and have at least one page.
///
/// Returns the rewritten bytes and, when the given document needed a
/// reconstruction, why.
pub fn revalidate(bytes: &[u8]) -> Result<(Vec<u8>, Option<fyp_core::Error>), fyp_core::Error> {
    revalidate_with(bytes, rewrite)
}

/// The core's rewrite of `doc`. A numbering too sparse for a classic
/// table still has a conformant form: a cross-reference stream.
fn rewrite(doc: &Document<'_>) -> fyp_core::Result<Vec<u8>> {
    let version = doc.version();
    match Writer::new(version).write(doc) {
        Ok(written) => Ok(written),
        Err(first) => Writer::new(version)
            .xref_style(XrefStyle::Stream)
            .write(doc)
            .map_err(|_| first),
    }
}

/// [`revalidate`] with the rewrite given: the tests hand it a faulty
/// writer, to show that the gate stops what such a writer produces.
fn revalidate_with(
    bytes: &[u8],
    rewrite: impl FnOnce(&Document<'_>) -> fyp_core::Result<Vec<u8>>,
) -> Result<(Vec<u8>, Option<fyp_core::Error>), fyp_core::Error> {
    let doc = Document::open(bytes)?;
    has_pages(&doc)?;
    let written = rewrite(&doc)?;
    let check = Document::open(&written)?;
    sound(&check)?;
    has_pages(&check)?;
    Ok((written, doc.reconstructed().cloned()))
}

/// The rewrite opens as written: no reconstruction, and a `startxref`
/// that points at its cross-reference section (ISO 32000-2, 7.5.5), not
/// one the reader had to look for nearby.
fn sound(check: &Document<'_>) -> fyp_core::Result<()> {
    if let Some(reason) = check.reconstructed() {
        return Err(fyp_core::Error::BadStructure {
            message: format!("the rewritten document needs repair: {reason}"),
        });
    }
    if let Some(at) = check.relocated_startxref() {
        return Err(fyp_core::Error::BadStructure {
            message: format!(
                "the rewritten document is not sound: its startxref misses the cross-reference section, found at byte {at}"
            ),
        });
    }
    Ok(())
}

fn has_pages(doc: &Document<'_>) -> fyp_core::Result<()> {
    match doc.page_count()? {
        0 => Err(fyp_core::Error::BadStructure {
            message: "the document has no page".into(),
        }),
        _ => Ok(()),
    }
}

/// A WASI command: `_start` taking and returning nothing, one exported
/// memory, not shared (the memory limiter does not see shared memories).
fn check_exports(module: &Module) -> Result<(), String> {
    let mut start = false;
    let mut memory = false;
    for export in module.exports() {
        match (export.name(), export.ty()) {
            ("_start", ExternType::Func(ty)) => {
                start = ty.params().next().is_none() && ty.results().next().is_none();
            }
            ("memory", ExternType::Memory(ty)) => {
                if ty.is_shared() {
                    return Err("exports a shared memory, which the sandbox refuses".into());
                }
                memory = true;
            }
            _ => {}
        }
    }
    match (start, memory) {
        (true, true) => Ok(()),
        (false, _) => Err("no `_start() -> ()` export: not a WASI command".into()),
        (true, false) => Err("no `memory` export".into()),
    }
}

/// Every parameter given is declared, of its kind, within its bounds, and
/// every required one is given.
fn check_params(action: &Action, params: &BTreeMap<String, ParamValue>) -> Result<(), String> {
    for (name, value) in params {
        let Some(spec) = action.params.iter().find(|p| &p.id == name) else {
            return Err(format!("unknown parameter `{name}`"));
        };
        if value.kind() != spec.kind {
            return Err(format!(
                "parameter `{name}` is {}, not {}",
                spec.kind,
                value.kind()
            ));
        }
        if let ParamValue::Integer(n) = value {
            if spec.min.is_some_and(|min| *n < min) || spec.max.is_some_and(|max| *n > max) {
                return Err(format!("parameter `{name}` = {n} is out of its bounds"));
            }
        }
    }
    match action
        .params
        .iter()
        .find(|p| p.required && !params.contains_key(&p.id))
    {
        Some(missing) => Err(format!("missing required parameter `{}`", missing.id)),
        None => Ok(()),
    }
}

/// A permission as manifests spell it.
fn permission_name(permission: &Permission) -> String {
    match permission {
        Permission::ReadDocument => "read_document".into(),
        Permission::WriteDocument => "write_document".into(),
        Permission::ReadDir => "read_dir".into(),
        Permission::WriteDir => "write_dir".into(),
        Permission::Network { hosts } => format!("network ({})", hosts.join(", ")),
        Permission::Subprocess { program } => format!("subprocess ({program})"),
    }
}

/// What `compile` returns, or `None` if it panics. Cranelift meets some of
/// its own limits with a panic: one that a module causes is a refusal of
/// that module, not the end of the caller.
///
/// The engine outlives the panic. What a compilation changes in it is its
/// registry of types, under a lock Wasmtime does not hold while Cranelift
/// runs: it is never left half written.
fn contained<T>(compile: impl FnOnce() -> T) -> Option<T> {
    panic::catch_unwind(AssertUnwindSafe(compile)).ok()
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn a_compiler_that_panics_refuses_the_module_and_leaves_the_host_usable() {
        let host = Host::new().unwrap();
        let wasm = wat::parse_str(HOLDING).unwrap();
        let panicked = contained(|| -> Module {
            let _module = Module::from_binary(&host.engine, &wasm).unwrap();
            panic!("as Cranelift does past one of its limits")
        });
        assert!(panicked.is_none());
        let compiled = contained(|| Module::from_binary(&host.engine, &wasm));
        assert!(compiled.unwrap().is_ok());
    }

    const PAGE: usize = 65536;

    /// Grows to 641 pages (about 40 MiB), then spins until its time limit.
    const HOLDING: &str = r#"(module (memory (export "memory") 1)
      (func (export "_start") (drop (memory.grow (i32.const 640))) (loop $spin (br $spin))))"#;

    /// Grows the same, then exits with 7.
    const GROWING: &str = r#"(module
      (import "wasi_snapshot_preview1" "proc_exit" (func $exit (param i32)))
      (memory (export "memory") 1)
      (func (export "_start") (drop (memory.grow (i32.const 640))) (call $exit (i32.const 7))))"#;

    fn module(host: &Host, timeout_ms: u64, wat: &str) -> LoadedModule {
        let manifest = Manifest::from_toml(&format!(
            r#"
id = "org.example.budget"
name = "Budget"
version = "0.0.1"
api_version = "{}"
license = "AGPL-3.0-or-later"
source = ""
runtime = "wasm"
permissions = [{{ kind = "read_document" }}, {{ kind = "write_document" }}]

[limits]
timeout_ms = {timeout_ms}
memory_mib = 48
max_output_mib = 4

[[actions]]
id = "run"
label = "Run"
category = "process"
min_inputs = 0
"#,
            fyp_plugin_api::API_VERSION
        ))
        .unwrap();
        host.load_bytes(manifest, &wat::parse_str(wat).unwrap())
            .unwrap()
    }

    fn run(module: &LoadedModule) -> Result<RunOutput, HostError> {
        module.run("run", &BTreeMap::new(), &[])
    }

    /// The gate of [`revalidate`] refuses a rewrite whose `startxref`
    /// misses its section by a few bytes, which the reader tolerates
    /// without a reconstruction: `startxref-off.pdf` is such a file. The
    /// same document as the core's writer gives it passes.
    #[test]
    fn the_gate_refuses_a_document_whose_startxref_was_relocated() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/startxref-off.pdf"
        );
        let bytes = std::fs::read(path).unwrap();
        let doc = Document::open(&bytes).unwrap();
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(doc.relocated_startxref(), Some(209));
        let refusal = sound(&doc).unwrap_err().to_string();
        assert!(refusal.contains("not sound"), "{refusal}");
        assert!(refusal.contains("byte 209"), "{refusal}");
        // A writer that moves `startxref` by a few bytes: `revalidate`
        // refuses what it writes.
        let minimal = std::fs::read(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/minimal.pdf"
        ))
        .unwrap();
        let faulty = |doc: &Document<'_>| {
            let mut written = rewrite(doc)?;
            let key = b"startxref\n";
            let at = written.windows(key.len()).rposition(|w| w == key).unwrap() + key.len();
            let end = at + written[at..].iter().position(|&b| b == b'\n').unwrap();
            let offset: usize = std::str::from_utf8(&written[at..end])
                .unwrap()
                .parse()
                .unwrap();
            let moved = format!("{:0width$}", offset - 4, width = end - at);
            written.splice(at..end, moved.into_bytes());
            Ok(written)
        };
        let refusal = revalidate_with(&minimal, faulty).unwrap_err().to_string();
        assert!(refusal.contains("not sound"), "{refusal}");
        assert!(revalidate_with(&minimal, rewrite).is_ok());
        let (written, reconstructed) = revalidate(&bytes).unwrap();
        assert_eq!(reconstructed, None);
        let reread = Document::open(&written).unwrap();
        assert_eq!(reread.relocated_startxref(), None);
        assert!(sound(&reread).is_ok());
    }

    /// Two modules of one host, the second loaded through a clone, each
    /// within the budget alone (40 of 64 MiB) but not together.
    ///
    /// Nothing here depends on how fast the machine is. The test waits
    /// until the budget shows the first module's growth, then runs the
    /// second. Its refusal is required only when the first module's share
    /// is still held once the second has ended: taken before it started,
    /// held after it ended, and a module grows only once, so it was held
    /// throughout. When the first module's time limit ran out in between,
    /// the attempt proves nothing and starts over with a longer limit. A
    /// slow machine costs attempts, never a false failure.
    #[test]
    fn the_memory_budget_is_shared_by_the_runs_of_a_host() {
        let host = Host::with_limits(HostLimits {
            memory_budget_mib: 64,
            max_concurrent_runs: 4,
            ..HostLimits::default()
        })
        .unwrap();
        let growing = module(&host.clone(), 60_000, GROWING);
        let grown = 641 * PAGE;

        // Alone, the second module gets its 40 MiB, and gives them back.
        assert!(matches!(
            run(&growing),
            Err(HostError::Exited { code: 7, .. })
        ));
        assert_eq!(growing.shared.held(), 0);

        let mut proven = false;
        for timeout_ms in [2_000, 4_000, 8_000, 16_000] {
            let holding = module(&host, timeout_ms, HOLDING);
            let budget = Arc::clone(&holding.shared);
            thread::scope(|s| {
                let first = s.spawn(|| run(&holding));
                while budget.held() < grown && !first.is_finished() {
                    thread::sleep(Duration::from_millis(1));
                }
                if budget.held() < grown {
                    // Its time ran out before it could even grow: a slow
                    // start proves nothing. Any other end is a failure.
                    match first.join().unwrap() {
                        Err(HostError::Timeout { .. }) => {
                            eprintln!(
                                "{timeout_ms} ms ran out before the first module grew: again"
                            );
                            return;
                        }
                        other => panic!("the first module ended without growing: {other:?}"),
                    }
                }
                let second = run(&growing);
                let held_throughout = budget.held() >= grown;
                let first = first.join().unwrap();
                assert!(matches!(first, Err(HostError::Timeout { .. })), "{first:?}");
                if held_throughout {
                    assert!(
                        matches!(
                            second,
                            Err(HostError::HostMemoryExhausted { budget_mib: 64, .. })
                        ),
                        "the second module ran while the first held its share: {second:?}"
                    );
                    proven = true;
                    eprintln!("shared budget proven with a first module of {timeout_ms} ms");
                } else {
                    eprintln!(
                        "{timeout_ms} ms ran out during the second run: nothing proven, again"
                    );
                }
            });
            // Given back when the first run ended, whatever it proved.
            assert_eq!(budget.held(), 0);
            if proven {
                break;
            }
        }
        assert!(
            proven,
            "the first module never held its share throughout a run of the second"
        );
        assert!(matches!(
            run(&growing),
            Err(HostError::Exited { code: 7, .. })
        ));
    }
}
