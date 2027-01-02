//! `fyp` — the 4YouPDF command line.
//!
//! Milestone 0.1 commands: `info`, `rewrite`, `modules`. Milestone 0.2:
//! `merge`, `pages extract|delete|rotate`, `split`, on `fyp_core::ops`;
//! `run`, which hands an action to a module in the WebAssembly sandbox.
//! Milestone 0.6: `outline` and `links`, on `fyp_core::navigation`.

#![forbid(unsafe_code)]

mod output;

use std::borrow::Cow;
use std::collections::BTreeMap;

use anyhow::Context;
use clap::{Parser, Subcommand};
use fyp_core::document::Document;
use fyp_core::encryption::{Cipher, Encryption};
use fyp_core::navigation::{self, LinkReader, Rect, Target};
use fyp_core::ops;
use fyp_core::writer::{Writer, XrefStyle};
use fyp_core::xref::SectionKind;
use fyp_host::{HostError, ParamValue, SignatureProblem};
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "fyp", version, about = "4YouPDF — le VLC du PDF")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Show facts about a PDF: header, cross-reference table, page count
    Info {
        /// Path to the PDF
        path: PathBuf,
        /// User or owner password of an encrypted file (empty by default)
        #[arg(long, default_value = "")]
        password: String,
    },
    /// List the bookmarks of a PDF, one per line, indented by level, with
    /// the page or the address each one leads to. Never opens an address.
    Outline {
        /// Path to the PDF
        path: PathBuf,
        /// User or owner password of an encrypted file (empty by default)
        #[arg(long, default_value = "")]
        password: String,
    },
    /// List the links of a PDF, page by page: the clickable area (`/Rect`)
    /// and the page or the address it leads to. Never opens an address.
    Links {
        /// Path to the PDF
        path: PathBuf,
        /// Only this page, 1-based
        #[arg(long)]
        page: Option<usize>,
        /// User or owner password of an encrypted file (empty by default)
        #[arg(long, default_value = "")]
        password: String,
    },
    /// Rewrite a PDF as a clean single-section file: objects unpacked from
    /// object streams, exact stream lengths, regenerated cross-reference
    /// table. Repairs a broken table on the way.
    Rewrite {
        /// PDF to read, sound or broken
        input: PathBuf,
        /// File to write
        output: PathBuf,
        /// Write a cross-reference stream (PDF 1.5) instead of a classic table
        #[arg(long)]
        xref_stream: bool,
        /// User or owner password of an encrypted input (empty by default).
        /// The output is always written in the clear.
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Concatenate several PDFs into one: `fyp merge a.pdf b.pdf -o c.pdf`
    Merge {
        /// PDFs to concatenate, in order
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// Pages to take from one input, 1-based, e.g. `1,3,5-8`, `8-5`
        /// for reverse order, a page twice to repeat it, or `all`. Give it
        /// once per input, in the same order; without it every input gives
        /// all its pages.
        #[arg(long = "pages", value_name = "PAGES")]
        pages: Vec<String>,
        /// File to write
        #[arg(short, long)]
        output: PathBuf,
        /// Password of the encrypted inputs, if any (the output is in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Keep, remove or turn pages: `fyp pages extract in.pdf 1,3,5-8 -o out.pdf`
    Pages {
        #[command(subcommand)]
        op: PagesCmd,
    },
    /// Cut a PDF into several files: `fyp split in.pdf --every 10 -o dir/`
    Split {
        /// PDF to cut
        input: PathBuf,
        /// Pages per part (the last part may be shorter)
        #[arg(long, conflicts_with = "ranges")]
        every: Option<usize>,
        /// Explicit parts, e.g. `1-3,4-6,7`; parts may overlap
        #[arg(long)]
        ranges: Option<String>,
        /// Directory to write the parts into (created if missing)
        #[arg(short, long)]
        output: PathBuf,
        /// Password of an encrypted input (the parts are in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the part files that exist already, even read-only ones
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Run a module's action in the WebAssembly sandbox:
    /// `fyp run merge a.pdf b.pdf -o c.pdf`. The module's result is
    /// re-validated and rewritten by the core before it is written.
    Run {
        /// Action to run, as declared in a module's manifest (e.g. `merge`)
        action: String,
        /// Documents handed to the module, in order
        inputs: Vec<PathBuf>,
        /// File to write
        #[arg(short, long)]
        output: PathBuf,
        /// Parameter of the action, `name=value`; repeat for several
        #[arg(long = "param", value_name = "NAME=VALUE")]
        params: Vec<String>,
        /// Directory containing one sub-directory per module
        #[arg(long, default_value = "plugins")]
        modules: PathBuf,
        /// Module to use when several declare the action, e.g. `org.fouryoupdf.merge`
        #[arg(long)]
        module: Option<String>,
        /// Developer mode: also run a module that the 4YouPDF project did
        /// not sign. Only for a module you wrote or built yourself
        #[arg(long)]
        allow_unsigned: bool,
        /// Password of the encrypted inputs: the host deciphers them and
        /// the module never sees it (the output is in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// List modules found in a directory, whether the 4YouPDF project signed
    /// them, and why some are refused
    Modules {
        /// Directory containing one sub-directory per module
        #[arg(default_value = "plugins")]
        dir: PathBuf,
    },
}

/// One line about how a file is protected, e.g. `révision 4, AES-128, clé 128 bits`.
fn describe_encryption(e: &Encryption) -> String {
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

#[derive(Subcommand)]
enum PagesCmd {
    /// Keep only these pages, in the order given (reordering allowed)
    Extract {
        /// PDF to read
        input: PathBuf,
        /// Pages to keep, 1-based, e.g. `1,3,5-8` or `8-5` for reverse order
        pages: String,
        /// File to write
        #[arg(short, long)]
        output: PathBuf,
        /// Password of an encrypted input (the output is in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Remove these pages
    Delete {
        /// PDF to read
        input: PathBuf,
        /// Pages to remove, 1-based, e.g. `2,4-6`
        pages: String,
        /// File to write
        #[arg(short, long)]
        output: PathBuf,
        /// Password of an encrypted input (the output is in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
    /// Turn these pages clockwise, relative to their current rotation
    Rotate {
        /// PDF to read
        input: PathBuf,
        /// Pages to turn, 1-based, e.g. `2,4`
        pages: String,
        /// Degrees, a multiple of 90 (negative turns counter-clockwise)
        #[arg(long)]
        degrees: i32,
        /// File to write
        #[arg(short, long)]
        output: PathBuf,
        /// Password of an encrypted input (the output is in the clear)
        #[arg(long, default_value = "")]
        password: String,
        /// Replace the file to write if it exists, even a read-only one
        /// (refused otherwise)
        #[arg(long)]
        force: bool,
    },
}

/// Read a file for an operation; the bytes outlive the document.
fn read_input(path: &Path) -> anyhow::Result<Vec<u8>> {
    std::fs::read(path).with_context(|| format!("lecture de {}", path.display()))
}

/// Open a file to read it, with its password, and say when its table had
/// to be rebuilt.
fn open_for_reading<'a>(
    path: &Path,
    bytes: &'a [u8],
    password: &str,
) -> anyhow::Result<Document<'a>> {
    let doc = Document::open_with_password(bytes, password.as_bytes()).map_err(|e| match e {
        fyp_core::Error::WrongPassword => anyhow::anyhow!(
            "{}: fichier chiffré, le mot de passe donné ne l'ouvre pas (--password)",
            path.display()
        ),
        e => anyhow::anyhow!("{}: {e}", path.display()),
    })?;
    if let Some(reason) = doc.reconstructed() {
        println!("{}: xref reconstruite par scan ({reason})", path.display());
    }
    Ok(doc)
}

/// Say, on the standard error, that `doc` is signed: every operation
/// rewrites the file, which its signature no longer covers. Whether the
/// signature is valid is not known.
fn warn_signed(path: &Path, doc: &Document<'_>) {
    if doc.is_signed() {
        eprintln!(
            "attention    {} est signé électroniquement : la signature ne couvrira pas la sortie, gardez l'original",
            path.display()
        );
    }
}

/// Open an input for an operation and say when it is encrypted, as the
/// output of every operation is in the clear, and when it is signed
/// ([`warn_signed`]).
fn open_input<'a>(path: &Path, bytes: &'a [u8], password: &str) -> anyhow::Result<Document<'a>> {
    let doc = open_for_reading(path, bytes, password)?;
    if let Some(e) = doc.encryption() {
        println!(
            "{}: entrée chiffrée ({}) : la sortie est écrite EN CLAIR, sans aucune protection",
            path.display(),
            describe_encryption(&e)
        );
    }
    warn_signed(path, &doc);
    Ok(doc)
}

/// Text from a file, safe to print on one line of a terminal: control
/// characters (line breaks, escape sequences) become spaces.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

/// Where a bookmark or a link leads, for the user: pages counted from 1.
fn describe_target(target: &Target) -> String {
    match target {
        Target::Page { index, .. } => format!("page {}", index + 1),
        Target::Uri(address) => printable(address),
        Target::Unsupported(reason) => {
            let why = match reason.as_str() {
                navigation::NO_TARGET => "sans cible".to_string(),
                navigation::MISSING_PAGE => "page introuvable".to_string(),
                navigation::UNKNOWN_NAME => "destination nommée introuvable".to_string(),
                navigation::RELATIVE_URI => "adresse relative".to_string(),
                navigation::MALFORMED => "cible malformée".to_string(),
                action if action.starts_with('/') => format!("action {action}"),
                scheme if scheme.ends_with(':') => format!("adresse {scheme}"),
                other => printable(other),
            };
            format!("non suivi ({why})")
        }
    }
}

/// A coordinate as written by a person: `72`, `0.5`, `-12.25`; a huge
/// one in scientific notation.
fn coordinate(value: f64) -> String {
    if value.abs() >= 1e9 {
        return format!("{value:e}");
    }
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// A link's area: `[left bottom right top]`.
fn describe_rect(rect: &Rect) -> String {
    format!(
        "[{} {} {} {}]",
        coordinate(rect.left),
        coordinate(rect.bottom),
        coordinate(rect.right),
        coordinate(rect.top)
    )
}

/// Parse a 1-based page list such as `1,3,5-8` or `8-5` into 0-based
/// indices, in the order written. Every number must be within `count`.
fn parse_pages(spec: &str, count: usize) -> anyhow::Result<Vec<usize>> {
    let number = |text: &str| -> anyhow::Result<usize> {
        let n: usize = text
            .trim()
            .parse()
            .map_err(|_| anyhow::anyhow!("numéro de page invalide : « {} »", text.trim()))?;
        if n == 0 || n > count {
            anyhow::bail!(
                "page {n} hors limites : le document a {count} page{}, numérotées de 1 à {count}",
                if count > 1 { "s" } else { "" }
            );
        }
        Ok(n - 1)
    };
    let mut pages = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        match part.split_once('-') {
            Some((from, to)) => {
                let (from, to) = (number(from)?, number(to)?);
                if from <= to {
                    pages.extend(from..=to);
                } else {
                    pages.extend((to..=from).rev());
                }
            }
            None => pages.push(number(part)?),
        }
    }
    if pages.is_empty() {
        anyhow::bail!("aucune page indiquée (exemple : 1,3,5-8)");
    }
    Ok(pages)
}

/// [`parse_pages`] for an operation that takes each page once (extract,
/// delete, rotate): a page typed twice is refused here, in French and from
/// 1, with the words the window uses (`readPages`, app/ui/src/pagerange.ts),
/// before the core would refuse it.
fn parse_pages_once(spec: &str, count: usize) -> anyhow::Result<Vec<usize>> {
    let pages = parse_pages(spec, count)?;
    let mut seen = std::collections::BTreeSet::new();
    for &index in &pages {
        if !seen.insert(index) {
            anyhow::bail!("la page {} est demandée deux fois", index + 1);
        }
    }
    Ok(pages)
}

/// A `--pages` value of `fyp merge`, for one input: `all` for every page
/// of that file, or a 1-based page list such as `1,3,5-8` (see
/// [`parse_pages`], which a merge lets repeat a page).
fn parse_selection(path: &Path, count: usize, spec: &str) -> anyhow::Result<ops::Selection> {
    let spec = spec.trim();
    if spec.eq_ignore_ascii_case("all") {
        return Ok(ops::Selection::All);
    }
    if spec.is_empty() {
        anyhow::bail!(
            "{}: aucune page indiquée (exemple : 1,3,5-8, ou « all » pour tout le fichier)",
            path.display()
        );
    }
    parse_pages(spec, count)
        .map(ops::Selection::Pages)
        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

/// Parse `1-3,4-6,7` into 0-based ranges, end excluded.
fn parse_ranges(spec: &str, count: usize) -> anyhow::Result<Vec<std::ops::Range<usize>>> {
    let mut ranges = Vec::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let pages = parse_pages(part, count)?;
        let (first, last) = (pages[0], pages[pages.len() - 1]);
        if first > last {
            anyhow::bail!("plage à l'envers : « {part} »");
        }
        ranges.push(first..last + 1);
    }
    if ranges.is_empty() {
        anyhow::bail!("aucune plage indiquée (exemple : 1-3,4-6)");
    }
    Ok(ranges)
}

/// A result about to be written opens as it is: no reconstruction, and a
/// `startxref` that points at its cross-reference section (ISO 32000-2,
/// 7.5.5) rather than one the reader found nearby. Checked before the
/// file is written, so that a refused result writes nothing.
fn check_result<'a>(output: &Path, bytes: &'a [u8]) -> anyhow::Result<Document<'a>> {
    let check = Document::open(bytes)
        .map_err(|e| anyhow::anyhow!("{}: relecture impossible: {e}", output.display()))?;
    if let Some(reason) = check.reconstructed() {
        anyhow::bail!(
            "{}: le résultat a dû être réparé à la relecture ({reason}) : rien n'a été écrit",
            output.display()
        );
    }
    if let Some(at) = check.relocated_startxref() {
        anyhow::bail!(
            "{}: le résultat n'est pas sain, son startxref manque la table, trouvée à l'offset {at} : rien n'a été écrit",
            output.display()
        );
    }
    Ok(check)
}

/// Most bytes of parts `fyp split` keeps between checking and writing them.
const KEPT_PARTS: usize = 1 << 30;

/// The parts of a split, all built and checked before the first is written.
/// Every part of a sound document may carry the same fonts and images: those
/// that do not fit in memory together are built again when their turn comes.
struct Parts<'d, 'a> {
    doc: &'d Document<'a>,
    ranges: &'d [Range<usize>],
    /// One per range, `None` when it must be built again.
    kept: Vec<Option<Vec<u8>>>,
    /// What no part carries (`ops::left_by_parts`); `None` when it could
    /// not be counted.
    left: Option<ops::Leftovers>,
}

impl<'d, 'a> Parts<'d, 'a> {
    /// `keep` is the most bytes held in memory, `most` the most the parts
    /// take on the disk; `check` accepts or refuses part `i`.
    fn build(
        doc: &'d Document<'a>,
        ranges: &'d [Range<usize>],
        keep: usize,
        most: usize,
        check: impl Fn(usize, &[u8]) -> anyhow::Result<()>,
    ) -> anyhow::Result<Self> {
        let mut parts = Parts {
            doc,
            ranges,
            kept: Vec::with_capacity(ranges.len()),
            left: None,
        };
        let (mut total, mut held) = (0_usize, 0_usize);
        for (i, range) in ranges.iter().enumerate() {
            let mut part = extract_range(doc, range)?.0;
            total = total.saturating_add(part.len());
            if total > most {
                anyhow::bail!(
                    "les parties pèseraient plus de {} Mio au total, bien plus que ce fichier ne le justifie : rien n'a été écrit",
                    most >> 20
                );
            }
            check(i, &part)?;
            // The first parts only: built again, the others then read what
            // they read here, in the same order, and meet no other limit.
            let fits =
                parts.kept.iter().all(Option::is_some) && held.saturating_add(part.len()) <= keep;
            if fits {
                part.shrink_to_fit();
                held += part.len();
            }
            parts.kept.push(fits.then_some(part));
        }
        // Counting may meet a limit that no part meets: the parts are
        // written all the same.
        parts.left = ops::left_by_parts(doc, ranges).ok();
        Ok(parts)
    }

    /// Build the parts not kept from `doc` from now on: the same document,
    /// opened again, so that what the checks read is not held against it.
    fn build_again_from(&mut self, doc: &'d Document<'a>) {
        self.doc = doc;
    }

    /// Part `i`, handed over: memory holds it no longer.
    fn take(&mut self, i: usize) -> anyhow::Result<Vec<u8>> {
        match self.kept[i].take() {
            Some(part) => Ok(part),
            None => Ok(extract_range(self.doc, &self.ranges[i])?.0),
        }
    }
}

fn extract_range(
    doc: &Document<'_>,
    range: &Range<usize>,
) -> fyp_core::Result<(Vec<u8>, ops::Leftovers)> {
    ops::extract_pages_reporting(doc, &range.clone().collect::<Vec<_>>())
}

/// Say, on the standard error, what a copy of some pages did not carry
/// over (`ops::Leftovers`): one line per family, nothing when everything
/// was carried.
fn say_leftovers(left: &ops::Leftovers) {
    for line in leftover_lines(left) {
        eprintln!("non repris   {line}");
    }
    if let Some(line) = unread_line(&left.unread) {
        eprintln!("attention    {line}");
    }
}

/// The pages that kept every resource listed for them because their content
/// could not be read (`ops::Leftovers::unread`): they may bring an image or
/// a text of another page.
fn unread_line(unread: &[(usize, usize)]) -> Option<String> {
    let several_files = unread.iter().any(|(document, _)| *document > 0);
    let named: Vec<String> = unread
        .iter()
        .take(8)
        .map(|(document, page)| {
            if several_files {
                format!("{} (fichier {})", page + 1, document + 1)
            } else {
                format!("{}", page + 1)
            }
        })
        .collect();
    let more = match unread.len() - named.len() {
        0 => String::new(),
        more => format!(" et {more} de plus"),
    };
    let (pages, kept) = match unread.len() {
        0 => return None,
        1 => ("la page", "n'a pas pu être lue en entier : elle garde"),
        _ => (
            "les pages",
            "n'ont pas pu être lues en entier : elles gardent",
        ),
    };
    Some(format!(
        "{pages} {}{more} {kept} toutes les ressources que le fichier d'origine leur associe, peut-être des images ou du texte d'autres pages",
        named.join(", ")
    ))
}

fn leftover_lines(left: &ops::Leftovers) -> Vec<String> {
    let counted = |count: usize, one: &str, many: &str| {
        format!("{count} {}", if count > 1 { many } else { one })
    };
    let mut lines = Vec::new();
    if left.fields > 0 {
        lines.push(counted(
            left.fields,
            "champ de formulaire sans case sur une page gardée",
            "champs de formulaire sans case sur une page gardée",
        ));
    }
    if left.structure > 0 {
        lines.push(counted(
            left.structure,
            "élément de structure sans contenu sur une page gardée (texte pour lecteurs d'écran)",
            "éléments de structure sans contenu sur une page gardée (texte pour lecteurs d'écran)",
        ));
    }
    if left.bookmarks > 0 {
        lines.push(counted(
            left.bookmarks,
            "signet qui ne mène à aucune page gardée",
            "signets qui ne mènent à aucune page gardée",
        ));
    }
    if left.resources > 0 {
        lines.push(counted(
            left.resources,
            "ressource (image, police, dessin) qu'aucune page gardée n'emploie",
            "ressources (images, polices, dessins) qu'aucune page gardée n'emploie",
        ));
    }
    if left.attachments {
        lines.push("les pièces jointes du document".into());
    }
    if left.scripts {
        lines.push("les scripts et actions du document".into());
    }
    if !left.entries.is_empty() {
        // Names from the file: shown inert, and not without end.
        let shown: Vec<String> = left
            .entries
            .iter()
            .take(8)
            .map(|entry| printable(&entry.chars().take(64).collect::<String>()))
            .collect();
        let more = left.entries.len() - shown.len();
        lines.push(format!(
            "des rubriques du document : {}{}",
            shown.join(", "),
            if more > 0 {
                format!(" et {more} de plus")
            } else {
                String::new()
            }
        ));
    }
    lines
}

/// Most bytes the parts of one split take on the disk: each may carry the
/// whole source, its compressed objects written out (the structure tree of a
/// tagged document), not a few kilobytes that unfold in thousands of parts.
fn most_split_bytes(source: usize, parts: usize) -> usize {
    source
        .saturating_mul(8)
        .saturating_mul(parts)
        .saturating_add(2 << 30)
}

/// Check an operation's result, write it whole (see [`output`]), and
/// report.
fn write_result(output: &Path, bytes: &[u8], force: bool) -> anyhow::Result<()> {
    let check = check_result(output, bytes)?;
    output::write_atomic(output, bytes, force)?;
    println!(
        "écrit        {} ({} octets, PDF {}, {} page{})",
        output.display(),
        bytes.len(),
        check.version(),
        check.page_count().unwrap_or(0),
        if check.page_count().unwrap_or(0) > 1 {
            "s"
        } else {
            ""
        }
    );
    Ok(())
}

fn page_count(path: &Path, doc: &Document<'_>) -> anyhow::Result<usize> {
    ops::pages(doc)
        .map(|p| p.len())
        .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))
}

/// A host error as the user reads it: the host's message and, for the
/// refusals the user can act on, what to change.
fn explain(e: &HostError) -> String {
    let hint = match e {
        HostError::LimitAboveCeiling { limit, ceiling, .. } => {
            let unit = if *limit == "timeout_ms" { "ms" } else { "Mio" };
            format!(
                "ce module demande plus que ce que l'hôte accorde : `{limit}` doit valoir au plus {ceiling} {unit} dans son manifest.toml"
            )
        }
        HostError::ModuleTooComplex { .. } => {
            "ce module est trop complexe pour être compilé sans risque ; rien n'a été compilé ni exécuté. Les plafonds, pour son auteur : docs/plugin-manifest.md".to_string()
        }
        HostError::HostMemoryExhausted { budget_mib, .. } => format!(
            "la mémoire du module, sa réponse et la re-validation de celle-ci ont dépassé les {budget_mib} Mio que l'hôte accorde à l'ensemble des modules"
        ),
        HostError::DuplicateId { id, .. } => format!(
            "tant que plusieurs dossiers déclarent `{id}`, aucun n'est chargé : retirer les copies en trop, ou changer l'`id` de leur manifest.toml"
        ),
        HostError::Unsigned { problem, .. } => format!(
            "{}. Rien n'a été exécuté. Pour un module écrit ou construit soi-même, l'option --allow-unsigned (mode développeur) le lance quand même",
            describe_signature(*problem)
        ),
        _ => return e.to_string(),
    };
    format!("{e}\n({hint})")
}

/// Why a module does not count as signed, as the user reads it.
fn describe_signature(problem: SignatureProblem) -> &'static str {
    match problem {
        SignatureProblem::Missing => {
            "ce module n'est pas signé par le projet 4YouPDF : rien ne dit qui l'a fait"
        }
        SignatureProblem::Malformed => "le fichier de signature de ce module est illisible",
        SignatureProblem::NoProjectKey => {
            "ce module porte une signature, mais cette version de fyp ne contient pas encore la clé du projet et ne peut pas la vérifier"
        }
        SignatureProblem::OtherKey => {
            "ce module est signé par une autre clé que celle du projet 4YouPDF"
        }
        SignatureProblem::Mismatch => {
            "la signature de ce module ne correspond pas à ses fichiers : ils ont été modifiés après la signature, ou elle est fausse"
        }
    }
}

/// The signature column of `fyp modules`.
fn signature_state(module: &fyp_host::DiscoveredModule) -> String {
    match module.check_signature() {
        Ok(()) => "signé par le projet".into(),
        Err(HostError::Unsigned { problem, .. }) => match problem {
            SignatureProblem::Missing => "non signé".into(),
            SignatureProblem::Malformed => "signature illisible".into(),
            SignatureProblem::NoProjectKey => "signature non vérifiable".into(),
            SignatureProblem::OtherKey => "signé par une autre clé".into(),
            SignatureProblem::Mismatch => "signature fausse".into(),
        },
        Err(HostError::Io { path, .. }) => {
            let file = path.file_name().unwrap_or_default().to_string_lossy();
            format!("{file} illisible")
        }
        Err(_) => "refusé au chargement".into(),
    }
}

/// `fyp run`: find the module declaring `action`, hand it the inputs in
/// its sandbox, return the re-validated result. `allow_unsigned` is the
/// developer mode: it says at each run what it lets through.
#[allow(clippy::too_many_arguments)]
fn run_action(
    action: &str,
    inputs: &[PathBuf],
    params: &[String],
    modules: &Path,
    module: Option<&str>,
    allow_unsigned: bool,
    password: &str,
) -> anyhow::Result<Vec<u8>> {
    let (found, refused) = fyp_host::discover(modules);
    let candidates: Vec<&fyp_host::DiscoveredModule> = found
        .iter()
        .filter(|m| module.is_none_or(|id| m.manifest.id == id))
        .filter(|m| m.manifest.actions.iter().any(|a| a.id == action))
        .collect();
    let chosen = match candidates.as_slice() {
        [one] => *one,
        [] => {
            for e in &refused {
                eprintln!("refusé: {}", explain(e));
            }
            anyhow::bail!(
                "aucun module accepté dans {} ne déclare l'action « {action} »",
                modules.display()
            )
        }
        several => anyhow::bail!(
            "plusieurs modules déclarent l'action « {action} » : {} (préciser --module)",
            several
                .iter()
                .map(|m| m.manifest.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    };
    let declared = chosen
        .manifest
        .actions
        .iter()
        .find(|a| a.id == action)
        .map(|a| a.params.as_slice())
        .unwrap_or_default();
    let mut values = BTreeMap::new();
    for param in params {
        let Some((name, text)) = param.split_once('=') else {
            anyhow::bail!("paramètre « {param} » : écrire nom=valeur");
        };
        let Some(spec) = declared.iter().find(|p| p.id == name) else {
            anyhow::bail!("l'action « {action} » n'a pas de paramètre « {name} »");
        };
        let value = ParamValue::parse(spec.kind, text)
            .map_err(|e| anyhow::anyhow!("paramètre « {name} » : {e}"))?;
        values.insert(name.to_string(), value);
    }

    let files: Vec<Vec<u8>> = inputs
        .iter()
        .map(|p| read_input(p))
        .collect::<anyhow::Result<_>>()?;
    let mut documents: Vec<Cow<'_, [u8]>> = Vec::with_capacity(files.len());
    for (path, bytes) in inputs.iter().zip(&files) {
        let doc = open_input(path, bytes, password)?;
        // The module never receives a password: an encrypted input is
        // deciphered here and handed over in the clear.
        if doc.encryption().is_some() {
            let clear = Writer::new(doc.version())
                .write(&doc)
                .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            documents.push(Cow::Owned(clear));
        } else {
            documents.push(Cow::Borrowed(bytes));
        }
    }

    let mut host = fyp_host::Host::new().map_err(|e| anyhow::anyhow!("{e}"))?;
    if allow_unsigned {
        host = host.accept_unsigned();
    }
    let loaded = host.load(chosen).map_err(|e| match e {
        HostError::Io { ref path, .. } if path.ends_with(fyp_host::MODULE_FILE) => anyhow::anyhow!(
            "{e}\n(les modules du dépôt se construisent avec : python tools/build_modules.py)"
        ),
        e => anyhow::anyhow!("{}", explain(&e)),
    })?;
    if let Some(problem) = loaded.signature_problem() {
        eprintln!(
            "ATTENTION    mode développeur : {}. Il se présente comme « {} », ce que rien ne prouve",
            describe_signature(problem),
            chosen.manifest.id
        );
    } else if allow_unsigned {
        eprintln!(
            "mode développeur : ce module est signé par le projet, --allow-unsigned est inutile"
        );
    }
    let permissions: Vec<String> = chosen
        .manifest
        .permissions
        .iter()
        .map(|p| format!("{p:?}"))
        .collect();
    println!(
        "module       {} {} (sandbox WebAssembly, permissions [{}])",
        chosen.manifest.id,
        chosen.manifest.version,
        permissions.join(", ")
    );
    let refs: Vec<&[u8]> = documents.iter().map(|d| d.as_ref()).collect();
    let result = loaded
        .run(action, &values, &refs)
        .map_err(|e| anyhow::anyhow!("{}", explain(&e)))?;
    if !result.diagnostics.trim().is_empty() {
        eprintln!("module (stderr) : {}", result.diagnostics.trim_end());
    }
    match &result.reconstructed {
        Some(reason) => println!(
            "revalidé     document du module reconstruit ({reason}), puis réécrit par le noyau"
        ),
        None => println!("revalidé     document du module relu et réécrit par le noyau"),
    }
    Ok(result.document)
}

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    match cli.command {
        Cmd::Merge {
            inputs,
            pages,
            output,
            password,
            force,
        } => {
            output::ensure_writable(&output, force)?;
            if !pages.is_empty() && pages.len() != inputs.len() {
                let plural = |n: usize| if n > 1 { "s" } else { "" };
                anyhow::bail!(
                    "--pages : une sélection par fichier, dans le même ordre ({} fichier{}, {} sélection{}) ; « all » prend tout un fichier",
                    inputs.len(),
                    plural(inputs.len()),
                    pages.len(),
                    plural(pages.len())
                );
            }
            let files: Vec<Vec<u8>> = inputs
                .iter()
                .map(|p| read_input(p))
                .collect::<anyhow::Result<_>>()?;
            let docs: Vec<Document<'_>> = inputs
                .iter()
                .zip(&files)
                .map(|(path, bytes)| open_input(path, bytes, &password))
                .collect::<anyhow::Result<_>>()?;
            let selections: Vec<ops::Selection> = if pages.is_empty() {
                vec![ops::Selection::All; docs.len()]
            } else {
                inputs
                    .iter()
                    .zip(&docs)
                    .zip(&pages)
                    .map(|((path, doc), spec)| {
                        let count = page_count(path, doc)?;
                        // The next files are counted before this one is
                        // read again: it keeps nothing decoded meanwhile.
                        doc.release_decoded();
                        parse_selection(path, count, spec)
                    })
                    .collect::<anyhow::Result<_>>()?
            };
            let (out, left) = ops::merge_selected_reporting(&docs, &selections)
                .map_err(|e| anyhow::anyhow!("fusion : {e}"))?;
            write_result(&output, &out, force)?;
            say_leftovers(&left);
        }
        Cmd::Pages { op } => match op {
            PagesCmd::Extract {
                input,
                pages,
                output,
                password,
                force,
            } => {
                output::ensure_writable(&output, force)?;
                let bytes = read_input(&input)?;
                let doc = open_input(&input, &bytes, &password)?;
                let indices = parse_pages_once(&pages, page_count(&input, &doc)?)?;
                let (out, left) = ops::extract_pages_reporting(&doc, &indices)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
                write_result(&output, &out, force)?;
                say_leftovers(&left);
            }
            PagesCmd::Delete {
                input,
                pages,
                output,
                password,
                force,
            } => {
                output::ensure_writable(&output, force)?;
                let bytes = read_input(&input)?;
                let doc = open_input(&input, &bytes, &password)?;
                let indices = parse_pages_once(&pages, page_count(&input, &doc)?)?;
                let (out, left) = ops::delete_pages_reporting(&doc, &indices)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
                write_result(&output, &out, force)?;
                say_leftovers(&left);
            }
            PagesCmd::Rotate {
                input,
                pages,
                degrees,
                output,
                password,
                force,
            } => {
                output::ensure_writable(&output, force)?;
                let bytes = read_input(&input)?;
                let doc = open_input(&input, &bytes, &password)?;
                let indices = parse_pages_once(&pages, page_count(&input, &doc)?)?;
                let out = ops::rotate(&doc, &indices, degrees)
                    .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
                write_result(&output, &out, force)?;
            }
        },
        Cmd::Split {
            input,
            every,
            ranges,
            output,
            password,
            force,
        } => {
            let bytes = read_input(&input)?;
            let doc = open_input(&input, &bytes, &password)?;
            let count = page_count(&input, &doc)?;
            let ranges = match (every, ranges) {
                (Some(n), _) if n > 0 => ops::ranges_every(count, n),
                (Some(_), _) => anyhow::bail!("--every doit être au moins 1"),
                (None, Some(spec)) => parse_ranges(&spec, count)?,
                (None, None) => anyhow::bail!("indiquer --every N ou --ranges 1-3,4-6"),
            };
            let stem = input
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "partie".into());
            let names: Vec<PathBuf> = ranges
                .iter()
                .map(|range| {
                    output.join(format!(
                        "{stem}-{:03}-{:03}.pdf",
                        range.start + 1,
                        range.end
                    ))
                })
                .collect();
            // Every part is checked before the first is written: a part
            // that exists stops the split before it starts.
            let mut seen = std::collections::BTreeSet::new();
            for (name, range) in names.iter().zip(&ranges) {
                // Two equal ranges would give one file, written twice.
                if !seen.insert(name) {
                    anyhow::bail!(
                        "la plage {}-{} est demandée deux fois : rien n'a été écrit",
                        range.start + 1,
                        range.end
                    );
                }
                output::ensure_writable(name, force)?;
            }
            // Every part passes the guard before the first is written:
            // only a failure of the disk can stop a split half way.
            let again;
            let most = most_split_bytes(bytes.len(), ranges.len());
            let mut parts = Parts::build(&doc, &ranges, KEPT_PARTS, most, |i, part| {
                check_result(&names[i], part).map(drop)
            })
            .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
            if parts.kept.iter().any(Option::is_none) {
                doc.release_decoded();
                again = Document::open_with_password(&bytes, password.as_bytes())
                    .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
                parts.build_again_from(&again);
            }
            std::fs::create_dir_all(&output)
                .with_context(|| format!("création de {}", output.display()))?;
            for (written, name) in names.iter().enumerate() {
                // Each part is written whole or not at all: a failure
                // leaves the parts before it complete, and says so.
                let part = parts.take(written);
                part.and_then(|part| write_result(name, &part, force)).map_err(|e| {
                    if written == 0 {
                        e
                    } else {
                        anyhow::anyhow!(
                            "{e}\n(découpage arrêté : {written} partie{} sur {} déjà écrite{}, complète{}, dans {})",
                            if written > 1 { "s" } else { "" },
                            names.len(),
                            if written > 1 { "s" } else { "" },
                            if written > 1 { "s" } else { "" },
                            output.display()
                        )
                    }
                })?;
            }
            println!("{} fichier(s) dans {}", names.len(), output.display());
            match &parts.left {
                Some(left) => say_leftovers(left),
                None => {
                    eprintln!(
                        "non repris   ce que les parties ne reprennent pas du document n'a pas pu être compté"
                    );
                    eprintln!(
                        "attention    des parties gardent peut-être des images ou du texte d'autres pages : cela n'a pas pu être vérifié"
                    );
                }
            }
        }
        Cmd::Outline { path, password } => {
            let bytes = read_input(&path)?;
            let doc = open_for_reading(&path, &bytes, &password)?;
            let items = navigation::outline(&doc)
                .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            if items.is_empty() {
                println!("aucun signet");
            }
            for item in items {
                println!(
                    "{}{} → {}",
                    "  ".repeat(item.level),
                    printable(&item.title),
                    describe_target(&item.target)
                );
            }
        }
        Cmd::Links {
            path,
            page,
            password,
        } => {
            let bytes = read_input(&path)?;
            let doc = open_for_reading(&path, &bytes, &password)?;
            let failed = |e| anyhow::anyhow!("{}: {e}", path.display());
            let mut reader = LinkReader::new(&doc).map_err(failed)?;
            let count = reader.pages().len();
            let indices: Vec<usize> = match page {
                Some(n) if n >= 1 && n <= count => vec![n - 1],
                Some(n) => anyhow::bail!(
                    "--page {n} : le document a {count} page{}",
                    if count > 1 { "s" } else { "" }
                ),
                None => (0..count).collect(),
            };
            let mut any = false;
            for index in indices {
                let links = reader.links(index).map_err(failed)?;
                if links.is_empty() {
                    // Asked for one page: say it has none. Over the
                    // whole document, a page without links is left out.
                    if page.is_some() {
                        println!("page {} : aucun lien", index + 1);
                    }
                    continue;
                }
                any = true;
                println!("page {}", index + 1);
                for link in links {
                    println!(
                        "  {} → {}",
                        describe_rect(&link.rect),
                        describe_target(&link.target)
                    );
                }
            }
            if !any && page.is_none() {
                println!("aucun lien");
            }
        }
        Cmd::Info { path, password } => {
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            let info = fyp_core::version::quick_info(&bytes)
                .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
            println!("fichier      {}", path.display());
            println!("taille       {} octets", bytes.len());
            if info.header_present {
                println!("version      PDF {}", info.version);
            } else {
                println!(
                    "version      PDF {} (supposée : en-tête %PDF absent)",
                    info.version
                );
            }
            if info.header_offset > 0 {
                println!(
                    "en-tête      décalé de {} octets (toléré)",
                    info.header_offset
                );
            }
            match info.startxref {
                Some(off) => println!("startxref    {off}"),
                None => println!("startxref    absent (reconstruction nécessaire)"),
            }
            // The quick facts stay useful when the structure cannot be read
            // (broken table, unsupported filter): report instead of failing.
            let opened = Document::open_with_password(&bytes, password.as_bytes());
            // The guess of `quick_info` (an `/Encrypt` near the end) is only
            // worth showing when the document itself could not answer.
            match &opened {
                Ok(doc) if doc.encryption().is_some() => {}
                Ok(_) => println!("chiffré      non"),
                Err(_) => println!(
                    "chiffré      {}",
                    if info.looks_encrypted {
                        "probablement"
                    } else {
                        "non"
                    }
                ),
            }
            println!(
                "%%EOF        {}",
                if info.has_eof_marker {
                    "présent"
                } else {
                    "absent"
                }
            );
            match opened {
                Ok(doc) => {
                    if let Some(e) = doc.encryption() {
                        println!("chiffrement  {}", describe_encryption(&e));
                    }
                    println!(
                        "signé        {}",
                        if doc.is_signed() {
                            "oui (signature présente, validité non vérifiée)"
                        } else {
                            "non"
                        }
                    );
                    if let Some(at) = doc.relocated_startxref() {
                        println!(
                            "startxref    faux, table trouvée à l'offset {at} (toléré, sans reconstruction)"
                        );
                    }
                    // A repaired file must never pass for a sound one: say
                    // why the declared table was dropped.
                    match doc.reconstructed() {
                        Some(reason) => println!(
                            "xref         reconstruite par scan (table déclarée inutilisable : {reason})"
                        ),
                        None => {
                            // Kind of the newest section, the one `startxref` points to.
                            let kind = match doc.xref().kind() {
                                SectionKind::Table => "table classique",
                                SectionKind::Stream => "flux xref",
                                SectionKind::Hybrid => "hybride (table + /XRefStm)",
                                SectionKind::Reconstructed => "reconstruite par scan",
                            };
                            println!("section xref {kind}");
                        }
                    }
                    println!("objets       {} dans la xref", doc.xref().object_count());
                    match doc.page_count() {
                        Ok(n) => println!("pages        {n}"),
                        Err(e) => println!("pages        illisible ({e})"),
                    }
                }
                Err(fyp_core::Error::WrongPassword) => {
                    println!("structure    chiffrée, mot de passe requis (--password)")
                }
                Err(e) => println!("structure    illisible ({e})"),
            }
        }
        Cmd::Rewrite {
            input,
            output,
            xref_stream,
            password,
            force,
        } => {
            output::ensure_writable(&output, force)?;
            let bytes =
                std::fs::read(&input).with_context(|| format!("reading {}", input.display()))?;
            let doc =
                Document::open_with_password(&bytes, password.as_bytes()).map_err(|e| match e {
                    fyp_core::Error::WrongPassword => anyhow::anyhow!(
                        "{}: fichier chiffré, le mot de passe donné ne l'ouvre pas (--password)",
                        input.display()
                    ),
                    e => anyhow::anyhow!("{}: {e}", input.display()),
                })?;
            if let Some(reason) = doc.reconstructed() {
                println!("xref d'entrée reconstruite par scan ({reason})");
            }
            // The writer does not encrypt yet: say so, every time, before
            // the file lands on disk.
            if let Some(e) = doc.encryption() {
                println!(
                    "chiffrement  entrée chiffrée ({}) : la sortie est écrite EN CLAIR, sans aucune protection",
                    describe_encryption(&e)
                );
            }
            warn_signed(&input, &doc);
            let style = if xref_stream {
                XrefStyle::Stream
            } else {
                XrefStyle::Table
            };
            let writer = Writer::new(doc.version()).xref_style(style);
            let out = writer
                .write(&doc)
                .map_err(|e| anyhow::anyhow!("{}: {e}", input.display()))?;
            // The result must open without repair and with a sound
            // `startxref` before it reaches the disk.
            let check = check_result(&output, &out)?;
            output::write_atomic(&output, &out, force)?;
            println!(
                "écrit        {} ({} octets, PDF {}, {})",
                output.display(),
                out.len(),
                writer.version(),
                match style {
                    XrefStyle::Table => "table classique",
                    XrefStyle::Stream => "flux xref",
                }
            );
            println!("objets       {}", check.xref().object_count());
            match check.page_count() {
                Ok(n) => println!("pages        {n}"),
                Err(e) => println!("pages        illisible ({e})"),
            }
        }
        Cmd::Run {
            action,
            inputs,
            output,
            params,
            modules,
            module,
            allow_unsigned,
            password,
            force,
        } => {
            output::ensure_writable(&output, force)?;
            let document = run_action(
                &action,
                &inputs,
                &params,
                &modules,
                module.as_deref(),
                allow_unsigned,
                &password,
            )?;
            write_result(&output, &document, force)?;
        }
        Cmd::Modules { dir } => {
            let (found, errors) = fyp_host::discover(&dir);
            for m in &found {
                let perms: Vec<String> = m
                    .manifest
                    .permissions
                    .iter()
                    .map(|p| format!("{p:?}"))
                    .collect();
                println!(
                    "{:<24} {:<12} {:<24} {:?} [{}]",
                    m.manifest.id,
                    m.manifest.version,
                    signature_state(m),
                    m.manifest.runtime,
                    perms.join(", ")
                );
            }
            for e in &errors {
                eprintln!("refusé: {}", explain(e));
            }
            println!(
                "{} module(s) trouvé(s), {} refusé(s)",
                found.len(),
                errors.len()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::panic, clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn what_a_copy_left_is_said_family_by_family() {
        assert!(leftover_lines(&ops::Leftovers::default()).is_empty());
        let left = ops::Leftovers {
            fields: 1,
            structure: 2,
            bookmarks: 3,
            attachments: true,
            scripts: true,
            entries: vec!["/PieceInfo".into()],
            resources: 4,
            unread: Vec::new(),
        };
        assert_eq!(
            leftover_lines(&left),
            [
                "1 champ de formulaire sans case sur une page gardée",
                "2 éléments de structure sans contenu sur une page gardée (texte pour lecteurs d'écran)",
                "3 signets qui ne mènent à aucune page gardée",
                "4 ressources (images, polices, dessins) qu'aucune page gardée n'emploie",
                "les pièces jointes du document",
                "les scripts et actions du document",
                "des rubriques du document : /PieceInfo",
            ]
        );
    }

    #[test]
    fn the_pages_that_could_not_be_read_are_named_as_the_sources_count_them() {
        assert_eq!(unread_line(&[]), None);
        let one = unread_line(&[(0, 4)]).unwrap();
        assert!(one.starts_with("la page 5 n'a pas pu être lue"), "{one}");
        let two = unread_line(&[(0, 4), (1, 0)]).unwrap();
        assert!(
            two.starts_with("les pages 5 (fichier 1), 1 (fichier 2) n'ont pas pu"),
            "{two}"
        );
        let many: Vec<(usize, usize)> = (0..12).map(|page| (0, page)).collect();
        let many = unread_line(&many).unwrap();
        assert!(many.contains("7, 8 et 4 de plus n'ont"), "{many}");
    }

    /// The names of the entries come from the file: shown inert, cut, and
    /// never more than eight of them.
    #[test]
    fn entry_names_from_the_file_are_cut_and_harmless() {
        let mut entries = vec![format!("/\u{1b}[2J{}", "x".repeat(500))];
        entries.extend((0..20).map(|i| format!("/K{i}")));
        let left = ops::Leftovers {
            entries,
            ..ops::Leftovers::default()
        };
        let lines = leftover_lines(&left);
        assert_eq!(lines.len(), 1);
        assert!(!lines[0].contains('\u{1b}'));
        assert!(lines[0].ends_with("/K6 et 13 de plus"), "{}", lines[0]);
        assert!(lines[0].chars().count() < 200, "{}", lines[0]);
    }

    /// Titles and addresses come from the file: nothing in them may move
    /// the cursor or clear the terminal.
    #[test]
    fn text_from_the_file_is_printed_on_one_harmless_line() {
        assert_eq!(printable("a\nb\r\u{1b}[2J\u{7}c"), "a b  [2J c");
        assert_eq!(printable("Été ✓"), "Été ✓");
        assert_eq!(
            describe_target(&Target::Unsupported("\u{1b}x".into())),
            "non suivi ( x)"
        );
    }

    /// The parts that memory cannot hold together are the same once built
    /// again, and every part is checked before any is handed over.
    #[test]
    fn a_split_is_the_same_whether_its_parts_are_kept_or_built_again() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/mixed12.pdf"
        );
        let bytes = std::fs::read(path).unwrap();
        let doc = Document::open(&bytes).unwrap();
        let ranges = ops::ranges_every(12, 4);
        let whole = ops::split(&doc, &ranges).unwrap();
        for (keep, held) in [(usize::MAX, 3), (whole[0].len(), 1), (0, 0)] {
            let checked = std::cell::RefCell::new(Vec::new());
            let mut parts = Parts::build(&doc, &ranges, keep, usize::MAX, |i, part| {
                checked.borrow_mut().push((i, part.to_vec()));
                Ok(())
            })
            .unwrap();
            assert_eq!(parts.kept.iter().flatten().count(), held);
            let expected: Vec<_> = whole.iter().cloned().enumerate().collect();
            assert_eq!(checked.into_inner(), expected);
            for (i, part) in whole.iter().enumerate() {
                assert_eq!(&parts.take(i).unwrap(), part);
            }
        }
        let total: usize = whole.iter().map(Vec::len).sum();
        let build = |most| Parts::build(&doc, &ranges, 0, most, |_, _| Ok(()));
        assert!(build(total).is_ok());
        assert!(build(total - 1).is_err());
        // 500 pages sharing 8 MB of resources are a sound document.
        assert!(most_split_bytes(8 << 20, 500) > 500 * (8 << 20));
    }

    /// A small part after one that did not fit is not kept either.
    #[test]
    fn the_parts_kept_are_the_first_ones() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/mixed12.pdf"
        );
        let bytes = std::fs::read(path).unwrap();
        let doc = Document::open(&bytes).unwrap();
        let ranges = [0..1, 0..12, 0..1];
        let small = extract_range(&doc, &ranges[0]).unwrap().0.len();
        let large = extract_range(&doc, &ranges[1]).unwrap().0.len();
        assert!(large > small);
        let parts = Parts::build(&doc, &ranges, 2 * small, usize::MAX, |_, _| Ok(())).unwrap();
        let kept: Vec<bool> = parts.kept.iter().map(Option::is_some).collect();
        assert_eq!(kept, [true, false, false]);
    }

    #[test]
    fn coordinates_are_written_as_a_person_would() {
        assert_eq!(coordinate(72.0), "72");
        assert_eq!(coordinate(0.5), "0.5");
        assert_eq!(coordinate(-12.256), "-12.26");
        assert_eq!(coordinate(-0.001), "0");
        assert_eq!(coordinate(1e12), "1e12");
        assert_eq!(coordinate(-9.223372036854776e18), "-9.223372036854776e18");
    }

    /// `--pages` of `fyp merge`, for one input: the page-range syntax of
    /// the other commands, plus `all`, and a page a merge may repeat.
    #[test]
    fn merge_selections_are_parsed_and_refused_clearly() {
        let path = Path::new("rapport.pdf");
        let parse = |spec: &str| parse_selection(path, 12, spec);
        assert_eq!(parse("all").unwrap(), ops::Selection::All);
        assert_eq!(parse(" ALL ").unwrap(), ops::Selection::All);
        assert_eq!(
            parse("1,3,5-8").unwrap(),
            ops::Selection::Pages(vec![0, 2, 4, 5, 6, 7])
        );
        assert_eq!(
            parse("8-5").unwrap(),
            ops::Selection::Pages(vec![7, 6, 5, 4])
        );
        assert_eq!(parse("3,3").unwrap(), ops::Selection::Pages(vec![2, 2]));
        for (spec, expected) in [
            ("13", "hors limites"),
            ("0", "hors limites"),
            ("2-x", "numéro de page invalide"),
            ("", "aucune page indiquée"),
            ("  ", "aucune page indiquée"),
        ] {
            let message = parse(spec).unwrap_err().to_string();
            assert!(message.contains(expected), "{spec:?}: {message}");
            assert!(message.contains("rapport.pdf"), "{spec:?}: {message}");
        }
    }

    /// A page list typed by the user (`1,3,5-8`, `8-5`) is read as the
    /// cases of `tests/fixtures/page-ranges.tsv` say, pages or refusal word
    /// for word. The window reads the same file with its own reader
    /// (`app/ui/tests/pagerange.test.ts`): the two agree case by case.
    #[test]
    fn page_lists_are_read_as_the_shared_cases_say() {
        let cases = include_str!("../../../tests/fixtures/page-ranges.tsv");
        let mut read = 0;
        for line in cases
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let fields: Vec<&str> = line.split('\t').collect();
            let [typed, count, expected] = fields[..] else {
                panic!("{line:?}: three fields separated by tabs");
            };
            let got = parse_pages(typed, count.parse().unwrap());
            match expected.strip_prefix("! ") {
                Some(refusal) => {
                    assert_eq!(got.unwrap_err().to_string(), refusal, "{typed:?}");
                }
                None => {
                    let pages: Vec<usize> = expected
                        .split(',')
                        .map(|number| number.parse::<usize>().unwrap() - 1)
                        .collect();
                    assert_eq!(got.unwrap(), pages, "{typed:?}");
                }
            }
            read += 1;
        }
        assert_eq!(read, 43, "cases read");
    }

    /// A page list for an operation that takes each page once is read as
    /// the cases of `tests/fixtures/page-ranges-once.tsv` say.
    #[test]
    fn page_lists_taken_once_are_read_as_the_shared_cases_say() {
        let cases = include_str!("../../../tests/fixtures/page-ranges-once.tsv");
        let mut read = 0;
        for line in cases
            .lines()
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
        {
            let fields: Vec<&str> = line.split('\t').collect();
            let [typed, count, expected] = fields[..] else {
                panic!("{line:?}: three fields separated by tabs");
            };
            let got = parse_pages_once(typed, count.parse().unwrap());
            match expected.strip_prefix("! ") {
                Some(refusal) => {
                    assert_eq!(got.unwrap_err().to_string(), refusal, "{typed:?}");
                }
                None => {
                    let pages: Vec<usize> = expected
                        .split(',')
                        .map(|number| number.parse::<usize>().unwrap() - 1)
                        .collect();
                    assert_eq!(got.unwrap(), pages, "{typed:?}");
                }
            }
            read += 1;
        }
        assert_eq!(read, 15, "cases read");
    }

    /// The guard of every write refuses a result whose `startxref`
    /// misses its section by a few bytes, which the reader tolerates
    /// without a reconstruction (`startxref-off.pdf`), and lets a sound
    /// one through.
    #[test]
    fn a_result_whose_startxref_was_relocated_is_refused() {
        let bytes = include_bytes!("../../../tests/fixtures/startxref-off.pdf");
        let output = Path::new("sortie.pdf");
        let refusal = check_result(output, bytes).map(|_| ()).unwrap_err();
        let refusal = refusal.to_string();
        assert!(refusal.contains("sortie.pdf"), "{refusal}");
        assert!(refusal.contains("startxref"), "{refusal}");
        assert!(refusal.contains("209"), "{refusal}");
        assert!(refusal.contains("rien n'a été écrit"), "{refusal}");
        let sound = include_bytes!("../../../tests/fixtures/minimal.pdf");
        assert!(check_result(output, sound).is_ok());
        // Through `write_result`: refused, and nothing reaches the disk.
        let dir = std::env::temp_dir().join(format!("fyp-cli-relocated-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("sortie.pdf");
        assert!(write_result(&target, bytes, false).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Each refusal names the module, the numbers involved and what to
    /// change. `HostMemoryExhausted` cannot be reached from `fyp run`
    /// without committing about 4 GiB: its wording is checked here only;
    /// `tests/run.rs` goes through the binary for the other two.
    #[test]
    fn host_refusals_say_what_is_wrong_and_what_to_change() {
        let cases: [(HostError, &[&str]); 6] = [
            (
                HostError::Unsigned {
                    module: "org.example.stranger".into(),
                    problem: SignatureProblem::OtherKey,
                },
                &[
                    "org.example.stranger",
                    "une autre clé que celle du projet",
                    "Rien n'a été exécuté",
                    "--allow-unsigned",
                ],
            ),
            (
                HostError::Unsigned {
                    module: "org.example.altered".into(),
                    problem: SignatureProblem::Mismatch,
                },
                &["org.example.altered", "modifiés après la signature"],
            ),
            (
                HostError::LimitAboveCeiling {
                    module: "org.example.greedy".into(),
                    limit: "memory_mib",
                    declared: 9000,
                    ceiling: 4096,
                },
                &[
                    "org.example.greedy",
                    "memory_mib = 9000",
                    "au plus 4096 Mio",
                    "manifest.toml",
                ],
            ),
            (
                HostError::ModuleTooComplex {
                    module: "org.example.greedy".into(),
                    limit: "nesting of loops",
                    value: 65,
                    ceiling: 64,
                },
                &[
                    "org.example.greedy",
                    "nesting of loops: 65",
                    "above the 64",
                    "rien n'a été compilé",
                    "docs/plugin-manifest.md",
                ],
            ),
            (
                HostError::HostMemoryExhausted {
                    module: "org.example.greedy".into(),
                    budget_mib: 4096,
                },
                &[
                    "org.example.greedy",
                    "4096 MiB",
                    "4096 Mio",
                    "re-validation",
                ],
            ),
            (
                HostError::DuplicateId {
                    id: "org.example.twin".into(),
                    dirs: vec!["plugins/twin-a".into(), "plugins/twin-b".into()],
                },
                &[
                    "org.example.twin",
                    "plugins/twin-a",
                    "plugins/twin-b",
                    "aucun n'est chargé",
                ],
            ),
        ];
        for (error, expected) in cases {
            let shown = explain(&error);
            for part in expected {
                assert!(shown.contains(part), "{part:?} missing from:\n{shown}");
            }
        }
    }
}
