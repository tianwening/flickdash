"use strict";

const { showHUD, showToast, Toast } = require("@raycast/api");

async function quickStatus() {
  await showToast({
    style: Toast.Style.Success,
    title: "Compat check done",
    message: "synthetic-ok",
  });
  await showHUD("Compat HUD ok");
}

module.exports = { default: quickStatus };
