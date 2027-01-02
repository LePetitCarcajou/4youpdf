//! The open document: its bytes, what `fyp-core` says about it, and the
//! operations the window needs, all through `fyp_core::ops`: listing
//! pages, turning some of them, appending the pages chosen of other files,
//! saving a new page order, cutting it into several files.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use fyp_core::document::{Document, Reading};
use fyp_core::encryption::{Cipher, Encryption};
use fyp_core::object::Object;
use fyp_core::ops;
use serde::Serialize;

use crate::output::{self, WriteFailure};
use crate::{links, AppError};

/// What the interface shows about the open document.
#[derive(Debug, Clone, Serialize)]
pub struct DocumentInfo {
    /// Identifies this opening of the file. A command that changes the
    /// document names it, so that one meant for a document replaced
    /// meanwhile is refused instead of applied to the new one.
    pub document: u64,
    /// Path as opened.
    pub path: String,
    /// File name alone, for the title bar.
    pub name: String,
    /// Size of the file in bytes.
    pub size: u64,
    /// Header version, e.g. `1.7`.
    pub version: String,
    /// One entry per page, in reading order.
    pub pages: Vec<PageInfo>,
    /// Why the cross-reference table was rebuilt by scanning, if it was
    /// (the file is damaged and was repaired on the way in).
    pub reconstructed: Option<String>,
    /// Offset where the table was found when `startxref` was wrong.
    pub relocated_startxref: Option<usize>,
    /// How the file is encrypted, in words, when it is. Saving produces a
    /// file in the clear.
    pub encryption: Option<String>,
    /// Whether it carries an electronic signature, valid or not: no file
    /// written from it is covered by that signature.
    pub signed: bool,
}

/// Size and rotation of a page, for a placeholder of the right shape
/// before the thumbnail arrives.
#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct PageInfo {
    /// Width of the `/MediaBox` in points.
    pub width: f64,
    /// Height of the `/MediaBox` in points.
    pub height: f64,
    /// `/Rotate`, a multiple of 90 in `0..360`.
    pub rotate: i32,
}

/// What saving produced.
#[derive(Debug, Clone, Serialize)]
pub struct SaveReport {
    /// Path written.
    pub path: String,
    /// Size of the file written.
    pub size: u64,
    /// Pages in the file written.
    pub pages: usize,
}

/// What cutting the document produced (see [`Session::split`]).
#[derive(Debug, Clone, Serialize)]
pub struct SplitReport {
    /// Folder written into, as chosen.
    pub dir: String,
    /// One entry per file written, in the order they were written.
    pub files: Vec<SplitFile>,
}

/// One file written by a cut.
#[derive(Debug, Clone, Serialize)]
pub struct SplitFile {
    /// File name alone: the folder is the same for all of them.
    pub name: String,
    /// Pages in it.
    pub pages: usize,
    /// Size of the file written.
    pub size: u64,
}

/// What became of one file asked to be merged.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SourceOutcome {
    /// Its pages follow those of the document: all of them, or those
    /// chosen.
    Merged {
        /// How many pages it brought.
        pages: usize,
        /// Why its table was rebuilt by scanning, if it was.
        reconstructed: Option<String>,
        /// How it is encrypted, in words, when it is: its pages are
        /// merged in the clear.
        encryption: Option<String>,
        /// Whether it carries an electronic signature, which does not
        /// cover the merged document.
        signed: bool,
    },
    /// Protected by a password, which merging does not ask for: skipped.
    Protected,
    /// Not read, or refused by the core even after repair: skipped.
    Refused {
        /// Why, worded for the user.
        message: String,
    },
}

/// A file chosen to be merged, looked at as soon as it is chosen (see
/// [`candidates`]): how many pages it holds, for the banner that asks which
/// of them to take, or why the merge will skip it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Candidate {
    /// Path as chosen.
    pub path: String,
    /// File name alone, for the banner.
    pub name: String,
    pub status: CandidateStatus,
}

/// What a file chosen to be merged holds, as far as merging is concerned.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CandidateStatus {
    /// It opens without a password: its pages may be chosen.
    Ready {
        /// How many pages it holds.
        pages: usize,
    },
    /// Protected by a password, which merging does not ask for: it will be
    /// skipped.
    Protected,
    /// Not read, or refused by the core even after repair: it will be
    /// skipped.
    Refused {
        /// Why, worded for the user.
        message: String,
    },
}

/// One file asked to be merged, and what became of it.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct SourceReport {
    /// Path as given.
    pub path: String,
    /// File name alone, for the notices.
    pub name: String,
    pub outcome: SourceOutcome,
}

/// What merging produced: the document rewritten with the pages of the
/// files that opened after its own, when at least one did, and what
/// became of each file asked for.
#[derive(Debug)]
pub struct Merged {
    /// `None` when no file could be merged: the document is as it was.
    pub rewrite: Option<Rewrite>,
    /// Pages brought by the files merged, all together.
    pub added: usize,
    /// One entry per file asked for, in the order given.
    pub sources: Vec<SourceReport>,
}

/// What the interface is told after a merge.
#[derive(Debug, Clone, Serialize)]
pub struct MergeReport {
    /// Every page as it now stands, or `None` when no file could be
    /// merged and the document is as it was.
    pub pages: Option<Vec<PageInfo>>,
    pub sources: Vec<SourceReport>,
}

/// An open file, as it stands after the rotations and merges applied to
/// it: the bytes read at first, then the rewrite made by each rotation
/// ([`Session::replace`]) or merge ([`Session::extend`]). The bytes are
/// shared with the renderer.
#[derive(Debug)]
pub struct Session {
    /// Distinguishes the bytes for the renderer's cache: a new id whenever
    /// they change.
    pub id: u64,
    /// The file as opened, made absolute against the folder current at
    /// opening (`std::path::absolute`), so that a folder changed since by
    /// a file picker does not make it name another file: an extraction or
    /// a cut never replaces it ([`Session::extract`]).
    pub path: PathBuf,
    /// The file `Enregistrer sous…` last wrote for this document, absolute
    /// like `path`: the interface counts the document as saved from then
    /// on, so an extraction or a cut never replaces it either.
    pub last_saved: Option<PathBuf>,
    pub bytes: Arc<Vec<u8>>,
    /// Password of `bytes`: the one given when opening, empty once they
    /// are a rewrite, which is in the clear.
    pub password: String,
    /// What the interface was told when opening; `pages` follows the
    /// rotations and merges.
    pub info: DocumentInfo,
}

/// What a rotation or a merge produced: the whole document rewritten, and
/// its pages.
#[derive(Debug)]
pub struct Rewrite {
    /// Written by `fyp-core`, in the clear.
    pub bytes: Vec<u8>,
    /// Read back from `bytes`.
    pub pages: Vec<PageInfo>,
}

impl Session {
    /// Read and open `path` with `password` (empty for most files).
    pub fn open(id: u64, path: &Path, password: &str) -> Result<Session, AppError> {
        let bytes = std::fs::read(path)
            .map_err(|e| AppError::other(format!("{} : {e}", path.display())))?;
        let info = describe(id, path, &bytes, password)?;
        Ok(Session {
            id,
            path: absolute(path),
            last_saved: None,
            bytes: Arc::new(bytes),
            password: password.to_string(),
            info,
        })
    }

    /// The document, opened again from the bytes (cheap: the table is
    /// parsed, objects are read on demand).
    fn document(&self) -> Result<Document<'_>, AppError> {
        Document::open_with_password(&self.bytes, self.password.as_bytes()).map_err(AppError::from)
    }

    /// `Enregistrer sous…`: write the pages at `order` (0-based indices
    /// into this document, in the wanted order) to `path`
    /// ([`Session::write_pages`]), any file there included, as the user
    /// confirmed to Windows, then remember `path` as the file last saved,
    /// which an extraction or a cut will not replace.
    pub fn save(&mut self, order: &[usize], path: &Path) -> Result<SaveReport, AppError> {
        let report = self.write_pages(order, path, ops::extract_pages)?;
        self.last_saved = Some(absolute(path));
        Ok(report)
    }

    /// Write the pages at `order` to `path`, through `build`
    /// ([`ops::extract_pages`] but in tests): a clean, single-section file
    /// in the clear, which must read back as it is ([`unsound`]) before it
    /// replaces anything, then written whole or not at all
    /// ([`output::write_atomic`]): a failure on the way leaves the file
    /// that was there as it was, and the message says so.
    fn write_pages(
        &self,
        order: &[usize],
        path: &Path,
        build: fn(&Document<'_>, &[usize]) -> fyp_core::Result<Vec<u8>>,
    ) -> Result<SaveReport, AppError> {
        let doc = self.document()?;
        let out = build(&doc, order)?;
        if let Some(why) = unsound(&Document::open(&out)?) {
            return Err(AppError::other(format!(
                "le fichier produit {why} ; rien n'a été écrit"
            )));
        }
        output::write_atomic(path, &out, true).map_err(|e| AppError::other(e.message(path)))?;
        Ok(SaveReport {
            path: path.display().to_string(),
            size: out.len() as u64,
            pages: order.len(),
        })
    }

    /// Write the pages at `order` to `path` like [`Session::save`], for an
    /// extraction: a copy of some pages, which leaves the document as it
    /// is and so never replaces the file it was opened from, nor the file
    /// last saved. Windows asks before a file is replaced, but not in words
    /// that say it is the document open, and the window would go on taking
    /// the document for intact (or saved) while its file held only the
    /// pages extracted. Refused before anything is built or written; any
    /// other file may be replaced, as the user confirmed to Windows.
    pub fn extract(&self, order: &[usize], path: &Path) -> Result<SaveReport, AppError> {
        self.check_not_protected(path, "qu'une extraction", "choisissez un autre nom")?;
        self.write_pages(order, path, ops::extract_pages)
    }

    /// Refuse `target` when it is, or may be, the file open or the file
    /// last saved ([`same_file`]), which `what` never replaces; `advice`
    /// says what the user can change: the name of an extraction, the folder
    /// of a cut, whose names come from the document.
    fn check_not_protected(&self, target: &Path, what: &str, advice: &str) -> Result<(), AppError> {
        let protected = [
            (Some(&self.path), "le fichier du document ouvert"),
            (self.last_saved.as_ref(), "le fichier tout juste enregistré"),
        ];
        for (file, role) in protected {
            let Some(file) = file else { continue };
            // Named as the protected file is, whatever the spelling chosen.
            let name = file_name(file);
            match same_file(target, file) {
                Sameness::Different => {}
                Sameness::Same => {
                    return Err(AppError::other(format!(
                        "« {name} » est {role}, {what} ne remplace jamais ; {advice}. Rien n'a été écrit."
                    )))
                }
                // The file chosen is named: the protected one may have
                // gone, moved maybe to that very name.
                Sameness::Unknown => {
                    return Err(AppError::other(format!(
                        "impossible de vérifier que « {} » n'est pas {role} (« {name} »), {what} ne remplace jamais ; {advice}. Rien n'a été écrit.",
                        file_name(target)
                    )))
                }
            }
        }
        Ok(())
    }

    /// Write each part of `parts` (0-based indices into this document, in
    /// the wanted order) to its own file of `dir`, named after the
    /// document ([`part_name`]), through [`ops::extract_pages`] like
    /// [`Session::save`]. The document itself is left as it is.
    ///
    /// Nothing existing is ever replaced, and a cut that is refused writes
    /// nothing: the names are checked against the folder first (and
    /// against the file open and the file last saved), then every part is
    /// built and read back, and only then are the files written, each
    /// whole or not at all ([`output::write_atomic`]), and only under a
    /// name still free, a file that appeared meanwhile included. Only the
    /// disk, such a file, or a part built again that no longer reads back
    /// (which the core, building the same way each time, never gives) can
    /// then stop a cut half way: the parts written stay, each complete, and
    /// the message counts them.
    ///
    /// A cut whose parts would weigh far more than the document justifies
    /// ([`most_split_bytes`]) is refused, and only the first parts that fit
    /// in [`KEPT_PARTS`] wait in memory: the others are built again when
    /// their turn comes, like `fyp split` does.
    pub fn split(&self, parts: &[Vec<usize>], dir: &Path) -> Result<SplitReport, AppError> {
        self.split_with(parts, dir, ops::extract_pages)
    }

    /// [`Session::split`], each part built by `build`.
    fn split_with(
        &self,
        parts: &[Vec<usize>],
        dir: &Path,
        build: fn(&Document<'_>, &[usize]) -> fyp_core::Result<Vec<u8>>,
    ) -> Result<SplitReport, AppError> {
        let most = most_split_bytes(self.bytes.len(), parts.len());
        self.split_within(parts, dir, build, KEPT_PARTS, most)
    }

    /// [`Session::split_with`], at most `keep` bytes of parts held in
    /// memory and `most` bytes of parts in all.
    fn split_within(
        &self,
        parts: &[Vec<usize>],
        dir: &Path,
        build: fn(&Document<'_>, &[usize]) -> fyp_core::Result<Vec<u8>>,
        keep: usize,
        most: usize,
    ) -> Result<SplitReport, AppError> {
        if parts.is_empty() || parts.iter().any(Vec::is_empty) {
            return Err(AppError::other(
                "découpage vide : chaque partie doit recevoir au moins une page",
            ));
        }
        // The parts share out the pages on screen, which are pages of this
        // document, each taken once: there can never be more of them than
        // the document has pages.
        if parts.len() > self.info.pages.len() {
            return Err(AppError::other(format!(
                "découpage en {} fichiers pour {} pages ; rien n'a été écrit",
                parts.len(),
                self.info.pages.len()
            )));
        }
        if !dir.is_dir() {
            return Err(AppError::other(format!(
                "{} n'est pas un dossier ; rien n'a été écrit",
                dir.display()
            )));
        }
        let stem = part_stem(&self.info.name);
        let names: Vec<String> = (0..parts.len())
            .map(|i| part_name(&stem, i, parts.len()))
            .collect();
        for name in &names {
            self.check_not_protected(
                &dir.join(name),
                "qu'un découpage",
                "choisissez un autre dossier",
            )?;
        }
        let taken: Vec<&str> = names
            .iter()
            .map(String::as_str)
            .filter(|name| dir.join(name).exists())
            .collect();
        if !taken.is_empty() {
            return Err(conflict(&taken, dir));
        }
        // Every part is built and read back before the first is written: a
        // part the core refuses leaves the folder as it was. Only the first
        // parts that fit in `keep` wait here; the others are built again,
        // from the document opened anew, when their turn comes.
        let doc = self.document()?;
        let mut kept: Vec<Option<Vec<u8>>> = Vec::with_capacity(parts.len());
        let (mut total, mut held) = (0_usize, 0_usize);
        for (part, name) in parts.iter().zip(&names) {
            let mut out = build(&doc, part)?;
            total = total.saturating_add(out.len());
            if total > most {
                return Err(AppError::other(format!(
                    "les fichiers du découpage pèseraient plus de {} Mio au total, bien plus que ce document ne le justifie ; rien n'a été écrit",
                    most >> 20
                )));
            }
            if let Some(why) = unsound(&Document::open(&out)?) {
                return Err(AppError::other(format!(
                    "« {name} » {why} ; rien n'a été écrit"
                )));
            }
            // The first parts only: built again, the others then read what
            // they read here, in the same order.
            let fits = kept.iter().all(Option::is_some) && held.saturating_add(out.len()) <= keep;
            if fits {
                out.shrink_to_fit();
                held += out.len();
            }
            kept.push(fits.then_some(out));
        }
        // The parts built again read the document opened anew, as the
        // first of them did: what the others read stays out of their way.
        let doc = if kept.iter().any(Option::is_none) {
            drop(doc);
            self.document()?
        } else {
            doc
        };
        let mut files = Vec::with_capacity(parts.len());
        for ((part, name), slot) in parts.iter().zip(&names).zip(kept.iter_mut()) {
            let path = dir.join(name);
            let bytes = match slot.take() {
                Some(bytes) => bytes,
                // Read back again, as the first time.
                None => match rebuilt(build, &doc, part, name) {
                    Ok(bytes) => bytes,
                    Err(cause) => return Err(halted(cause, files.len(), parts.len(), dir)),
                },
            };
            if let Err(failure) = output::write_atomic(&path, &bytes, false) {
                return Err(stopped(&failure, &path, files.len(), parts.len(), dir));
            }
            files.push(SplitFile {
                name: name.clone(),
                pages: part.len(),
                size: bytes.len() as u64,
            });
        }
        Ok(SplitReport {
            dir: dir.display().to_string(),
            files,
        })
    }

    /// Make `rotated` the document from now on, known to the renderer as
    /// `id`, and return its pages. Refused when the page count changed:
    /// the page indices the interface holds must stay valid.
    pub fn replace(&mut self, id: u64, rotated: Rewrite) -> Result<Vec<PageInfo>, AppError> {
        if rotated.pages.len() != self.info.pages.len() {
            return Err(AppError::other(format!(
                "la rotation a produit {} pages au lieu de {} ; elle n'a pas été appliquée",
                rotated.pages.len(),
                self.info.pages.len()
            )));
        }
        Ok(self.take(id, rotated))
    }

    /// Make `merged` the document from now on, known to the renderer as
    /// `id`, and return its pages. Refused unless its pages are those of
    /// this document followed by `added` more: the page indices the
    /// interface holds must stay valid, and the pages of the files merged
    /// must all be there.
    pub fn extend(
        &mut self,
        id: u64,
        merged: Rewrite,
        added: usize,
    ) -> Result<Vec<PageInfo>, AppError> {
        let expected = self.info.pages.len().saturating_add(added);
        if merged.pages.len() != expected {
            return Err(AppError::other(format!(
                "la fusion a produit {} pages au lieu de {expected} ; elle n'a pas été appliquée",
                merged.pages.len()
            )));
        }
        Ok(self.take(id, merged))
    }

    /// `rewrite`, in the clear, becomes the document known as `id`.
    fn take(&mut self, id: u64, rewrite: Rewrite) -> Vec<PageInfo> {
        self.id = id;
        self.bytes = Arc::new(rewrite.bytes);
        self.password.clear();
        self.info.pages.clone_from(&rewrite.pages);
        rewrite.pages
    }
}

/// The name the parts of a cut are built on: the file name of the
/// document without its `.pdf` extension, whatever its case. A name that
/// would leave nothing, or nothing but spaces, gives `document`, so that a
/// part is never called `_partie-01.pdf`.
fn part_stem(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(dot) if name[dot..].eq_ignore_ascii_case(".pdf") => &name[..dot],
        _ => name,
    };
    let stem = stem.trim();
    if stem.is_empty() {
        "document".to_owned()
    } else {
        stem.to_owned()
    }
}

/// The name of part `index` of `count`: `<stem>_partie-01.pdf`, numbered
/// from 1, with as many digits as `count` needs and never fewer than two,
/// so that the files of one cut are listed in their order by a file
/// manager, which sorts names as text.
fn part_name(stem: &str, index: usize, count: usize) -> String {
    let width = count.to_string().len().max(2);
    let number = index + 1;
    format!("{stem}_partie-{number:0width$}.pdf")
}

/// Most bytes of parts [`Session::split`] keeps between checking and writing
/// them, like `fyp split`.
const KEPT_PARTS: usize = 1 << 30;

/// Most bytes the parts of one cut take in all, like `fyp split`: each may
/// carry the whole source, its compressed objects written out, not a few
/// kilobytes that unfold in thousands of parts.
fn most_split_bytes(source: usize, parts: usize) -> usize {
    source
        .saturating_mul(8)
        .saturating_mul(parts)
        .saturating_add(2 << 30)
}

/// Why a cut wrote nothing: these names are taken in `dir`. Three names
/// at most, the rest counted, so that the banner names the conflict
/// without becoming a list.
fn conflict(names: &[&str], dir: &Path) -> AppError {
    let shown: Vec<String> = names.iter().take(3).map(|n| format!("« {n} »")).collect();
    let mut what = shown.join(", ");
    let rest = names.len() - shown.len();
    if rest > 0 {
        what.push_str(&format!(" et {rest} autre{}", plural(rest)));
    }
    let exist = if names.len() > 1 {
        "existent"
    } else {
        "existe"
    };
    AppError::other(format!(
        "{what} {exist} déjà dans {} ; aucun fichier n'a été écrit",
        dir.display()
    ))
}

fn plural(count: usize) -> &'static str {
    if count > 1 {
        "s"
    } else {
        ""
    }
}

/// Why a cut stopped at part `written + 1` of `count`, writing `path`:
/// the parts before it are on the disk, each complete, and the message
/// says how many and where; the part that failed left nothing.
fn stopped(
    failure: &WriteFailure,
    path: &Path,
    written: usize,
    count: usize,
    dir: &Path,
) -> AppError {
    let cause = match failure {
        // A file of that name appeared once the names were checked.
        WriteFailure::Exists => format!(
            "« {} » vient d'apparaître dans le dossier et n'a pas été remplacé",
            file_name(path)
        ),
        WriteFailure::Io { error, .. } => {
            format!("« {} » : écriture impossible ({error})", file_name(path))
        }
    };
    halted(cause, written, count, dir)
}

/// Part `name` of a cut built again by `build` at its turn, and read back
/// as it was the first time; why not, when it fails.
fn rebuilt(
    build: fn(&Document<'_>, &[usize]) -> fyp_core::Result<Vec<u8>>,
    doc: &Document<'_>,
    part: &[usize],
    name: &str,
) -> Result<Vec<u8>, String> {
    let refused = |e: fyp_core::Error| format!("« {name} » : le noyau l'a refusé ({e})");
    let bytes = build(doc, part).map_err(refused)?;
    if let Some(why) = unsound(&Document::open(&bytes).map_err(refused)?) {
        return Err(format!("« {name} » {why}"));
    }
    Ok(bytes)
}

/// [`stopped`], for any `cause`.
fn halted(cause: String, written: usize, count: usize, dir: &Path) -> AppError {
    if written == 0 {
        return AppError::other(format!("{cause} ; aucun fichier n'a été écrit"));
    }
    AppError::other(format!(
        "découpage arrêté : {written} partie{} sur {count} déjà écrite{}, complète{}, dans {} ; {cause}",
        plural(written),
        plural(written),
        plural(written),
        dir.display()
    ))
}

/// `path` made absolute against the current folder, `..` left as it is
/// on Unix and resolved under Windows (`std::path::absolute`); `path` as
/// it is when that fails (an empty path).
fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Whether two paths name one file, as far as can be told.
#[derive(Debug, PartialEq)]
enum Sameness {
    Same,
    Different,
    /// The paths could not be compared: writing must be refused.
    Unknown,
}

/// Whether writing to `target` would replace the file at `protected`.
/// Only when `target` exists: a file that is not there replaces nothing,
/// and is not compared. Then, when both paths can be made canonical by the
/// system (`..` and links resolved and, under Windows, the names spelt as
/// the disk has them), they are compared so. When one of them cannot (a
/// volume where Windows gives no final path), their absolute forms are
/// compared, regardless of case under Windows, whose names ignore it:
/// equal, it is the same file; different, nothing can be concluded, and
/// the write is refused (session v0.5.1-C, decision 3). So is a write
/// over an existing file when the protected file is no longer where it
/// was: it may have been moved, or renamed, to that very name. Two hard
/// links to one file stay two paths
/// (`docs/backlog-technique.md`).
fn same_file(target: &Path, protected: &Path) -> Sameness {
    same_file_with(target, protected, |path| std::fs::canonicalize(path))
}

/// [`same_file`], paths made canonical by `canonical`: the tests make it
/// fail as it does on a volume without final paths.
fn same_file_with(
    target: &Path,
    protected: &Path,
    canonical: impl Fn(&Path) -> std::io::Result<PathBuf>,
) -> Sameness {
    match target.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Sameness::Different,
        Err(_) => return Sameness::Unknown,
        Ok(_) => {}
    }
    if let (Ok(a), Ok(b)) = (canonical(target), canonical(protected)) {
        return if a == b {
            Sameness::Same
        } else {
            Sameness::Different
        };
    }
    let spelt = |path: &Path| {
        let text = absolute(path).display().to_string();
        if cfg!(windows) {
            text.to_lowercase()
        } else {
            text
        }
    };
    if spelt(target) == spelt(protected) {
        Sameness::Same
    } else {
        Sameness::Unknown
    }
}

/// Why `check`, a file just built by the core and opened again, must not
/// be written nor applied, in words that follow « le fichier produit » or
/// a file name; `None` when it reads back as it is. Refused: a
/// cross-reference table rebuilt by scanning, or found away from where
/// `startxref` points (ISO 32000-2, 7.5.5), either of which says the
/// writer went wrong.
fn unsound(check: &Document<'_>) -> Option<String> {
    if let Some(reason) = check.reconstructed() {
        return Some(format!("a dû être réparé à la relecture ({reason})"));
    }
    check.relocated_startxref().map(|offset| {
        format!(
            "ne se relit pas tel quel : sa table des objets est à l'octet {offset}, pas à celui que donne startxref"
        )
    })
}

/// The document in `bytes`, opened with `password`, with the pages at
/// `pages` (0-based) turned by `degrees` clockwise through [`ops::rotate`]:
/// relative to the rotation of each page, inherited or not, normalised
/// into `0..360`. Like a saved file, the result must read back without
/// repair before it is returned.
pub fn rotate(
    bytes: &[u8],
    password: &str,
    pages: &[usize],
    degrees: i32,
) -> Result<Rewrite, AppError> {
    rotate_with(bytes, password, pages, degrees, ops::rotate)
}

/// [`rotate`], the document rewritten by `build`.
fn rotate_with(
    bytes: &[u8],
    password: &str,
    pages: &[usize],
    degrees: i32,
    build: fn(&Document<'_>, &[usize], i32) -> fyp_core::Result<Vec<u8>>,
) -> Result<Rewrite, AppError> {
    let doc = Document::open_with_password(bytes, password.as_bytes())?;
    let out = build(&doc, pages, degrees)?;
    let pages = {
        let check = Document::open(&out)?;
        if let Some(why) = unsound(&check) {
            return Err(AppError::other(format!(
                "le document produit {why} ; la rotation n'a pas été appliquée"
            )));
        }
        page_infos(&check)?
    };
    Ok(Rewrite { bytes: out, pages })
}

/// Why a file asked to be merged is skipped.
enum Skipped {
    /// It needs a password, which merging does not ask for.
    Protected,
    /// It could not be read, or the core refuses it even after repair.
    Refused(String),
}

/// A file to merge, from `content`, its bytes or why they could not be
/// read: opened without a password, with its page count, or why it is
/// skipped. What the banner is told when the file is chosen
/// ([`candidates`]), and what merging checks again ([`merge`]), the file
/// having maybe changed meanwhile.
fn open_source(content: &Result<Vec<u8>, String>) -> Result<(Document<'_>, usize), Skipped> {
    let content = content.as_ref().map_err(|e| Skipped::Refused(e.clone()))?;
    let doc = Document::open(content).map_err(|e| match e {
        fyp_core::Error::WrongPassword => Skipped::Protected,
        other => Skipped::Refused(other.to_string()),
    })?;
    let count = ops::pages(&doc)
        .map_err(|e| Skipped::Refused(e.to_string()))?
        .len();
    // The next files are counted before this one is read again, by the
    // merge: it keeps nothing decoded meanwhile, like `fyp merge --pages`.
    doc.release_decoded();
    Ok((doc, count))
}

/// Each file of `files`, as the banner of a merge first shows it: read and
/// opened as [`merge`] will, then let go.
pub fn candidates(files: &[PathBuf]) -> Vec<Candidate> {
    files
        .iter()
        .map(|path| {
            let content = std::fs::read(path).map_err(|e| e.to_string());
            let status = match open_source(&content) {
                Ok((_, pages)) => CandidateStatus::Ready { pages },
                Err(Skipped::Protected) => CandidateStatus::Protected,
                Err(Skipped::Refused(message)) => CandidateStatus::Refused { message },
            };
            Candidate {
                path: path.display().to_string(),
                name: file_name(path),
                status,
            }
        })
        .collect()
}

/// The pages to take of the file `name`, which holds `count`: every one
/// when no list is given (the field of the banner left empty), otherwise
/// those of `wanted`, 0-based, in that order, each once and each there.
/// The banner refuses the same lists before asking, but the file may have
/// changed since it was chosen: a refusal names it, and the page as the
/// banner numbers it, from 1.
fn selection(
    name: &str,
    wanted: Option<&[usize]>,
    count: usize,
) -> Result<ops::Selection, AppError> {
    let Some(wanted) = wanted else {
        return Ok(ops::Selection::All);
    };
    if wanted.is_empty() {
        return Err(AppError::other(format!(
            "« {name} » : aucune page indiquée ; rien n'a été fusionné"
        )));
    }
    let mut seen = std::collections::HashSet::new();
    for &page in wanted {
        let number = page.saturating_add(1);
        if page >= count {
            return Err(AppError::other(format!(
                "« {name} » : page {number} hors limites, le fichier a {count} page{} ; rien n'a été fusionné",
                plural(count)
            )));
        }
        // `ops::merge_selected` would take it twice; the window does not
        // offer that (`docs/backlog-ui.md`).
        if !seen.insert(page) {
            return Err(AppError::other(format!(
                "« {name} » : la page {number} est demandée deux fois ; rien n'a été fusionné"
            )));
        }
    }
    Ok(ops::Selection::Pages(wanted.to_vec()))
}

/// The document in `bytes`, opened with `password`, followed by the pages
/// chosen of each file of `files` that opens, in that order, through
/// [`ops::merge_selected`]: `pages[i]` names those of `files[i]`, 0-based
/// and in the order wanted, or all of them when `None`; the document itself
/// keeps every page. The files are opened without a password: one that
/// needs a password, one that cannot be read, and one the core refuses even
/// after repair are each skipped and said so in the report, and the others
/// are merged without them; a file is checked to have pages before the
/// merge, so that the merge itself fails only for the lot. A list of pages
/// that does not fit its file ([`selection`]) refuses the whole merge. When
/// no file opens, nothing is rewritten. Like a rotation, the rewrite must
/// read back without repair before it is returned.
pub fn merge(
    bytes: &[u8],
    password: &str,
    files: &[PathBuf],
    pages: &[Option<Vec<usize>>],
) -> Result<Merged, AppError> {
    merge_with(bytes, password, files, pages, ops::merge_selected)
}

/// [`merge`], the documents put together by `build`.
fn merge_with(
    bytes: &[u8],
    password: &str,
    files: &[PathBuf],
    pages: &[Option<Vec<usize>>],
    build: fn(&[Document<'_>], &[ops::Selection]) -> fyp_core::Result<Vec<u8>>,
) -> Result<Merged, AppError> {
    if pages.len() != files.len() {
        return Err(AppError::other(format!(
            "{} fichier{} à fusionner mais {} liste{} de pages ; rien n'a été fusionné",
            files.len(),
            plural(files.len()),
            pages.len(),
            plural(pages.len())
        )));
    }
    let doc = Document::open_with_password(bytes, password.as_bytes())?;
    // The merge reads it again: it keeps nothing decoded meanwhile.
    doc.release_decoded();
    let read: Vec<Result<Vec<u8>, String>> = files
        .iter()
        .map(|path| std::fs::read(path).map_err(|e| e.to_string()))
        .collect();
    let mut docs: Vec<Document<'_>> = vec![doc];
    let mut selections = vec![ops::Selection::All];
    let mut sources = Vec::with_capacity(files.len());
    let mut added = 0usize;
    for ((path, content), wanted) in files.iter().zip(&read).zip(pages) {
        let name = file_name(path);
        let outcome = match open_source(content) {
            Err(Skipped::Protected) => SourceOutcome::Protected,
            Err(Skipped::Refused(message)) => SourceOutcome::Refused { message },
            Ok((other, count)) => {
                let chosen = selection(&name, wanted.as_deref(), count)?;
                let taken = match &chosen {
                    ops::Selection::All => count,
                    ops::Selection::Pages(pages) => pages.len(),
                };
                added = added.saturating_add(taken);
                let outcome = SourceOutcome::Merged {
                    pages: taken,
                    reconstructed: other.reconstructed().map(ToString::to_string),
                    encryption: other.encryption().map(|e| describe_encryption(&e)),
                    signed: other.is_signed(),
                };
                docs.push(other);
                selections.push(chosen);
                outcome
            }
        };
        sources.push(SourceReport {
            path: path.display().to_string(),
            name,
            outcome,
        });
    }
    if docs.len() == 1 {
        return Ok(Merged {
            rewrite: None,
            added: 0,
            sources,
        });
    }
    let out = build(&docs, &selections)?;
    let pages = {
        let check = Document::open(&out)?;
        if let Some(why) = unsound(&check) {
            return Err(AppError::other(format!(
                "le document produit {why} ; la fusion n'a pas été appliquée"
            )));
        }
        page_infos(&check)?
    };
    Ok(Merged {
        rewrite: Some(Rewrite { bytes: out, pages }),
        added,
        sources,
    })
}

/// Open the bytes and gather what the interface shows about this opening,
/// `document`.
pub fn describe(
    document: u64,
    path: &Path,
    bytes: &[u8],
    password: &str,
) -> Result<DocumentInfo, AppError> {
    let doc = Document::open_with_password(bytes, password.as_bytes())?;
    let pages = page_infos(&doc)?;
    Ok(DocumentInfo {
        document,
        path: path.display().to_string(),
        name: file_name(path),
        size: bytes.len() as u64,
        version: doc.version().to_string(),
        pages,
        reconstructed: doc.reconstructed().map(ToString::to_string),
        relocated_startxref: doc.relocated_startxref(),
        encryption: doc.encryption().map(|e| describe_encryption(&e)),
        signed: doc.is_signed(),
    })
}

/// The last component of `path`; empty when it has none.
fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Width, height and rotation of every page of `doc`, in reading order.
fn page_infos(doc: &Document<'_>) -> Result<Vec<PageInfo>, AppError> {
    // One bound for the tree and the boxes: the window waits meanwhile.
    let doc = doc.reading();
    ops::pages_within(&doc)?
        .iter()
        .map(|page| page_info(&doc, &page.dict))
        .collect()
}

/// Width, height and rotation of a page whose inheritable attributes are
/// already resolved. A missing or malformed `/MediaBox` gives Letter; one
/// that a limit keeps from being read is an error.
fn page_info(doc: &Reading<'_, '_>, page: &fyp_core::object::Dict) -> Result<PageInfo, AppError> {
    let number = |o: &Object| {
        Ok(match links::readable(doc, o)? {
            Some(Object::Integer(i)) => Some(i as f64),
            Some(Object::Real(f)) => Some(f),
            _ => None,
        })
    };
    let (width, height) = match links::entry(doc, page, "MediaBox")? {
        Some(Object::Array(items)) if items.len() == 4 => {
            let v = items
                .iter()
                .map(number)
                .collect::<Result<Vec<Option<f64>>, fyp_core::Error>>()?;
            match (v[0], v[1], v[2], v[3]) {
                (Some(x0), Some(y0), Some(x1), Some(y1)) => ((x1 - x0).abs(), (y1 - y0).abs()),
                _ => (612.0, 792.0),
            }
        }
        _ => (612.0, 792.0),
    };
    let rotate = match links::entry(doc, page, "Rotate")? {
        Some(Object::Integer(i)) => i32::try_from(i).unwrap_or(0).rem_euclid(360) / 90 * 90,
        _ => 0,
    };
    let (width, height) = if width > 0.0 && height > 0.0 {
        (width, height)
    } else {
        (612.0, 792.0)
    };
    Ok(PageInfo {
        width,
        height,
        rotate,
    })
}

/// One line about how a file is protected, the same words as `fyp info`.
pub fn describe_encryption(e: &Encryption) -> String {
    let cipher = |c: Cipher| match c {
        Cipher::Identity => "en clair",
        Cipher::Rc4 => "RC4",
        Cipher::Aes128 => "AES-128",
        Cipher::Aes256 => "AES-256",
    };
    let ciphers = if e.streams == e.strings {
        cipher(e.streams).to_string()
    } else {
        format!("flux {}, chaînes {}", cipher(e.streams), cipher(e.strings))
    };
    let mut text = format!(
        "révision {}, {ciphers}, clé {} bits",
        e.revision.number(),
        e.key_bits
    );
    if !e.encrypt_metadata {
        text.push_str(", métadonnées en clair");
    }
    if e.owner {
        text.push_str(", ouvert avec le mot de passe propriétaire");
    }
    text
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use fyp_core::object::Name;
    use std::path::PathBuf;

    fn fixture(name: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../tests/fixtures")
            .join(name)
    }

    #[test]
    fn minimal_fixture_is_described() {
        let session = Session::open(1, &fixture("minimal.pdf"), "").expect("open");
        let info = &session.info;
        assert_eq!(info.name, "minimal.pdf");
        assert_eq!(info.version, "1.7");
        assert_eq!(info.pages.len(), 1);
        assert_eq!(
            info.pages[0],
            PageInfo {
                width: 595.0,
                height: 842.0,
                rotate: 0
            }
        );
        assert_eq!(info.reconstructed, None);
        assert_eq!(info.encryption, None);
    }

    /// Small files whose pages, or the boxes of whose pages, take megabytes
    /// each to go through: opening one froze the window up to a minute.
    #[test]
    fn pages_long_to_read_are_refused_not_waited_for() {
        for name in ["pages-long-to-read.pdf", "boxes-long-to-read.pdf"] {
            let Err(AppError::Other { message }) = Session::open(1, &fixture(name), "") else {
                panic!("{name}: not refused");
            };
            assert!(
                message.contains("the text this operation reads"),
                "{name}: {message}"
            );
        }
    }

    #[test]
    fn repaired_and_encrypted_files_are_flagged() {
        let repaired = Session::open(2, &fixture("bad-offsets.pdf"), "").expect("open");
        assert!(repaired.info.reconstructed.is_some());
        let encrypted = Session::open(3, &fixture("encrypted-rc4.pdf"), "").expect("open");
        assert_eq!(
            encrypted.info.encryption.as_deref(),
            Some("révision 3, RC4, clé 128 bits")
        );
        let relocated = Session::open(4, &fixture("startxref-off.pdf"), "").expect("open");
        assert_eq!(relocated.info.relocated_startxref, Some(209));
    }

    #[test]
    fn wrong_password_is_its_own_error() {
        let bytes = std::fs::read(fixture("encrypted-aes256.pdf")).unwrap();
        assert!(matches!(
            describe(1, Path::new("x.pdf"), &bytes, "nope"),
            Err(AppError::WrongPassword)
        ));
        assert!(describe(1, Path::new("x.pdf"), &bytes, "owner").is_ok());
        assert!(matches!(
            describe(1, Path::new("x.pdf"), b"not a pdf", ""),
            Err(AppError::Other { .. })
        ));
    }

    #[test]
    fn saving_reorders_and_drops_pages() {
        let mut session = Session::open(5, &fixture("objstm.pdf"), "").expect("open");
        let dir = std::env::temp_dir().join(format!("fyp-app-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out.pdf");
        let report = session.save(&[0], &out).expect("save");
        assert_eq!(report.pages, 1);
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(report.size, bytes.len() as u64);
        let doc = Document::open(&bytes).unwrap();
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(doc.relocated_startxref(), None);
        assert_eq!(doc.page_count(), Ok(1));
        // A bad order is refused before anything is written.
        assert!(session.save(&[3], &dir.join("never.pdf")).is_err());
        assert!(!dir.join("never.pdf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A one-section PDF whose `objects[i]` is object `i + 1`, the catalog
    /// first.
    fn hand_built(objects: &[&str]) -> Vec<u8> {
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

    /// Three A4 pages: the first inherits `/Rotate 90` from the page tree
    /// (ISO 32000-2, 7.7.3.4), the second says 180, the third -90.
    fn three_pages() -> Vec<u8> {
        hand_built(&[
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] /Count 3 /MediaBox [0 0 595 842] /Rotate 90 >>",
            "<< /Type /Page /Parent 2 0 R >>",
            "<< /Type /Page /Parent 2 0 R /Rotate 180 >>",
            "<< /Type /Page /Parent 2 0 R /Rotate -90 >>",
        ])
    }

    fn rotations(pages: &[PageInfo]) -> Vec<i32> {
        pages.iter().map(|page| page.rotate).collect()
    }

    /// Turn `pages` of `session` by `degrees`, as the application does.
    fn turn(session: &mut Session, pages: &[usize], degrees: i32) -> Vec<i32> {
        let rotated = rotate(&session.bytes, &session.password, pages, degrees).expect("rotate");
        let id = session.id + 1;
        rotations(&session.replace(id, rotated).expect("replace"))
    }

    #[test]
    fn rotation_is_relative_to_each_page_and_normalised() {
        let dir = std::env::temp_dir().join(format!("fyp-app-rotate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let mut session = Session::open(10, &path, "").expect("open");
        assert_eq!(rotations(&session.info.pages), [90, 180, 270]);

        // Each page turns from its own rotation, inherited or not.
        assert_eq!(turn(&mut session, &[0, 2], 90), [180, 180, 0]);
        assert_eq!(session.id, 11);
        assert_eq!(rotations(&session.info.pages), [180, 180, 0]);
        // Counter-clockwise from 0 is 270, not -90.
        assert_eq!(turn(&mut session, &[1, 2], -90), [180, 90, 270]);
        // The size is that of the media box, whatever the rotation.
        assert_eq!(
            session.info.pages[1],
            PageInfo {
                width: 595.0,
                height: 842.0,
                rotate: 90
            }
        );
        // The opposite rotations bring back those of the file.
        assert_eq!(turn(&mut session, &[1, 2], 90), [180, 180, 0]);
        assert_eq!(turn(&mut session, &[0, 2], -90), [90, 180, 270]);

        // What is saved is the document as it stands, in the order asked.
        assert_eq!(turn(&mut session, &[0], 90), [180, 180, 270]);
        let out = dir.join("out.pdf");
        session.save(&[2, 0], &out).expect("save");
        let bytes = std::fs::read(&out).unwrap();
        let saved = Document::open(&bytes).unwrap();
        let key = Name::new("Rotate");
        let saved: Vec<Option<Object>> = ops::pages(&saved)
            .unwrap()
            .iter()
            .map(|page| page.dict.get(&key).cloned())
            .collect();
        assert_eq!(
            saved,
            [Some(Object::Integer(270)), Some(Object::Integer(180))]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A temporary folder of this process, named after `what`, empty.
    fn temp_dir(what: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fyp-app-{what}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// The `/Rotate` of each page of the file at `path`, in reading order.
    /// The file must read back as it is: no table rebuilt, no startxref
    /// looked around for (ISO 32000-2, 7.5.5).
    fn rotations_of(path: &Path) -> Vec<i32> {
        let bytes = std::fs::read(path).unwrap();
        let doc = Document::open(&bytes).unwrap();
        assert_eq!(doc.reconstructed(), None, "{}", path.display());
        assert_eq!(doc.relocated_startxref(), None, "{}", path.display());
        page_infos(&doc).unwrap().iter().map(|p| p.rotate).collect()
    }

    /// Extracting a selection writes the pages as the grid shows them —
    /// the order asked for, the rotations applied so far — and leaves the
    /// document open as it was: it is the interface that does not record
    /// the file written, so nothing here may change either.
    #[test]
    fn extracting_a_selection_writes_the_pages_as_shown() {
        let dir = temp_dir("extract");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let mut session = Session::open(70, &path, "").expect("open");
        assert_eq!(turn(&mut session, &[0], 90), [180, 180, 270]);
        let (id, bytes) = (session.id, Arc::clone(&session.bytes));

        // Pages 3 and 1 of the file, in that order: a selection of the
        // grid after a move, a deletion and a rotation.
        let out = dir.join("selection.pdf");
        let report = session.extract(&[2, 0], &out).expect("extract");
        assert_eq!(report.pages, 2);
        assert_eq!(rotations_of(&out), [270, 180]);
        assert_eq!(report.size, std::fs::read(&out).unwrap().len() as u64);
        // The document on screen is untouched: same bytes, same id, so the
        // renderer keeps its images.
        assert_eq!(session.id, id);
        assert!(Arc::ptr_eq(&session.bytes, &bytes));
        assert_eq!(rotations(&session.info.pages), [180, 180, 270]);
        // Nor is the file written remembered as saved.
        assert_eq!(session.last_saved, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An extraction never replaces the file the document was opened from,
    /// however its path is written: the same path, the same file under
    /// other capitals (Windows, whose names ignore case), or through a
    /// folder and back. Nothing is written then, and the file keeps its
    /// bytes. Any other file that exists is replaced, as the user confirmed
    /// to Windows; saving, unlike extracting, may replace the file open.
    #[test]
    fn extracting_never_replaces_the_file_open() {
        let dir = temp_dir("extract-over");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let mut session = Session::open(110, &path, "").expect("open");
        let before = std::fs::read(&path).unwrap();

        let mut same = vec![path.clone(), dir.join("sub").join("..").join("three.pdf")];
        if cfg!(windows) {
            same.push(dir.join("THREE.PDF"));
        }
        for target in &same {
            let Err(AppError::Other { message }) = session.extract(&[0], target) else {
                panic!("{}: the file open was replaced", target.display());
            };
            assert!(
                message.starts_with("« three.pdf » est le fichier du document ouvert"),
                "{message}"
            );
            assert!(message.ends_with("Rien n'a été écrit."), "{message}");
            assert_eq!(
                std::fs::read(&path).unwrap(),
                before,
                "{}",
                target.display()
            );
        }

        // Another file that exists is replaced by the pages extracted, and
        // a file that does not exist yet is written.
        let other = dir.join("other.pdf");
        std::fs::write(&other, b"not a pdf").unwrap();
        assert_eq!(session.extract(&[2, 0], &other).expect("extract").pages, 2);
        assert_eq!(rotations_of(&other), [270, 90]);
        let new = dir.join("new.pdf");
        assert_eq!(session.extract(&[1], &new).expect("extract").pages, 1);
        assert_eq!(rotations_of(&new), [180]);

        // Saving writes the whole document where the user chose, the file
        // open included.
        assert_eq!(session.save(&[0, 1, 2], &path).expect("save").pages, 3);
        assert_eq!(rotations_of(&path), [90, 180, 270]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cut writes one file per part, from the pages on screen: the parts
    /// are slices of the order the grid holds, not ranges of the file, so
    /// a page moved, dropped or turned goes where the grid shows it.
    #[test]
    fn splitting_writes_one_file_per_part_of_the_order_on_screen() {
        let dir = temp_dir("split");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let mut session = Session::open(80, &path, "").expect("open");
        assert_eq!(turn(&mut session, &[2], 90), [90, 180, 0]);

        // The grid shows page 3 first, then page 1: page 2 was deleted.
        let report = session.split(&[vec![2], vec![0]], &dir).expect("split");
        assert_eq!(report.dir, dir.display().to_string());
        let names: Vec<&str> = report.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["three_partie-01.pdf", "three_partie-02.pdf"]);
        assert_eq!(
            report.files.iter().map(|f| f.pages).collect::<Vec<_>>(),
            [1, 1]
        );
        assert_eq!(rotations_of(&dir.join("three_partie-01.pdf")), [0]);
        assert_eq!(rotations_of(&dir.join("three_partie-02.pdf")), [90]);
        for file in &report.files {
            assert_eq!(
                file.size,
                std::fs::read(dir.join(&file.name)).unwrap().len() as u64
            );
        }
        // The document on screen is untouched, as after an extraction.
        assert_eq!(session.id, 81);
        assert_eq!(rotations(&session.info.pages), [90, 180, 0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Parts that would weigh more than the cut allows refuse it before
    /// anything is written; parts that do not all fit in memory are built
    /// again at their turn and come out as they would have.
    #[test]
    fn a_cut_too_heavy_writes_nothing_and_one_held_in_part_writes_the_same_files() {
        let dir = temp_dir("split-capped");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(82, &path, "").expect("open");
        let parts = [vec![2], vec![0], vec![1]];

        let whole = temp_dir("split-capped-whole");
        session.split(&parts, &whole).expect("split");
        let first = std::fs::metadata(whole.join("three_partie-01.pdf"))
            .unwrap()
            .len() as usize;

        let Err(AppError::Other { message }) =
            session.split_within(&parts, &dir, ops::extract_pages, usize::MAX, first * 2)
        else {
            panic!("a cut over its cap was written");
        };
        assert!(message.contains("pèseraient plus de"), "{message}");
        assert!(message.ends_with("rien n'a été écrit"), "{message}");
        assert_eq!(names_in(&dir), ["three.pdf"]);

        // The cap is the total itself: one byte less is refused, and the
        // message counts in mebibytes.
        let total: usize = std::fs::read_dir(&whole)
            .unwrap()
            .map(|f| f.unwrap().metadata().unwrap().len() as usize)
            .sum();
        let Err(AppError::Other { message }) =
            session.split_within(&parts, &dir, ops::extract_pages, usize::MAX, total - 1)
        else {
            panic!("a cut one byte over its cap was written");
        };
        assert!(message.contains("plus de 0 Mio"), "{message}");
        let at_cap = temp_dir("split-capped-at");
        session
            .split_within(&parts, &at_cap, ops::extract_pages, usize::MAX, total)
            .expect("a cut that weighs its cap exactly");
        let _ = std::fs::remove_dir_all(&at_cap);

        // Only the first part waits in memory; the others are built again.
        session
            .split_within(&parts, &dir, ops::extract_pages, first, usize::MAX)
            .expect("split");
        for name in [
            "three_partie-01.pdf",
            "three_partie-02.pdf",
            "three_partie-03.pdf",
        ] {
            assert_eq!(
                std::fs::read(dir.join(name)).unwrap(),
                std::fs::read(whole.join(name)).unwrap(),
                "{name}"
            );
        }
        // Nothing held at all: every part is built twice.
        let none = temp_dir("split-capped-none");
        session
            .split_within(&parts, &none, ops::extract_pages, 0, usize::MAX)
            .expect("split");
        assert_eq!(names_in(&none), names_in(&whole));
        for dir in [dir, whole, none] {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A part built again at its turn is read back like the first time: one
    /// that no longer would stops the cut there, and the message counts
    /// what was written.
    #[test]
    fn a_part_built_again_is_checked_like_the_first_time() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static NOTHING_KEPT: AtomicUsize = AtomicUsize::new(0);
        static FIRST_KEPT: AtomicUsize = AtomicUsize::new(0);
        // Two sound parts while checking, then relocated ones.
        fn sound_then_relocated(
            calls: &AtomicUsize,
            doc: &Document<'_>,
            order: &[usize],
        ) -> fyp_core::Result<Vec<u8>> {
            let out = ops::extract_pages(doc, order)?;
            Ok(if calls.fetch_add(1, Ordering::SeqCst) < 2 {
                out
            } else {
                relocated(out)
            })
        }
        fn nothing_kept(doc: &Document<'_>, order: &[usize]) -> fyp_core::Result<Vec<u8>> {
            sound_then_relocated(&NOTHING_KEPT, doc, order)
        }
        fn first_kept(doc: &Document<'_>, order: &[usize]) -> fyp_core::Result<Vec<u8>> {
            sound_then_relocated(&FIRST_KEPT, doc, order)
        }

        let dir = temp_dir("split-rebuilt");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(84, &path, "").expect("open");
        let parts = [vec![0], vec![1]];

        let Err(AppError::Other { message }) =
            session.split_within(&parts, &dir, nothing_kept, 0, usize::MAX)
        else {
            panic!("a part built again unsound was written");
        };
        assert!(message.contains("ne se relit pas tel quel"), "{message}");
        assert!(
            message.ends_with("aucun fichier n'a été écrit"),
            "{message}"
        );
        assert_eq!(names_in(&dir), ["three.pdf"]);

        let first = ops::extract_pages(&session.document().unwrap(), &[0])
            .unwrap()
            .len();
        let Err(AppError::Other { message }) =
            session.split_within(&parts, &dir, first_kept, first, usize::MAX)
        else {
            panic!("a part built again unsound was written");
        };
        assert!(
            message.starts_with("découpage arrêté : 1 partie sur 2"),
            "{message}"
        );
        assert_eq!(names_in(&dir), ["three.pdf", "three_partie-01.pdf"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cap of a cut grows with the document and with the number of
    /// parts, and never overflows.
    #[test]
    fn the_cap_of_a_cut_is_that_of_fyp_split() {
        assert_eq!(most_split_bytes(0, 0), 2 << 30);
        assert_eq!(most_split_bytes(1000, 3), 24_000 + (2 << 30));
        assert_eq!(most_split_bytes(usize::MAX, 2), usize::MAX);
    }

    /// A cut never replaces a file: one name taken is enough for the whole
    /// cut to be refused, before anything is written, and the message
    /// names the files in the way.
    #[test]
    fn splitting_replaces_no_file_and_writes_nothing_then() {
        let dir = temp_dir("split-again");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(90, &path, "").expect("open");
        let parts = [vec![0], vec![1], vec![2]];
        assert_eq!(session.split(&parts, &dir).expect("split").files.len(), 3);
        let before: Vec<u8> = std::fs::read(dir.join("three_partie-02.pdf")).unwrap();

        // The same cut again: every name is taken, nothing is written.
        let Err(AppError::Other { message }) = session.split(&parts, &dir) else {
            panic!("the second cut must be refused");
        };
        for name in ["01", "02", "03"] {
            assert!(
                message.contains(&format!("« three_partie-{name}.pdf »")),
                "{message}"
            );
        }
        assert!(message.contains("aucun fichier n'a été écrit"), "{message}");
        assert_eq!(
            std::fs::read(dir.join("three_partie-02.pdf")).unwrap(),
            before
        );

        // One name taken is enough, and the files that were free stay free.
        std::fs::remove_file(dir.join("three_partie-01.pdf")).unwrap();
        std::fs::remove_file(dir.join("three_partie-03.pdf")).unwrap();
        assert!(session.split(&parts, &dir).is_err());
        assert!(!dir.join("three_partie-01.pdf").exists());
        assert!(!dir.join("three_partie-03.pdf").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a cut refuses before touching the folder: no part, an empty
    /// part, more parts than pages, a page the document has not, a page
    /// twice in one part (`ops::extract_pages`), a folder that is not one.
    #[test]
    fn a_refused_split_writes_nothing() {
        let dir = temp_dir("split-refused");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(100, &path, "").expect("open");
        for parts in [
            vec![],
            vec![vec![0], vec![]],
            vec![vec![0], vec![1], vec![2], vec![0]],
            vec![vec![3]],
            vec![vec![0, 0]],
        ] {
            assert!(
                matches!(session.split(&parts, &dir), Err(AppError::Other { .. })),
                "{parts:?}"
            );
        }
        assert!(session.split(&[vec![0]], &path).is_err(), "not a folder");
        assert!(session.split(&[vec![0]], &dir.join("absent")).is_err());
        // Only three.pdf, still: not one part was written.
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(left, ["three.pdf"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The parts are numbered from 1, with as many digits as their number
    /// needs and never fewer than two, under the name of the document
    /// without its extension.
    #[test]
    fn the_parts_are_named_after_the_document_and_numbered() {
        assert_eq!(part_name("rapport", 0, 3), "rapport_partie-01.pdf");
        assert_eq!(part_name("rapport", 2, 3), "rapport_partie-03.pdf");
        assert_eq!(part_name("rapport", 9, 100), "rapport_partie-010.pdf");
        assert_eq!(part_name("rapport", 99, 100), "rapport_partie-100.pdf");
        assert_eq!(part_name("rapport", 0, 1), "rapport_partie-01.pdf");
        for (name, stem) in [
            ("rapport.pdf", "rapport"),
            ("RAPPORT.PDF", "RAPPORT"),
            ("rapport.final.pdf", "rapport.final"),
            ("sans-extension", "sans-extension"),
            ("rapport.txt", "rapport.txt"),
            ("été 2026.pdf", "été 2026"),
            (".pdf", "document"),
            ("", "document"),
            ("   ", "document"),
        ] {
            assert_eq!(part_stem(name), stem, "{name}");
        }
    }

    /// A refused cut names the files in the way, three at most, and counts
    /// the rest: a banner must say which name is taken without becoming a
    /// list of a hundred.
    #[test]
    fn a_name_taken_is_named_and_the_rest_counted() {
        let dir = Path::new("C:\\docs");
        let message = |names: &[&str]| match conflict(names, dir) {
            AppError::Other { message } => message,
            AppError::WrongPassword => unreachable!(),
        };
        assert_eq!(
            message(&["a.pdf"]),
            "« a.pdf » existe déjà dans C:\\docs ; aucun fichier n'a été écrit"
        );
        assert!(message(&["a.pdf", "b.pdf"]).starts_with("« a.pdf », « b.pdf » existent déjà"));
        assert!(message(&["a", "b", "c", "d"]).contains("« c » et 1 autre existent"));
        assert!(message(&["a", "b", "c", "d", "e"]).contains("et 2 autres existent"));
    }

    /// Merge every page of each of `files` into `session`, as the
    /// application does when no page is chosen.
    fn append(session: &mut Session, files: &[PathBuf]) -> Merged {
        append_pages(session, files, &vec![None; files.len()])
    }

    /// Merge the pages `pages` of each of `files` into `session`, as the
    /// application does.
    fn append_pages(
        session: &mut Session,
        files: &[PathBuf],
        pages: &[Option<Vec<usize>>],
    ) -> Merged {
        let mut merged = merge(&session.bytes, &session.password, files, pages).expect("merge");
        if let Some(rewrite) = merged.rewrite.take() {
            let id = session.id + 1;
            let pages = session.extend(id, rewrite, merged.added).expect("extend");
            merged.rewrite = Some(Rewrite {
                bytes: Vec::new(),
                pages,
            });
        }
        merged
    }

    fn outcomes(merged: &Merged) -> Vec<&SourceOutcome> {
        merged.sources.iter().map(|s| &s.outcome).collect()
    }

    #[test]
    fn merging_appends_the_pages_of_the_files_that_open() {
        let mut session = Session::open(40, &fixture("minimal.pdf"), "").expect("open");
        let before = session.info.pages.clone();
        let merged = append(
            &mut session,
            &[fixture("objstm.pdf"), fixture("bad-offsets.pdf")],
        );
        assert_eq!(merged.added, 2);
        assert_eq!(
            merged
                .sources
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["objstm.pdf", "bad-offsets.pdf"]
        );
        // A damaged file merges, and the report says it was repaired.
        assert!(
            matches!(
                outcomes(&merged)[..],
                [
                    SourceOutcome::Merged {
                        pages: 1,
                        reconstructed: None,
                        encryption: None,
                        signed: false
                    },
                    SourceOutcome::Merged {
                        pages: 1,
                        reconstructed: Some(_),
                        encryption: None,
                        signed: false
                    }
                ]
            ),
            "{:?}",
            outcomes(&merged)
        );
        // The pages of the document come first, unchanged; the others
        // follow, and the document is a clean rewrite.
        assert_eq!(session.id, 41);
        assert_eq!(session.info.pages.len(), 3);
        assert_eq!(session.info.pages[0], before[0]);
        let doc = Document::open(&session.bytes).expect("open the rewrite");
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(doc.relocated_startxref(), None);
        assert_eq!(doc.page_count(), Ok(3));
        // A rotation applies to a merged page as to the others, and saving
        // takes the order the interface holds, merged pages in it or not.
        assert_eq!(turn(&mut session, &[2], 90), [0, 0, 90]);
        let dir = std::env::temp_dir().join(format!("fyp-app-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let out = dir.join("out.pdf");
        assert_eq!(session.save(&[2, 0], &out).expect("save").pages, 2);
        let saved = std::fs::read(&out).unwrap();
        assert_eq!(Document::open(&saved).unwrap().page_count(), Ok(2));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_signed_document_is_announced_opened_or_merged() {
        for (name, signed) in [
            ("signed.pdf", true),
            ("signature-empty.pdf", false),
            ("fields-loop.pdf", false),
        ] {
            let session = Session::open(60, &fixture(name), "").expect("open");
            assert_eq!(session.info.signed, signed, "{name}");
            let mut session = Session::open(61, &fixture("minimal.pdf"), "").expect("open");
            assert!(!session.info.signed);
            let merged = append(&mut session, &[fixture(name)]);
            assert!(
                matches!(outcomes(&merged)[..], [SourceOutcome::Merged { signed: s, .. }] if *s == signed),
                "{name}: {:?}",
                outcomes(&merged)
            );
        }
    }

    #[test]
    fn a_protected_or_refused_file_is_skipped_and_the_others_merged() {
        let mut session = Session::open(50, &fixture("minimal.pdf"), "").expect("open");
        let not_pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let merged = append(
            &mut session,
            &[
                fixture("encrypted-user-password.pdf"),
                not_pdf,
                fixture("absent.pdf"),
                fixture("encrypted-rc4.pdf"),
            ],
        );
        assert!(
            matches!(
                outcomes(&merged)[..],
                [
                    SourceOutcome::Protected,
                    SourceOutcome::Refused { .. },
                    SourceOutcome::Refused { .. },
                    SourceOutcome::Merged {
                        pages: 1,
                        reconstructed: None,
                        encryption: Some(_),
                        signed: false
                    }
                ]
            ),
            "{:?}",
            outcomes(&merged)
        );
        // Each refusal says why; the file with an empty user password is
        // merged, in the clear.
        for source in &merged.sources[1..3] {
            if let SourceOutcome::Refused { message } = &source.outcome {
                assert!(!message.is_empty(), "{}", source.path);
            }
        }
        assert_eq!(merged.added, 1);
        assert_eq!(session.info.pages.len(), 2);
        assert!(Document::open(&session.bytes)
            .expect("open")
            .encryption()
            .is_none());

        // Nothing merges: nothing is rewritten, and the report still says
        // why.
        let bytes = Arc::clone(&session.bytes);
        let none = append(&mut session, &[fixture("encrypted-user-password.pdf")]);
        assert!(none.rewrite.is_none());
        assert_eq!(none.added, 0);
        assert_eq!(outcomes(&none), [&SourceOutcome::Protected]);
        assert!(Arc::ptr_eq(&session.bytes, &bytes));

        // A rewrite whose pages do not add up is not taken.
        let other = merge(&session.bytes, "", &[fixture("minimal.pdf")], &[None]).expect("merge");
        let rewrite = other.rewrite.expect("rewritten");
        assert!(session.extend(52, rewrite, 5).is_err());
        assert_eq!(session.id, 51);
        assert_eq!(session.info.pages.len(), 2);
    }

    /// `count` A4 pages, each showing `<prefix><n>`, `n` from 1: a page can
    /// be told by its text wherever it lands.
    fn labelled(prefix: &str, count: usize) -> Vec<u8> {
        let kids: Vec<String> = (0..count).map(|i| format!("{} 0 R", 3 + 2 * i)).collect();
        let mut objects = vec![
            "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
            format!(
                "<< /Type /Pages /Kids [{}] /Count {count} /MediaBox [0 0 595 842] \
                 /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
                kids.join(" ")
            ),
        ];
        for i in 0..count {
            let text = format!("BT /F1 24 Tf 72 720 Td ({prefix}{}) Tj ET", i + 1);
            objects.push(format!(
                "<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>",
                4 + 2 * i
            ));
            objects.push(format!(
                "<< /Length {} >>\nstream\n{text}\nendstream",
                text.len()
            ));
        }
        let objects: Vec<&str> = objects.iter().map(String::as_str).collect();
        hand_built(&objects)
    }

    /// What each page of the PDF in `bytes` shows ([`labelled`]), in
    /// reading order. The file must read back without repair: no table
    /// rebuilt, no startxref looked around for.
    fn labels(bytes: &[u8]) -> Vec<String> {
        let doc = Document::open(bytes).unwrap();
        assert_eq!(doc.reconstructed(), None);
        assert_eq!(doc.relocated_startxref(), None);
        ops::pages(&doc)
            .unwrap()
            .iter()
            .map(|page| {
                let contents = doc
                    .resolve(page.dict.get(&Name::new("Contents")).unwrap())
                    .unwrap();
                let data = doc.decoded(&contents).unwrap();
                let text = String::from_utf8_lossy(&data);
                text.split('(')
                    .nth(1)
                    .and_then(|rest| rest.split(')').next())
                    .unwrap()
                    .to_owned()
            })
            .collect()
    }

    /// Three documents, pages chosen in each. The document open keeps every
    /// page, as the grid shows it; of each file merged, the pages named, in
    /// the order named, reversed for one. The rewrite reads back without
    /// repair, and the file saved afterwards holds exactly the pages the
    /// grid shows, moved, dropped and turned, in its order.
    #[test]
    fn merging_takes_the_pages_chosen_of_each_file_in_their_order() {
        let dir = temp_dir("merge-chosen");
        let write = |name: &str, bytes: Vec<u8>| {
            let path = dir.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let a = write("a.pdf", labelled("A", 3));
        let b = write("b.pdf", labelled("B", 5));
        let c = write("c.pdf", labelled("C", 4));
        let mut session = Session::open(120, &a, "").expect("open");
        assert_eq!(turn(&mut session, &[1], 90), [0, 90, 0]);

        // « 5-3 » typed for b.pdf, « 1,4 » for c.pdf.
        let merged = append_pages(
            &mut session,
            &[b, c],
            &[Some(vec![4, 3, 2]), Some(vec![0, 3])],
        );
        assert_eq!(merged.added, 5);
        assert!(
            matches!(
                outcomes(&merged)[..],
                [
                    SourceOutcome::Merged { pages: 3, .. },
                    SourceOutcome::Merged { pages: 2, .. }
                ]
            ),
            "{:?}",
            outcomes(&merged)
        );
        assert_eq!(
            labels(&session.bytes),
            ["A1", "A2", "A3", "B5", "B4", "B3", "C1", "C4"]
        );
        assert_eq!(rotations(&session.info.pages), [0, 90, 0, 0, 0, 0, 0, 0]);

        // The grid once pages were moved and dropped: C1, A2, B5, A1.
        let out = dir.join("out.pdf");
        assert_eq!(session.save(&[6, 1, 3, 0], &out).expect("save").pages, 4);
        assert_eq!(
            labels(&std::fs::read(&out).unwrap()),
            ["C1", "A2", "B5", "A1"]
        );
        assert_eq!(rotations_of(&out), [0, 90, 0, 0]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A list of pages that does not fit its file refuses the whole merge,
    /// and says which file and which page: a page asked twice (which
    /// `ops::merge_selected` would take), a page the file has not, an empty
    /// list, or not one list per file. No rewrite comes back, so
    /// `AppState::merge` commits nothing (main.rs). A file that is skipped
    /// keeps its list to itself: the others merge.
    #[test]
    fn a_list_of_pages_that_does_not_fit_refuses_the_whole_merge() {
        let dir = temp_dir("merge-refused");
        let a = dir.join("a.pdf");
        std::fs::write(&a, labelled("A", 1)).unwrap();
        let b = dir.join("b.pdf");
        std::fs::write(&b, labelled("B", 5)).unwrap();
        let mut session = Session::open(130, &a, "").expect("open");
        for (pages, expected) in [
            (
                vec![Some(vec![1, 1])],
                "« b.pdf » : la page 2 est demandée deux fois",
            ),
            (
                vec![Some(vec![0, 5])],
                "« b.pdf » : page 6 hors limites, le fichier a 5 pages",
            ),
            (vec![Some(vec![])], "« b.pdf » : aucune page indiquée"),
            (
                vec![None, None],
                "1 fichier à fusionner mais 2 listes de pages",
            ),
        ] {
            let Err(AppError::Other { message }) =
                merge(&session.bytes, "", std::slice::from_ref(&b), &pages)
            else {
                panic!("{pages:?} was merged");
            };
            assert!(message.starts_with(expected), "{message}");
            assert!(message.ends_with("rien n'a été fusionné"), "{message}");
        }

        let merged = append_pages(
            &mut session,
            &[fixture("encrypted-user-password.pdf"), b],
            &[Some(vec![7]), Some(vec![4])],
        );
        assert!(
            matches!(
                outcomes(&merged)[..],
                [
                    SourceOutcome::Protected,
                    SourceOutcome::Merged { pages: 1, .. }
                ]
            ),
            "{:?}",
            outcomes(&merged)
        );
        assert_eq!(labels(&session.bytes), ["A1", "B5"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What the banner is told of each file chosen: how many pages it
    /// holds, or why the merge will skip it, as the merge itself finds.
    #[test]
    fn the_files_chosen_are_counted_or_said_to_be_skipped() {
        let not_pdf = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let found = candidates(&[
            fixture("mixed12.pdf"),
            fixture("bad-offsets.pdf"),
            fixture("encrypted-user-password.pdf"),
            not_pdf,
            fixture("absent.pdf"),
        ]);
        assert_eq!(
            found.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
            [
                "mixed12.pdf",
                "bad-offsets.pdf",
                "encrypted-user-password.pdf",
                "Cargo.toml",
                "absent.pdf"
            ]
        );
        let statuses: Vec<&CandidateStatus> = found.iter().map(|c| &c.status).collect();
        assert!(
            matches!(
                statuses[..],
                [
                    CandidateStatus::Ready { pages: 12 },
                    CandidateStatus::Ready { pages: 1 },
                    CandidateStatus::Protected,
                    CandidateStatus::Refused { .. },
                    CandidateStatus::Refused { .. }
                ]
            ),
            "{statuses:?}"
        );
        for candidate in &found[3..] {
            if let CandidateStatus::Refused { message } = &candidate.status {
                assert!(!message.is_empty(), "{}", candidate.name);
            }
        }
    }

    #[test]
    fn an_encrypted_document_is_extended_in_the_clear() {
        let mut session =
            Session::open(60, &fixture("encrypted-aes256.pdf"), "owner").expect("open");
        let merged = append(&mut session, &[fixture("minimal.pdf")]);
        assert_eq!(merged.added, 1);
        assert_eq!(session.password, "");
        let doc = Document::open(&session.bytes).expect("open the rewrite");
        assert!(doc.encryption().is_none());
        assert_eq!(doc.page_count(), Ok(2));
    }

    #[test]
    fn an_encrypted_document_is_turned_in_the_clear() {
        let mut session =
            Session::open(20, &fixture("encrypted-aes256.pdf"), "owner").expect("open");
        assert_eq!(turn(&mut session, &[0], 90), [90]);
        // The rewrite needs no password: the next rotation, the renderer
        // and saving take it as it is.
        assert_eq!(session.password, "");
        let doc = Document::open(&session.bytes).expect("open the rewrite");
        assert!(doc.encryption().is_none());
        assert_eq!(turn(&mut session, &[0], 90), [180]);
    }

    #[test]
    fn a_refused_rotation_changes_nothing() {
        let mut session = Session::open(30, &fixture("minimal.pdf"), "").expect("open");
        let before = Arc::clone(&session.bytes);
        // No second page, not a multiple of 90, a page given twice.
        for (pages, degrees) in [(&[1][..], 90), (&[0][..], 45), (&[0, 0][..], 90)] {
            assert!(
                matches!(
                    rotate(&session.bytes, "", pages, degrees),
                    Err(AppError::Other { .. })
                ),
                "{pages:?} by {degrees}"
            );
        }
        // A rewrite with another page count is not taken.
        let other = rotate(&three_pages(), "", &[0], 90).expect("rotate");
        assert!(session.replace(31, other).is_err());
        assert_eq!(session.id, 30);
        assert!(Arc::ptr_eq(&session.bytes, &before));
        assert_eq!(rotations(&session.info.pages), [0]);
    }

    /// `out` with its `startxref` pointing 7 bytes before its table: the
    /// core still finds the table, nearby, and says so
    /// (`Document::relocated_startxref`), as it would for a writer gone
    /// slightly wrong.
    fn relocated(out: Vec<u8>) -> Vec<u8> {
        let key = b"startxref";
        let at = out.windows(key.len()).rposition(|w| w == key).unwrap() + key.len();
        let start = at + out[at..].iter().position(u8::is_ascii_digit).unwrap();
        let end = start
            + out[start..]
                .iter()
                .position(|b| !b.is_ascii_digit())
                .unwrap();
        let offset: usize = std::str::from_utf8(&out[start..end])
            .unwrap()
            .parse()
            .unwrap();
        let mut moved = out[..start].to_vec();
        moved.extend_from_slice((offset - 7).to_string().as_bytes());
        moved.extend_from_slice(&out[end..]);
        moved
    }

    fn extract_relocated(doc: &Document<'_>, order: &[usize]) -> fyp_core::Result<Vec<u8>> {
        ops::extract_pages(doc, order).map(relocated)
    }

    fn rotate_relocated(
        doc: &Document<'_>,
        pages: &[usize],
        degrees: i32,
    ) -> fyp_core::Result<Vec<u8>> {
        ops::rotate(doc, pages, degrees).map(relocated)
    }

    fn merge_relocated(
        docs: &[Document<'_>],
        selections: &[ops::Selection],
    ) -> fyp_core::Result<Vec<u8>> {
        ops::merge_selected(docs, selections).map(relocated)
    }

    /// Every name in `dir`, sorted.
    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Each guard of the window (saving and extracting, cutting, turning,
    /// merging) refuses a result whose `startxref` had to be looked around
    /// for, not only one whose table was rebuilt: nothing is written, the
    /// file in the way keeps its bytes, the document is not changed.
    #[test]
    fn every_guard_refuses_a_result_whose_startxref_was_relocated() {
        let moved = relocated(three_pages());
        let doc = Document::open(&moved).unwrap();
        assert_eq!(doc.reconstructed(), None);
        assert!(doc.relocated_startxref().is_some(), "not relocated");

        let dir = temp_dir("relocated");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let old = dir.join("old.pdf");
        std::fs::write(&old, b"old bytes").unwrap();
        let session = Session::open(120, &path, "").expect("open");

        let Err(AppError::Other { message }) = session.write_pages(&[0], &old, extract_relocated)
        else {
            panic!("a relocated save was written");
        };
        assert!(message.contains("ne se relit pas tel quel"), "{message}");
        assert!(message.ends_with("rien n'a été écrit"), "{message}");
        assert_eq!(std::fs::read(&old).unwrap(), b"old bytes");

        let Err(AppError::Other { message }) =
            session.split_with(&[vec![0], vec![1]], &dir, extract_relocated)
        else {
            panic!("a relocated cut was written");
        };
        assert!(message.contains("ne se relit pas tel quel"), "{message}");
        assert_eq!(names_in(&dir), ["old.pdf", "three.pdf"]);

        let Err(AppError::Other { message }) =
            rotate_with(&session.bytes, "", &[0], 90, rotate_relocated)
        else {
            panic!("a relocated rotation was applied");
        };
        assert!(
            message.contains("la rotation n'a pas été appliquée"),
            "{message}"
        );

        let Err(AppError::Other { message }) = merge_with(
            &session.bytes,
            "",
            &[fixture("minimal.pdf")],
            &[None],
            merge_relocated,
        ) else {
            panic!("a relocated merge was applied");
        };
        assert!(
            message.contains("la fusion n'a pas été appliquée"),
            "{message}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// After `Enregistrer sous…` to `B.pdf`, the window counts the document
    /// as saved: an extraction or a cut never replaces `B.pdf`, however its
    /// path is written, until another file is saved. An extraction is not
    /// a save, and a save that fails is not remembered.
    #[test]
    fn the_file_last_saved_is_protected_like_the_file_open() {
        let dir = temp_dir("last-saved");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        std::fs::create_dir(dir.join("sub")).unwrap();
        let mut session = Session::open(130, &path, "").expect("open");
        let saved = dir.join("B.pdf");
        session.save(&[0, 1, 2], &saved).expect("save");
        let before = std::fs::read(&saved).unwrap();

        let mut same = vec![saved.clone(), dir.join("sub").join("..").join("B.pdf")];
        if cfg!(windows) {
            same.push(dir.join("b.PDF"));
        }
        for target in &same {
            let Err(AppError::Other { message }) = session.extract(&[0], target) else {
                panic!("{}: the file saved was replaced", target.display());
            };
            assert!(
                message.starts_with(
                    "« B.pdf » est le fichier tout juste enregistré, qu'une extraction"
                ),
                "{message}"
            );
            assert!(message.ends_with("Rien n'a été écrit."), "{message}");
            assert_eq!(std::fs::read(&saved).unwrap(), before);
        }

        // A cut whose first part would be the file saved is refused too.
        let part = dir.join("three_partie-01.pdf");
        session.save(&[0], &part).expect("save");
        let Err(AppError::Other { message }) = session.split(&[vec![0], vec![1]], &dir) else {
            panic!("the cut replaced the file saved");
        };
        assert!(message.contains("tout juste enregistré"), "{message}");
        assert!(message.contains("qu'un découpage"), "{message}");

        // Saving elsewhere frees B.pdf; extracting is not saving.
        assert_eq!(session.extract(&[1], &saved).expect("extract").pages, 1);
        let copy = dir.join("copy.pdf");
        session.extract(&[2], &copy).expect("extract");
        session.extract(&[2], &copy).expect("extract again");
        assert!(session.extract(&[2], &part).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A document opened by a relative path, as the command line gives it,
    /// is kept by its absolute path: a folder changed since by a file
    /// picker cannot make it name another file, and an extraction over it
    /// is refused, by whatever path.
    #[test]
    fn a_document_opened_by_a_relative_path_is_kept_absolute() {
        let folder = format!("fyp-app-relative-{}", std::process::id());
        let relative = Path::new("..").join("target").join(&folder);
        let _ = std::fs::remove_dir_all(&relative);
        std::fs::create_dir_all(&relative).unwrap();
        let path = relative.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(140, &path, "").expect("open");
        assert!(session.path.is_absolute(), "{}", session.path.display());
        assert_eq!(
            std::fs::canonicalize(&session.path).unwrap(),
            std::fs::canonicalize(&path).unwrap()
        );
        let full = std::fs::canonicalize(&path).unwrap();
        assert!(session.extract(&[0], &full).is_err());
        assert!(session.extract(&[0], &path).is_err());
        let _ = std::fs::remove_dir_all(&relative);
    }

    /// When a path cannot be made canonical (a volume where Windows gives
    /// no final path), the absolute paths decide: spelt alike, regardless
    /// of case under Windows, it is the file; otherwise nothing can be
    /// concluded and the write is refused. A file that does not exist
    /// replaces nothing; a protected file gone from where it was leaves
    /// nothing to conclude about an existing one.
    #[test]
    fn a_path_that_cannot_be_made_canonical_is_refused_unless_spelt_alike() {
        let dir = temp_dir("not-canonical");
        let open = dir.join("open.pdf");
        let other = dir.join("other.pdf");
        std::fs::write(&open, b"open").unwrap();
        std::fs::write(&other, b"other").unwrap();
        let fails = |path: &Path| -> std::io::Result<PathBuf> {
            if path.file_name() == Some(std::ffi::OsStr::new("open.pdf")) {
                Err(std::io::Error::other("no final path"))
            } else {
                std::fs::canonicalize(path)
            }
        };
        assert_eq!(same_file_with(&other, &open, fails), Sameness::Unknown);
        assert_eq!(same_file_with(&open, &open, fails), Sameness::Same);
        if cfg!(windows) {
            assert_eq!(
                same_file_with(&dir.join("OPEN.PDF"), &open, |p| {
                    Err(std::io::Error::other(format!("{}", p.display())))
                }),
                Sameness::Same
            );
        }
        assert_eq!(
            same_file_with(&dir.join("absent.pdf"), &open, fails),
            Sameness::Different
        );
        // The file open, moved since, maybe to the very name chosen:
        // nothing can be concluded about an existing file; a new one is
        // still written.
        std::fs::rename(&open, dir.join("moved.pdf")).unwrap();
        assert_eq!(same_file(&other, &open), Sameness::Unknown);
        assert_eq!(same_file(&dir.join("moved.pdf"), &open), Sameness::Unknown);
        assert_eq!(same_file(&dir.join("new.pdf"), &open), Sameness::Different);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A cut stopped by the disk says how many parts are written, each
    /// complete, and where; stopped at its first part, that nothing is.
    #[test]
    fn a_cut_stopped_half_way_counts_the_parts_written() {
        let dir = Path::new("dossier");
        let failure = WriteFailure::Io {
            error: std::io::Error::other("no space left on device"),
            existed: false,
        };
        let AppError::Other { message } =
            stopped(&failure, &dir.join("r_partie-03.pdf"), 2, 6, dir)
        else {
            panic!("not a message");
        };
        assert!(
            message.starts_with(
                "découpage arrêté : 2 parties sur 6 déjà écrites, complètes, dans dossier ;"
            ),
            "{message}"
        );
        assert!(message.contains("« r_partie-03.pdf »"), "{message}");
        assert!(message.contains("no space left"), "{message}");
        let AppError::Other { message } = stopped(
            &WriteFailure::Exists,
            &dir.join("r_partie-01.pdf"),
            0,
            6,
            dir,
        ) else {
            panic!("not a message");
        };
        assert!(
            message.ends_with("aucun fichier n'a été écrit"),
            "{message}"
        );
    }

    /// A save over a file another program holds open fails: the file
    /// keeps its bytes, the message says so, and nothing is remembered as
    /// saved.
    #[cfg(windows)]
    #[test]
    fn a_save_over_a_file_held_open_leaves_it_intact() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = temp_dir("held");
        let path = dir.join("three.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let mut session = Session::open(150, &path, "").expect("open");
        let target = dir.join("held.pdf");
        std::fs::write(&target, b"old bytes").unwrap();
        let held = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&target)
            .unwrap();
        let result = session.save(&[0], &target);
        drop(held);
        let Err(AppError::Other { message }) = result else {
            panic!("the file held open was replaced");
        };
        assert!(message.contains("n'a pas été modifié"), "{message}");
        assert_eq!(std::fs::read(&target).unwrap(), b"old bytes");
        assert_eq!(session.last_saved, None);
        assert_eq!(names_in(&dir), ["held.pdf", "three.pdf"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Where [`build_while_a_part_appears`] puts a file of its own, once.
    static APPEAR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

    /// `ops::extract_pages`, but first, once, another program writes the
    /// file named in [`APPEAR`]: a name free when the folder was looked at
    /// is taken by the time the parts are written.
    fn build_while_a_part_appears(
        doc: &Document<'_>,
        order: &[usize],
    ) -> fyp_core::Result<Vec<u8>> {
        if let Some(path) = APPEAR.lock().unwrap().take() {
            std::fs::write(path, b"theirs").unwrap();
        }
        ops::extract_pages(doc, order)
    }

    /// A part whose name another program takes while the cut is built is
    /// not replaced: the parts before it stay, complete, the message counts
    /// them and names the file in the way, which keeps its bytes, and no
    /// temporary is left.
    #[test]
    fn a_part_name_appearing_during_the_cut_is_not_replaced() {
        let dir = temp_dir("split-appears");
        let path = dir.join("doc.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(160, &path, "").expect("open");
        let theirs = dir.join("doc_partie-02.pdf");
        *APPEAR.lock().unwrap() = Some(theirs.clone());
        let Err(AppError::Other { message }) =
            session.split_with(&[vec![0], vec![1]], &dir, build_while_a_part_appears)
        else {
            panic!("the file that appeared was replaced");
        };
        assert!(message.contains("1 partie sur 2 déjà écrite"), "{message}");
        assert!(message.contains("vient d'apparaître"), "{message}");
        assert_eq!(std::fs::read(&theirs).unwrap(), b"theirs");
        assert_eq!(
            names_in(&dir),
            ["doc.pdf", "doc_partie-01.pdf", "doc_partie-02.pdf"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file open, moved since by another program, maybe to the very
    /// name chosen: an extraction over an existing file is refused, in
    /// words that name the file chosen and the file open; a new file is
    /// still written.
    #[test]
    fn an_extraction_after_the_file_open_moved_is_refused_naming_the_target() {
        let dir = temp_dir("moved");
        let path = dir.join("doc.pdf");
        std::fs::write(&path, three_pages()).unwrap();
        let session = Session::open(170, &path, "").expect("open");
        std::fs::rename(&path, dir.join("ailleurs.pdf")).unwrap();
        let other = dir.join("autre.pdf");
        std::fs::write(&other, b"other").unwrap();
        let Err(AppError::Other { message }) = session.extract(&[0], &other) else {
            panic!("an existing file was replaced");
        };
        assert!(
            message.starts_with(
                "impossible de vérifier que « autre.pdf » n'est pas le fichier du document ouvert (« doc.pdf »), qu'une extraction ne remplace jamais ; choisissez un autre nom."
            ),
            "{message}"
        );
        assert_eq!(std::fs::read(&other).unwrap(), b"other");
        assert_eq!(
            session
                .extract(&[0], &dir.join("nouveau.pdf"))
                .expect("extract")
                .pages,
            1
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
