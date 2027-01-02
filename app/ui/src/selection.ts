// The bar above the grid: what it says of the pages selected, without the
// DOM. `tests/selection.test.ts` checks it; `main.ts` shows it.

/// Runs of pages named before the list stops: past this, nobody reads it,
/// and every other page of a long document would make a text of thousands of
/// numbers at each click.
const RUNS = 12;

/// How many pages are selected, and which, from `positions`, places in the
/// order on screen (0-based): « 4 pages sélectionnées », « Pages 1 à 3 et 7 ».
/// The numbers are those under the tiles.
export function describeSelection(positions: Iterable<number>): { count: string; pages: string } {
  const sorted = [...new Set(positions)].sort((a, b) => a - b);
  if (sorted.length === 0) {
    return { count: "Aucune page sélectionnée", pages: "" };
  }
  const runs: { from: number; to: number }[] = [];
  for (const position of sorted) {
    const last = runs[runs.length - 1];
    if (last !== undefined && last.to === position - 1) {
      last.to = position;
    } else {
      runs.push({ from: position, to: position });
    }
  }
  // Two pages in a row read better apart: « 4 et 5 », not « 4 à 5 ».
  const parts = runs.flatMap(({ from, to }) =>
    to - from >= 2 ? [`${from + 1} à ${to + 1}`] : to > from ? [`${from + 1}`, `${to + 1}`] : [`${from + 1}`],
  );
  const many = sorted.length > 1;
  const list =
    parts.length > RUNS
      ? `${parts.slice(0, RUNS).join(", ")}…`
      : parts.length > 1
        ? `${parts.slice(0, -1).join(", ")} et ${parts[parts.length - 1]}`
        : parts.join("");
  return {
    count: `${sorted.length} page${many ? "s" : ""} sélectionnée${many ? "s" : ""}`,
    pages: `Page${many ? "s" : ""} ${list}`,
  };
}
