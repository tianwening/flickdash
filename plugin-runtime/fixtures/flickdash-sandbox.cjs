const { showHUD } = require("@flickdash/api");

module.exports = async function SandboxFixture() {
  let childProcess = "allowed";
  try {
    require("node:child_process");
  } catch (error) {
    childProcess = error.message;
  }
  await showHUD(childProcess);
  await showHUD(`env:${Object.keys(process.env).length}`);
};
