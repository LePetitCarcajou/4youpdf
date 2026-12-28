// Typed façade over the commands of `app/src/main.rs`. Everything the
// interface knows about the Rust side is here.

export interface PageInfo {
  width: number;
  height: number;
  rotate: number;
}

export interface DocumentInfo {
  /// This opening of the file: the commands that change the document name
  /// it, so that one meant for a document replaced meanwhile is refused.
  document: number;
  path: string;
  name: string;
  size: number;
  version: string;
  pages: PageInfo[];
  reconstructed: string | null;
  relocated_startxref: number | null;
  encryption: string | null;
  /// Whether it carries an electronic signature, valid or not.
  signed: boolean;
}

export interface SaveReport {
  path: string;
  size: number;
  pages: number;
}

/// What became of one file asked to be merged (`session.rs`,
/// `SourceOutcome`): merged, its pages after those of the document;
/// protected by a password, which merging does not ask for; refused, not
/// read or not opened even after repair.
export type SourceOutcome =
  | { kind: "merged"; pages: number; reconstructed: string | null; encryption: string | null; signed: boolean }
  | { kind: "protected" }
  | { kind: "refused"; message: string };

export interface SourceReport {
  path: string;
  name: string;
  outcome: SourceOutcome;
}

/// What a file chosen to be merged holds, read as soon as it is chosen
/// (`session.rs`, `CandidateStatus`): its page count when it opens without
/// a password, so that its pages can be chosen; otherwise why the merge
/// will skip it, protected by a password or refused.
export type CandidateStatus =
  | { kind: "ready"; pages: number }
  | { kind: "protected" }
  | { kind: "refused"; message: string };

export interface Candidate {
  path: string;
  name: string;
  status: CandidateStatus;
}

export interface MergeReport {
  /// Every page as it now stands, or `null` when no file could be merged
  /// and the document is as it was.
  pages: PageInfo[] | null;
  /// One entry per file asked for, in the order given.
  sources: SourceReport[];
}

/// One file written by a cut (`session.rs`, `SplitFile`): its name alone,
/// the folder being the same for all of them.
export interface SplitFile {
  name: string;
  pages: number;
  size: number;
}

export interface SplitReport {
  dir: string;
  /// One entry per file written, in the order they were written.
  files: SplitFile[];
}

export interface RendererStatus {
  available: boolean;
  detail: string;
}

export type AppError =
  | { kind: "wrong_password" }
  | { kind: "other"; message: string };

/// `true` when the interface runs inside Tauri (not in a plain browser).
export function hasTauri(): boolean {
  return window.__TAURI__ !== undefined;
}

function tauri(): TauriGlobal {
  const t = window.__TAURI__;
  if (t === undefined) {
    throw new Error("Tauri n'est pas disponible dans cette page");
  }
  return t;
}

function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return tauri().core.invoke<T>(command, args);
}

/// Turn whatever `invoke` rejected with into an `AppError`.
export function asAppError(e: unknown): AppError {
  if (typeof e === "object" && e !== null && "kind" in e) {
    const kind = (e as { kind: unknown }).kind;
    if (kind === "wrong_password") {
      return { kind: "wrong_password" };
    }
    if (kind === "other" && "message" in e) {
      return { kind: "other", message: String((e as { message: unknown }).message) };
    }
  }
  return { kind: "other", message: String(e) };
}

export function openDocument(path: string, password?: string): Promise<DocumentInfo> {
  return invoke<DocumentInfo>("open_document", { path, password: password ?? null });
}

export function closeDocument(): Promise<void> {
  return invoke<void>("close_document");
}

/// Tell the Rust side whether the document carries unsaved changes: it
/// then holds the window open when closing is asked for, and asks the
/// interface instead (`onCloseRequested`).
export function documentModified(modified: boolean): Promise<void> {
  return invoke<void>("document_modified", { modified });
}

/// Close the window for good, whatever the document carries: the Rust side
/// asks nothing more.
export function closeWindow(): Promise<void> {
  return invoke<void>("close_window");
}

/// Closing the window was asked for (the cross, Alt+F4, the system menu)
/// while the document was reported modified: the Rust side held it open,
/// and `handler` decides.
export function onCloseRequested(handler: () => void): Promise<() => void> {
  return tauri().event.listen<null>("fyp://close-requested", () => handler());
}

export function rendererStatus(): Promise<RendererStatus> {
  return invoke<RendererStatus>("renderer_status");
}

let renderFailed: (() => void) | undefined;

/// `listener` is told each time a page could not be rendered: what the
/// renderer says of itself (`rendererStatus`) may have changed, the Rust
/// side turning rendering off when its engine stops too often.
export function onRenderFailure(listener: () => void): void {
  renderFailed = listener;
}

export async function renderPage(page: number, width: number): Promise<string> {
  try {
    return await invoke<string>("render_page", { page, width });
  } catch (e: unknown) {
    renderFailed?.();
    throw e;
  }
}

/// Turn the pages at `pages` (0-based indices into the file opened as
/// `document`) by `degrees` clockwise, relative to their rotation: done on
/// the Rust side, which answers with every page as it now stands.
export function rotatePages(document: number, pages: number[], degrees: number): Promise<PageInfo[]> {
  return invoke<PageInfo[]>("rotate_pages", { document, pages, degrees });
}

/// Append the pages chosen of the files at `paths`, in that order, to the
/// file opened as `document`: `pages[i]` lists those of `paths[i]`, 0-based
/// and in the order wanted, or is `null` for all of them. Done on the Rust
/// side, which answers with every page as it now stands, and what became
/// of each file; a list that does not fit its file refuses the whole merge.
export function mergeDocuments(document: number, paths: string[], pages: (number[] | null)[]): Promise<MergeReport> {
  return invoke<MergeReport>("merge_documents", { document, paths, pages });
}

/// Write the pages at `order` (0-based indices into the open file, in the
/// wanted order) to `path`: the whole document, when saving it. The open
/// document does not change; the file it was opened from may be replaced.
export function saveDocument(path: string, order: number[]): Promise<SaveReport> {
  return invoke<SaveReport>("save_document", { path, order, extract: false });
}

/// Write the pages at `pages` (0-based indices into the open file, in the
/// order of the grid) to `path`, when extracting them: the same writing as
/// `saveDocument`, but never over the file the document was opened from,
/// which the rejection names. The open document does not change.
export function extractPages(path: string, pages: number[]): Promise<SaveReport> {
  return invoke<SaveReport>("save_document", { path, order: pages, extract: true });
}

/// Write each part of `parts` (0-based indices into the open file, in the
/// wanted order) to its own file of the folder `dir`, named after the
/// document. No existing file is replaced: when a name is taken, nothing
/// is written and the rejection names it. The open document does not
/// change.
export function splitDocument(parts: number[][], dir: string): Promise<SplitReport> {
  return invoke<SplitReport>("split_document", { parts, dir });
}

/// Where a bookmark or a link leads (`app/src/links.rs`).
export type Destination =
  /// A page of the document, 0-based, as the document holds it.
  | { kind: "page"; page: number }
  /// A web address, `http`, `https` or `mailto`, which only `openLink`
  /// opens.
  | { kind: "web"; address: string }
  /// Not followed, and why, in French.
  | { kind: "unsupported"; reason: string };

export interface Bookmark {
  title: string;
  /// 0 at the top, 1 for its children...
  level: number;
  destination: Destination;
}

/// A link of a page: its area as fractions of the page as shown, from the
/// top left, `/Rotate` applied.
export interface PageLink {
  left: number;
  top: number;
  width: number;
  height: number;
  destination: Destination;
}

/// The bookmarks of the opening `document`, in reading order.
export function outline(document: number): Promise<Bookmark[]> {
  return invoke<Bookmark[]>("outline", { document });
}

/// The links of `page` (0-based, as the document holds it), the topmost
/// last.
export function pageLinks(document: number, page: number): Promise<PageLink[]> {
  return invoke<PageLink[]>("page_links", { document, page });
}

/// Open `address` in the browser of the system: the Rust side checks it
/// again and refuses anything but `http`, `https` and `mailto`.
export function openLink(address: string): Promise<void> {
  return invoke<void>("open_link", { address });
}

export function initialFile(): Promise<string | null> {
  return invoke<string | null>("initial_file");
}

export function pickOpenFile(): Promise<string | null> {
  return invoke<string | null>("pick_open_file");
}

/// The files to merge, several at once, in the order chosen, each with its
/// page count or why it will be skipped; `null` when cancelled.
export function pickMergeFiles(): Promise<Candidate[] | null> {
  return invoke<Candidate[] | null>("pick_merge_files");
}

export function pickSaveFile(suggested: string): Promise<string | null> {
  return invoke<string | null>("pick_save_file", { suggested });
}

/// The folder the files of a cut go into; `null` when cancelled.
export function pickFolder(): Promise<string | null> {
  return invoke<string | null>("pick_folder");
}

export function onFileDrop(handler: (paths: string[]) => void): Promise<() => void> {
  return tauri()
    .webview.getCurrentWebview()
    .onDragDropEvent((event) => {
      if (event.payload.type === "drop" && event.payload.paths !== undefined) {
        handler(event.payload.paths);
      }
    });
}

export function setWindowTitle(title: string): Promise<void> {
  return tauri().window.getCurrentWindow().setTitle(title);
}
