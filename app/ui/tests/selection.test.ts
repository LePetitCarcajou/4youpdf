// The bar above the grid: how many pages are selected, and which.

import { describeSelection } from "../src/selection.js";
import { equal, run, test } from "./check.js";

const pages = (positions: number[]): string => describeSelection(positions).pages;

test("the bar says how many pages are selected", () => {
  equal(describeSelection([]), { count: "Aucune page sélectionnée", pages: "" }, "none: no list");
  equal(describeSelection([3]), { count: "1 page sélectionnée", pages: "Page 4" }, "one");
  equal(describeSelection([3, 4]), { count: "2 pages sélectionnées", pages: "Pages 4 et 5" }, "two");
});

test("the list follows the order of the grid, pages in a row as a range", () => {
  equal(pages([6, 0, 2, 1]), "Pages 1 à 3 et 7", "selected in any order");
  equal(pages([0, 1, 2]), "Pages 1 à 3", "a single range");
  equal(pages([0, 1, 4]), "Pages 1, 2 et 5", "two in a row stay apart");
  equal(pages([0, 2, 2, 4]), "Pages 1, 3 et 5", "a page counted once");
});

test("a long list stops", () => {
  const every = Array.from({ length: 1000 }, (_, i) => 2 * i);
  const said = describeSelection(every);
  equal(said.count, "1000 pages sélectionnées", "the count stays exact");
  equal(said.pages, "Pages 1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23…", "the list stops");
  equal(pages(Array.from({ length: 1000 }, (_, i) => i)), "Pages 1 à 1000", "a range stays whole");
});

await run();
