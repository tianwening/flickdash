// Reads its preferences and runs without a view, the `no-view` command shape.
"use strict";

const { Clipboard, LocalStorage, closeMainWindow, getPreferenceValues, showHUD } =
  require("@raycast/api");

async function Run() {
  const { endpoint, apiKey, retries } = getPreferenceValues();
  // A password preference is used, never printed and never copied verbatim.
  if (typeof apiKey !== "string" || apiKey === "") throw new Error("apiKey is required");
  const stored = await LocalStorage.getItem("runs");
  const runs = Number(stored ?? "0") + 1;
  await LocalStorage.setItem("runs", String(runs));
  await Clipboard.copy(`run ${runs} → ${String(endpoint)}`);
  await showHUD(`${String(retries ?? 0)} retries, run ${runs}`);
  await closeMainWindow();
}

module.exports = { default: Run };
