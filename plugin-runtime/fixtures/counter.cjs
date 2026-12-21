// No-view fixture: reads a stored counter, writes the next value and reports it
// with a HUD, then finishes.
"use strict";

const { LocalStorage, showHUD } = require("@raycast/api");

async function Count() {
  const stored = await LocalStorage.getItem("counter");
  const next = Number(stored ?? "0") + 1;
  await LocalStorage.setItem("counter", String(next));
  await showHUD(`Counter is now ${next}`);
}

module.exports = { default: Count };
