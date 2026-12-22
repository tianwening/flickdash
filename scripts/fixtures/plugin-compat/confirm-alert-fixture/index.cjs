const { confirmAlert, showToast, Toast } = require("@raycast/api");

module.exports = async function ConfirmAlertFixture() {
  const confirmed = await confirmAlert({
    title: "Proceed with action?",
    message: "First prompt tests confirm path.",
    primaryAction: { title: "Confirm" },
    dismissAction: { title: "Cancel" },
  });
  await showToast({
    style: Toast.Style.Success,
    title: confirmed ? "confirmed" : "unexpected-cancel",
  });

  const cancelled = await confirmAlert({
    title: "Delete sample?",
    message: "Second prompt tests cancel path.",
    primaryAction: { title: "Delete" },
    dismissAction: { title: "Keep" },
  });
  await showToast({
    style: Toast.Style.Info,
    title: cancelled ? "unexpected-confirm" : "cancelled",
  });
};
