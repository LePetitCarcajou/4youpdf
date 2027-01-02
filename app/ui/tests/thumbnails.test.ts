// How many thumbnails are drawn at once: the renderer serves one request at
// a time, and the page view goes first.

import { TILE_ROOM, frameWidth, rendererLabel, thumbnailSlots } from "../src/thumbnails.js";
import { equal, run, test } from "./check.js";

test("three at once with the grid on screen, whatever the view was doing", () => {
  equal(thumbnailSlots({ open: false, panel: true, drawing: false }), 3, "grid");
  equal(thumbnailSlots({ open: false, panel: false, drawing: true }), 3, "grid, a page of the view still being drawn");
});

test("with the page view open, one for the panel while the view draws nothing, none otherwise", () => {
  equal(thumbnailSlots({ open: true, panel: true, drawing: false }), 1, "panel shown, nothing drawn");
  equal(thumbnailSlots({ open: true, panel: true, drawing: true }), 0, "panel shown, a page being drawn");
  equal(thumbnailSlots({ open: true, panel: false, drawing: false }), 0, "panel hidden");
});

test("the status bar names the renderer, or says why there is none", () => {
  equal(rendererLabel({ available: true, detail: "PDFium chargé depuis app/pdfium/pdfium.dll" }), "Aperçus : PDFium", "available");
  equal(
    rendererLabel({ available: false, detail: "le moteur de rendu s'est arrêté trop souvent" }),
    "Aperçus indisponibles — le moteur de rendu s'est arrêté trop souvent",
    "turned off",
  );
});

test("the page of a tile fits the room every tile reserves", () => {
  const a4 = Math.SQRT2;
  equal(Math.round(frameWidth(a4) * a4), TILE_ROOM, "a sheet of A4 in portrait fills the height");
  equal(frameWidth(1 / a4), 100, "in landscape, it fills the width");
  equal(frameWidth(1), 100, "a square too");
  equal(frameWidth(3), frameWidth(a4), "longer than A4: as wide as A4, the tile grows");
});

await run();
