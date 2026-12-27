//! `fyp-host` — discovers, checks and runs modules.
//!
//! - [`discover`] finds `*/manifest.toml` and validates each manifest
//!   before any code is read.
//! - [`Host::load`] refuses a module that the key of the project did not
//!   sign, unless its caller asked for the developer mode
//!   ([`Host::accept_unsigned`]).
//! - It refuses a `module.wasm` whose shape could cost too much
//!   to compile, compiles it and links it against the few WASI functions
//!   the host implements itself; every other import becomes a trap naming
//!   it.
//! - [`LoadedModule::run`] runs one action under the manifest's limits
//!   (time, memory, output size) and passes the returned document through
//!   [`revalidate`] before anyone sees it.
//!
//! The security model is ADR 0003 (`docs/adr/0003-securite-modules.md`).

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod budget;
mod inert;
mod sandbox;
mod shape;
mod signature;
mod wasi;

#[cfg(feature = "fuzzing")]
#[doc(hidden)]
pub use wasi::fuzzing;

pub use fyp_plugin_api::exchange::ParamValue;
pub use sandbox::{revalidate, Host, HostLimits, LoadedModule, RunOutput, MODULE_FILE};
pub use signature::{SignatureProblem, SIGNATURE_FILE};

use fyp_plugin_api::{Manifest, ManifestError};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Largest `manifest.toml` the host reads. It is read before anything
/// else is checked: a real manifest is a few KiB.
pub const MAX_MANIFEST_BYTES: u64 = 1 << 20;

/// A module found on disk whose manifest passed static validation. Nothing
/// says yet who made it: its identifier is only what it calls itself, until
/// [`Host::load`] or [`DiscoveredModule::check_signature`] has checked its
/// signature.
#[derive(Debug, Clone)]
pub struct DiscoveredModule {
    /// Directory containing `manifest.toml`.
    pub dir: PathBuf,
    /// Parsed manifest.
    pub manifest: Manifest,
}

/// Errors while discovering, loading or running a module. None of them
/// leaves the host in a bad state: the run is over, the documents given
/// to it are untouched.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// Filesystem error.
    #[error("io error at {}: {source}", path.display())]
    Io {
        /// Path involved.
        path: PathBuf,
        /// Underlying error.
        #[source]
        source: std::io::Error,
    },
    /// Manifest rejected.
    #[error("{}: {source}", path.display())]
    Manifest {
        /// Path to the manifest.
        path: PathBuf,
        /// Why.
        #[source]
        source: ManifestError,
    },
    /// Several modules of one directory declare the same identifier. None
    /// of them is loaded: picking one would let a directory listing decide
    /// which code answers to that name.
    #[error("{} modules declare the identifier {id}, none is loaded: {}", dirs.len(), display_dirs(dirs))]
    DuplicateId {
        /// The identifier.
        id: String,
        /// Directories of the modules declaring it.
        dirs: Vec<PathBuf>,
    },
    /// The key of the project did not sign the module, and the host is not
    /// in developer mode ([`Host::accept_unsigned`]). None of its code was
    /// compiled.
    #[error("module {module} refused: {problem}")]
    Unsigned {
        /// Identifier the module gives itself.
        module: String,
        /// Why it does not count as signed.
        problem: SignatureProblem,
    },
    /// The WebAssembly engine could not be configured.
    #[error("cannot start the WebAssembly engine: {0}")]
    Engine(String),
    /// Code the sandbox does not run: not WebAssembly, too large, no
    /// `_start` or `memory` export, a shared memory, an import that is not
    /// a function or does not match the WASI function of that name.
    #[error("module {module} refused: {message}")]
    BadModule {
        /// Module identifier.
        module: String,
        /// Why.
        message: String,
    },
    /// Code whose shape could take the compiler minutes or gigabytes:
    /// refused before any of it is compiled.
    #[error("module {module} refused: too complex to compile, {limit}: {value}, above the {ceiling} this host allows")]
    ModuleTooComplex {
        /// Module identifier.
        module: String,
        /// What is counted, in words.
        limit: &'static str,
        /// The count when the host stopped counting.
        value: u64,
        /// What the host allows.
        ceiling: u64,
    },
    /// The manifest asks for a permission this host cannot grant yet.
    #[error(
        "module {module} asks for the permission {permission}, which this host cannot grant yet"
    )]
    PermissionUnavailable {
        /// Module identifier.
        module: String,
        /// The permission, as written in manifests.
        permission: String,
    },
    /// The run needs a permission the manifest does not declare.
    #[error("module {module} does not declare the permission {permission} this run needs")]
    PermissionNotDeclared {
        /// Module identifier.
        module: String,
        /// The permission, as written in manifests.
        permission: String,
    },
    /// The manifest has no such action.
    #[error("module {module} has no action `{action}`")]
    UnknownAction {
        /// Module identifier.
        module: String,
        /// The action asked for.
        action: String,
    },
    /// Fewer documents than the action's `min_inputs`.
    #[error("action `{action}` of {module} needs at least {min} document(s), {given} given")]
    NotEnoughInputs {
        /// Module identifier.
        module: String,
        /// The action.
        action: String,
        /// Its `min_inputs`.
        min: u32,
        /// Documents given.
        given: usize,
    },
    /// A parameter the action does not declare, of the wrong kind, out of
    /// bounds, or a required one missing. Checked before the module starts.
    #[error("action `{action}` of {module}: {message}")]
    BadParameter {
        /// Module identifier.
        module: String,
        /// The action.
        action: String,
        /// What is wrong.
        message: String,
    },
    /// The manifest declares a limit above what this host allows
    /// ([`HostLimits`]). Refused at load.
    #[error("module {module} declares {limit} = {declared}, above the {ceiling} this host allows")]
    LimitAboveCeiling {
        /// Module identifier.
        module: String,
        /// The limit, as manifests spell it.
        limit: &'static str,
        /// What the manifest declares.
        declared: u64,
        /// What the host allows.
        ceiling: u64,
    },
    /// The modules running together used up the host's memory budget
    /// ([`HostLimits::memory_budget_mib`]): the module was stopped when it
    /// asked for more. Running it again later may succeed.
    #[error("module {module} stopped: the modules running together used up the host's memory budget of {budget_mib} MiB")]
    HostMemoryExhausted {
        /// Module identifier.
        module: String,
        /// The budget.
        budget_mib: u64,
    },
    /// The module ran past its `timeout_ms` and was stopped.
    #[error("module {module} stopped: over its time limit of {limit_ms} ms")]
    Timeout {
        /// Module identifier.
        module: String,
        /// The limit.
        limit_ms: u64,
    },
    /// The module asked for more memory than its `memory_mib`.
    #[error("module {module} stopped: over its memory limit of {limit_mib} MiB")]
    MemoryExceeded {
        /// Module identifier.
        module: String,
        /// The limit.
        limit_mib: u64,
    },
    /// The module wrote more than its `max_output_mib`.
    #[error("module {module} stopped: its answer is over the output limit of {limit_mib} MiB")]
    OutputTooLarge {
        /// Module identifier.
        module: String,
        /// The limit.
        limit_mib: u64,
    },
    /// The module called a function the host does not grant: a WASI
    /// primitive outside the sandbox's set (files, sockets, clock, sleep)
    /// or any import of another namespace.
    #[error("module {module} stopped: it called {import}, which its permissions do not grant")]
    CapabilityDenied {
        /// Module identifier.
        module: String,
        /// `namespace::function` of the import.
        import: String,
    },
    /// The module trapped: panic, stack overflow, out-of-bounds access,
    /// unreachable code.
    #[error("module {module} stopped: {message}{}", stderr_suffix(.diagnostics))]
    Trapped {
        /// Module identifier.
        module: String,
        /// The trap.
        message: String,
        /// What the module wrote on its standard error.
        diagnostics: String,
    },
    /// The module exited with a non-zero code without a usable answer.
    #[error("module {module} exited with code {code} without an answer{}", stderr_suffix(.diagnostics))]
    Exited {
        /// Module identifier.
        module: String,
        /// Its exit code.
        code: i32,
        /// What the module wrote on its standard error.
        diagnostics: String,
    },
    /// The module's standard output is not an answer.
    #[error("module {module}: {message}{}", stderr_suffix(.diagnostics))]
    BadResponse {
        /// Module identifier.
        module: String,
        /// What is wrong with it.
        message: String,
        /// What the module wrote on its standard error.
        diagnostics: String,
    },
    /// The module answered with an error message.
    #[error("module {module} failed: {message}")]
    ModuleFailed {
        /// Module identifier.
        module: String,
        /// Its message.
        message: String,
    },
    /// The document returned by the module did not pass re-validation.
    #[error("document returned by {module} rejected at re-validation: {reason}")]
    Rejected {
        /// Module identifier.
        module: String,
        /// What the core found.
        #[source]
        reason: fyp_core::Error,
    },
    /// The host itself failed (a thread could not start).
    #[error("host failure: {0}")]
    Internal(String),
}

fn display_dirs(dirs: &[PathBuf]) -> String {
    dirs.iter()
        .map(|d| d.display().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn stderr_suffix(diagnostics: &str) -> String {
    let trimmed = diagnostics.trim();
    if trimmed.is_empty() {
        String::new()
    } else {
        format!(" (stderr: {trimmed})")
    }
}

/// Scan `root` for `*/manifest.toml`, validate each, and return the accepted
/// modules. Rejected modules are returned as errors so the UI can explain
/// why they are not loaded — silently dropping them would hide problems.
///
/// Identifiers are unique in the result: modules sharing one are all
/// refused ([`HostError::DuplicateId`]). A caller combining several roots
/// must check the same across them.
///
/// Signatures are not checked here: an unsigned module is found like any
/// other, and refused by [`Host::load`].
pub fn discover(root: &Path) -> (Vec<DiscoveredModule>, Vec<HostError>) {
    let mut ok = Vec::new();
    let mut errors = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(e) => e,
        Err(source) => {
            errors.push(HostError::Io {
                path: root.to_path_buf(),
                source,
            });
            return (ok, errors);
        }
    };
    for entry in entries.flatten() {
        let dir = entry.path();
        let manifest_path = dir.join("manifest.toml");
        if !manifest_path.is_file() {
            continue;
        }
        let text = match read_manifest(&manifest_path) {
            Ok(t) => t,
            Err(e) => {
                errors.push(e);
                continue;
            }
        };
        let manifest = match Manifest::from_toml(&text)
            .and_then(|m| m.validate(false).map(|()| m))
            .and_then(|m| inert::check_manifest(&m).map(|()| m))
        {
            Ok(m) => m,
            Err(source) => {
                errors.push(HostError::Manifest {
                    path: manifest_path,
                    source: inert::manifest_error(source),
                });
                continue;
            }
        };
        ok.push(DiscoveredModule { dir, manifest });
    }
    ok.sort_by(|a, b| a.manifest.id.cmp(&b.manifest.id).then(a.dir.cmp(&b.dir)));
    let mut unique: Vec<DiscoveredModule> = Vec::with_capacity(ok.len());
    let mut modules = ok.into_iter().peekable();
    while let Some(first) = modules.next() {
        let mut dirs = Vec::new();
        while let Some(same) = modules.next_if(|m| m.manifest.id == first.manifest.id) {
            dirs.push(same.dir);
        }
        if dirs.is_empty() {
            unique.push(first);
        } else {
            dirs.insert(0, first.dir);
            errors.push(HostError::DuplicateId {
                id: first.manifest.id,
                dirs,
            });
        }
    }
    (unique, errors)
}

/// The text of `manifest.toml`, refused past [`MAX_MANIFEST_BYTES`] without reading on.
fn read_manifest(path: &Path) -> Result<String, HostError> {
    let io = |source| HostError::Io {
        path: path.to_path_buf(),
        source,
    };
    let invalid = |message: String| HostError::Manifest {
        path: path.to_path_buf(),
        source: ManifestError::Invalid(message),
    };
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(io)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(io)?;
    if u64::try_from(bytes.len()).map_or(true, |n| n > MAX_MANIFEST_BYTES) {
        return Err(invalid(format!(
            "larger than the {} KiB the host reads",
            MAX_MANIFEST_BYTES >> 10
        )));
    }
    String::from_utf8(bytes).map_err(|_| invalid("not UTF-8".into()))
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn discovers_in_repo_plugins() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins");
        let (found, errors) = discover(&root);
        assert!(errors.is_empty(), "{errors:?}");
        assert!(found
            .iter()
            .any(|m| m.manifest.id == "org.fouryoupdf.merge"));
    }
}
