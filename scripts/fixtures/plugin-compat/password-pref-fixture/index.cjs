const { getPreferenceValues, showToast, Toast } = require("@raycast/api");

module.exports = async function PasswordPrefFixture() {
  const prefs = getPreferenceValues();
  const hasToken = typeof prefs.apiToken === "string" && prefs.apiToken.length > 0;
  await showToast({
    style: hasToken ? Toast.Style.Success : Toast.Style.Failure,
    title: hasToken ? "password-pref-present" : "password-pref-missing",
  });
};
