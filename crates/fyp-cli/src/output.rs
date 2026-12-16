//! Writing a file the user named: never half written, never replaced
//! without `--force`.
//!
//! The bytes go to a temporary file of the same directory, its name
//! starting with a dot (which hides it on Unix, not under Windows), are
//! flushed to the disk (`sync_all`), then take the name of the target in a
//! single step. Until that step the target keeps its old bytes; after it,
//! it holds the new ones whole. A failure on the way removes the
//! temporary file and leaves the target as it was.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Refuse `path` when it exists and `force` is not given: the refusal
/// names the file and the option. Checked before an operation starts, so
/// that nothing is computed for nothing, and again when the file is
/// written.
pub fn ensure_writable(path: &Path, force: bool) -> anyhow::Result<()> {
    if !force && path.symlink_metadata().is_ok() {
        anyhow::bail!(already_exists(path));
    }
    Ok(())
}

fn already_exists(path: &Path) -> String {
    format!(
        "{} existe déjà : rien n'a été écrit (--force pour le remplacer)",
        path.display()
    )
}

/// Write `bytes` to `path` as the module documentation says. Without
/// `force`, an existing `path` is refused, even one that appears while
/// the bytes are being written.
pub fn write_atomic(path: &Path, bytes: &[u8], force: bool) -> anyhow::Result<()> {
    write_with(path, bytes, force, |file, bytes| file.write_all(bytes))
}

/// [`write_atomic`], with the step that fills the temporary file given:
/// the tests make it fail half way, as a full disk would.
fn write_with(
    path: &Path,
    bytes: &[u8],
    force: bool,
    fill: impl FnOnce(&mut File, &[u8]) -> io::Result<()>,
) -> anyhow::Result<()> {
    ensure_writable(path, force)?;
    // A link given as the target is followed: the file it leads to is
    // replaced, and the link stays a link. A link that leads nowhere is
    // refused rather than replaced by a file.
    let typed = path;
    let resolved;
    let path = match path.symlink_metadata() {
        Ok(meta) if meta.file_type().is_symlink() => {
            resolved = std::fs::canonicalize(path).map_err(|e| {
                anyhow::anyhow!(
                    "{} : lien symbolique sans cible ({e}) ; rien n'a été écrit",
                    path.display()
                )
            })?;
            resolved.as_path()
        }
        _ => path,
    };
    let previous = std::fs::metadata(path).ok();
    let existed = previous.is_some();
    let temporary = temporary_path(path);
    let result = (|| -> Result<(), Failure> {
        let mut file = open_temporary(&temporary, previous.as_ref())?;
        // The replaced file's permissions carry over exactly (a file
        // readable by its owner only stays so), before the first byte:
        // the umask may have narrowed them at creation. Under Windows they
        // are only the read-only attribute, set once the new file has its
        // name (`settle_replacing`).
        #[cfg(unix)]
        if let Some(previous) = &previous {
            file.set_permissions(carried_permissions(previous))?;
        }
        fill(&mut file, bytes)?;
        file.sync_all()?;
        drop(file);
        if force {
            settle_replacing(&temporary, path, previous.as_ref())?;
        } else {
            settle_without_replacing(&temporary, path)?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            sync_directory(path);
            Ok(())
        }
        Err(failure) => {
            // Gone already when the last step succeeded half way (link
            // made, temporary not removed): nothing to do then.
            let _ = std::fs::remove_file(&temporary);
            match failure {
                Failure::Exists => anyhow::bail!(already_exists(typed)),
                Failure::Io(e) => anyhow::bail!(
                    "{} : écriture impossible ({e}) ; {}",
                    typed.display(),
                    if existed {
                        "le fichier existant n'a pas été modifié"
                    } else {
                        "aucun fichier n'a été créé"
                    }
                ),
            }
        }
    }
}

/// The permissions of a replaced file that its replacement takes, on
/// Unix: all of them, except the set-user-ID, set-group-ID and sticky
/// bits, which a document has no use for.
#[cfg(unix)]
fn carried_permissions(previous: &std::fs::Metadata) -> std::fs::Permissions {
    use std::os::unix::fs::PermissionsExt;
    std::fs::Permissions::from_mode(previous.permissions().mode() & 0o777)
}

/// Create the temporary file, new. On Unix, when it replaces a file, it
/// is created with that file's permissions (narrowed by the umask), so
/// that no other account can open it in the instant before they are set
/// exactly: Unix checks permissions when a file is opened, not when it
/// is read.
fn open_temporary(temporary: &Path, previous: Option<&std::fs::Metadata>) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if let Some(previous) = previous {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(carried_permissions(previous).mode());
    }
    #[cfg(not(unix))]
    let _ = previous;
    options.open(temporary)
}

/// Why the temporary file did not take the place of the target.
enum Failure {
    /// The target appeared while it was being written, without `--force`.
    Exists,
    Io(io::Error),
}

impl From<io::Error> for Failure {
    fn from(e: io::Error) -> Failure {
        Failure::Io(e)
    }
}

/// Give `temporary` the name `path`, replacing the file there, which was
/// `previous`. Under Windows a rename does not go over a read-only file:
/// the attribute is taken off the old file just before, put back if the
/// rename fails, and set on the new file after it, so that the file stays
/// read-only as the user left it (the same as app/src/output.rs).
fn settle_replacing(
    temporary: &Path,
    path: &Path,
    previous: Option<&std::fs::Metadata>,
) -> io::Result<()> {
    let read_only = cfg!(windows) && previous.is_some_and(|p| p.permissions().readonly());
    if !read_only {
        return std::fs::rename(temporary, path);
    }
    set_read_only(path, false)?;
    if let Err(e) = std::fs::rename(temporary, path) {
        let _ = set_read_only(path, true);
        return Err(e);
    }
    // The new bytes are in place whatever happens now: a file left
    // writable is not worth an error that would say nothing was written.
    let _ = set_read_only(path, true);
    Ok(())
}

/// Set or clear the read-only attribute of `path`, the other permissions
/// as they are.
fn set_read_only(path: &Path, read_only: bool) -> io::Result<()> {
    let mut permissions = std::fs::metadata(path)?.permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions)
}

/// Give `temporary` the name `path` unless `path` exists. A hard link is
/// made in one step and fails on an existing name; on a file system
/// without hard links (FAT, some network shares), the name is checked
/// once more, then renamed.
fn settle_without_replacing(temporary: &Path, path: &Path) -> Result<(), Failure> {
    match std::fs::hard_link(temporary, path) {
        Ok(()) => {
            // The target is complete already; a temporary left behind
            // would only be clutter.
            let _ = std::fs::remove_file(temporary);
            Ok(())
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(Failure::Exists),
        Err(_) if path.symlink_metadata().is_ok() => Err(Failure::Exists),
        Err(_) => Ok(std::fs::rename(temporary, path)?),
    }
}

/// Characters of the target's name kept in a temporary's name.
const NAME_KEPT: usize = 32;

/// `.<name>.<process>-<counter>.fyp-tmp`, beside `path`, `<name>` cut to
/// [`NAME_KEPT`] characters: hidden by its leading dot where the system
/// hides such names, unique to this process and this write, and in the same
/// directory, so that renaming it does not cross a file system.
fn temporary_path(path: &Path) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    // At most `NAME_KEPT` characters of the target's name, so that the
    // temporary's name stays within the limits of the file system (255
    // bytes on most) whatever the length of the target's.
    let name: String = path
        .file_name()
        .map(|n| n.to_string_lossy().chars().take(NAME_KEPT).collect())
        .unwrap_or_else(|| "sortie".into());
    let hidden = format!(".{name}.{}-{n}.fyp-tmp", std::process::id());
    match path.parent() {
        Some(dir) => dir.join(hidden),
        None => PathBuf::from(hidden),
    }
}

/// Flush the directory entry too, where the system allows it, so that
/// the new name survives a power cut. Best effort: the file is already
/// complete under its name.
fn sync_directory(path: &Path) {
    #[cfg(unix)]
    {
        let dir = match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        if let Ok(dir) = File::open(dir) {
            let _ = dir.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    /// An empty directory of this test, removed by the caller.
    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fyp-output-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Every name in `dir`, sorted.
    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn a_new_file_is_written_whole_and_no_temporary_is_left() {
        let dir = scratch("new");
        let target = dir.join("out.pdf");
        write_atomic(&target, b"%PDF-new", false).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"%PDF-new");
        assert_eq!(names(&dir), ["out.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_existing_file_is_refused_without_force_and_replaced_with_it() {
        let dir = scratch("exists");
        let target = dir.join("out.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        let refusal = write_atomic(&target, b"new bytes", false)
            .unwrap_err()
            .to_string();
        assert!(refusal.contains("out.pdf"), "{refusal}");
        assert!(refusal.contains("--force"), "{refusal}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
        assert_eq!(names(&dir), ["out.pdf"]);
        write_atomic(&target, b"new bytes", true).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new bytes");
        assert_eq!(names(&dir), ["out.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file that appears after the first check, while the bytes are
    /// written, is not replaced either.
    #[test]
    fn a_file_appearing_during_the_write_is_not_replaced_without_force() {
        let dir = scratch("race");
        let target = dir.join("out.pdf");
        let refusal = write_with(&target, b"new bytes", false, |file, bytes| {
            std::fs::write(&target, b"theirs").unwrap();
            file.write_all(bytes)
        })
        .unwrap_err()
        .to_string();
        assert!(refusal.contains("--force"), "{refusal}");
        assert_eq!(std::fs::read(&target).unwrap(), b"theirs");
        assert_eq!(names(&dir), ["out.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The disk fills up half way: the old file keeps every byte, the
    /// temporary file is gone, and the message says the file is intact.
    #[test]
    fn a_write_failing_half_way_leaves_the_old_file_and_no_temporary() {
        let dir = scratch("half");
        let target = dir.join("out.pdf");
        let old: Vec<u8> = (0..=255).cycle().take(10_000).collect();
        std::fs::write(&target, &old).unwrap();
        let new = vec![b'n'; 20_000];
        let message = write_with(&target, &new, true, |file, bytes| {
            file.write_all(&bytes[..bytes.len() / 2])?;
            Err(io::Error::other("no space left on device"))
        })
        .unwrap_err()
        .to_string();
        assert!(message.contains("no space left"), "{message}");
        assert!(message.contains("n'a pas été modifié"), "{message}");
        assert_eq!(std::fs::read(&target).unwrap(), old);
        assert_eq!(names(&dir), ["out.pdf"]);

        // Same failure on a new file: nothing at all is left.
        let fresh = dir.join("fresh.pdf");
        let message = write_with(&fresh, &new, false, |file, bytes| {
            file.write_all(&bytes[..10])?;
            Err(io::Error::other("no space left on device"))
        })
        .unwrap_err()
        .to_string();
        assert!(message.contains("aucun fichier n'a été créé"), "{message}");
        assert_eq!(names(&dir), ["out.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A directory the process may not write into. Root writes anyway on
    /// Linux: the test then has nothing to show and says so.
    #[cfg(unix)]
    #[test]
    fn a_read_only_directory_leaves_the_old_file_and_no_temporary() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("readonly");
        let target = dir.join("out.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o555)).unwrap();
        let probe = dir.join(".probe");
        let enforced = File::create(&probe).is_err();
        let _ = std::fs::remove_file(&probe);
        let result = write_atomic(&target, b"new bytes", true);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        if enforced {
            let message = result.unwrap_err().to_string();
            assert!(message.contains("n'a pas été modifié"), "{message}");
            assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
        } else {
            eprintln!("read-only directory not enforced for this user (root): skipped");
        }
        assert_eq!(names(&dir), ["out.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// `--force` replaces a read-only file too (Martin, 10 December
    /// 2026): forcing means replacing, and the help of the option says
    /// so. The new file keeps the read-only permissions.
    #[cfg(unix)]
    #[test]
    fn force_replaces_a_read_only_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("read-only-file");
        let target = dir.join("locked.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o444)).unwrap();
        assert!(write_atomic(&target, b"new bytes", false).is_err());
        write_atomic(&target, b"new bytes", true).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new bytes");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o444);
        assert_eq!(names(&dir), ["locked.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The same under every system, through the read-only attribute: under
    /// Windows a rename does not go over a read-only file, which `--force`
    /// replaced only once `settle_replacing` took the attribute off.
    #[test]
    fn force_replaces_a_file_with_the_read_only_attribute_which_it_keeps() {
        let dir = scratch("read-only-attribute");
        let target = dir.join("locked.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        set_read_only(&target, true).unwrap();
        assert!(write_atomic(&target, b"new bytes", false).is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
        write_atomic(&target, b"new bytes", true).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new bytes");
        assert!(std::fs::metadata(&target).unwrap().permissions().readonly());
        assert_eq!(names(&dir), ["locked.pdf"]);
        set_read_only(&target, false).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A read-only file held open by another program: the rename fails,
    /// and the file is back as it was, bytes and read-only attribute.
    #[cfg(windows)]
    #[test]
    fn a_read_only_file_that_cannot_be_replaced_stays_read_only() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = scratch("read-only-held");
        let target = dir.join("locked.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        set_read_only(&target, true).unwrap();
        let held = OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        let result = write_atomic(&target, b"new bytes", true);
        drop(held);
        assert!(result.is_err());
        assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
        assert!(std::fs::metadata(&target).unwrap().permissions().readonly());
        assert_eq!(names(&dir), ["locked.pdf"]);
        set_read_only(&target, false).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A target name near the limit of the file system (244 bytes, 255
    /// allowed) is written: the temporary keeps only the start of it.
    #[test]
    fn a_long_file_name_is_written_through_a_shorter_temporary() {
        let dir = scratch("long");
        let name = format!("{}.pdf", "a".repeat(240));
        let target = dir.join(&name);
        write_atomic(&target, b"%PDF-long", false).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"%PDF-long");
        assert_eq!(names(&dir), [name]);
        let temporary = temporary_path(&dir.join(format!("{}.pdf", "é".repeat(240))));
        let short = temporary
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            short.starts_with(&format!(".{}.", "é".repeat(NAME_KEPT))),
            "{short}"
        );
        assert!(short.len() < 100, "{short}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Replacing a file keeps its permissions: one readable by its owner
    /// only does not become readable by every account.
    #[cfg(unix)]
    #[test]
    fn replacing_a_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("mode");
        let target = dir.join("secret.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_atomic(&target, b"new bytes", true).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"new bytes");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o600);
        // The temporary is private before the first byte reaches it.
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        write_with(&target, b"private bytes", true, |file, bytes| {
            assert_eq!(file.metadata()?.permissions().mode() & 0o777, 0o600);
            file.write_all(bytes)
        })
        .unwrap();
        // A set-user-ID bit is not carried over.
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o4755)).unwrap();
        write_atomic(&target, b"newer bytes", true).unwrap();
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o7777, 0o755);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The temporary that replaces a private file is private from the
    /// moment it exists, before its permissions are set exactly.
    #[cfg(unix)]
    #[test]
    fn the_temporary_replacing_a_private_file_is_created_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("created-private");
        let target = dir.join("secret.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o600)).unwrap();
        let previous = std::fs::metadata(&target).unwrap();
        let temporary = temporary_path(&target);
        let file = open_temporary(&temporary, Some(&previous)).unwrap();
        let mode = file.metadata().unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "{mode:o}");
        drop(file);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A write that fails through a link names the path typed, not the
    /// one the link leads to; what the link leads to is untouched.
    #[cfg(unix)]
    #[test]
    fn a_failure_through_a_link_names_the_path_typed() {
        let dir = scratch("link-fails");
        let folder = dir.join("dossier");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("inside.pdf"), b"theirs").unwrap();
        let link = dir.join("lien.pdf");
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let message = write_atomic(&link, b"new bytes", true)
            .unwrap_err()
            .to_string();
        assert!(message.contains("lien.pdf"), "{message}");
        assert!(message.contains("n'a pas été modifié"), "{message}");
        assert_eq!(names(&folder), ["inside.pdf"]);
        assert_eq!(names(&dir), ["dossier", "lien.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A link given as the target is followed with `--force`: the file it
    /// leads to gets the new bytes, the link stays. A link that leads
    /// nowhere is refused. Without `--force`, a link is an existing name.
    #[cfg(unix)]
    #[test]
    fn a_symbolic_link_is_followed_not_replaced() {
        let dir = scratch("link");
        let real = dir.join("real.pdf");
        let link = dir.join("link.pdf");
        std::fs::write(&real, b"old bytes").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert!(write_atomic(&link, b"new bytes", false).is_err());
        write_atomic(&link, b"new bytes", true).unwrap();
        assert!(std::fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"new bytes");
        assert_eq!(names(&dir), ["link.pdf", "real.pdf"]);

        let dangling = dir.join("dangling.pdf");
        std::os::unix::fs::symlink(dir.join("nowhere.pdf"), &dangling).unwrap();
        let message = write_atomic(&dangling, b"new bytes", true)
            .unwrap_err()
            .to_string();
        assert!(message.contains("sans cible"), "{message}");
        assert!(std::fs::symlink_metadata(&dangling)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(names(&dir), ["dangling.pdf", "link.pdf", "real.pdf"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_temporary_file_is_hidden_beside_the_target_and_unique() {
        let target = Path::new("dossier").join("rapport.pdf");
        let (a, b) = (temporary_path(&target), temporary_path(&target));
        assert_ne!(a, b);
        assert_eq!(a.parent(), Some(Path::new("dossier")));
        let name = a.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with(".rapport.pdf."), "{name}");
        assert!(name.ends_with(".fyp-tmp"), "{name}");
        assert!(name.contains(&std::process::id().to_string()), "{name}");
    }
}
