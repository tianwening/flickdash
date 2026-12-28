const { environment, showHUD } = require("@flickdash/api");

module.exports = async function EnvironmentFixture() {
  await showHUD(
    [
      environment.extensionName,
      environment.extensionVersion,
      environment.locale,
      environment.theme,
    ].join("|"),
  );
};
