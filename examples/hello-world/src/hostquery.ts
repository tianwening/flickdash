import {
  getApplications,
  getFrontmostApplication,
  launchCommand,
  OAuth,
  showHUD,
} from "@raycast/api";

/**
 * Exercises the host capabilities that answer a question about the machine.
 *
 * The command asks for the applications, for the application in front, tries
 * to start a command of the launcher itself, and stores and reads an OAuth
 * token. The isolated self-test reads the answers from the host side.
 */
export default async function main() {
  const applications = await getApplications();
  const frontmost = await getFrontmostApplication();

  // A plugin may not start a command of the launcher itself. The host has to
  // refuse it, and the plugin has to survive the refusal.
  let builtin = "accepted";
  try {
    await launchCommand({ name: "Quit Flickdash" });
  } catch {
    builtin = "refused";
  }

  // Another extension may be started, as long as its command is enabled.
  let other = "refused";
  try {
    await launchCommand({ name: "Other Query" });
    other = "started";
  } catch {
    other = "refused";
  }

  const client = new OAuth.PKCEClient({ providerId: "selftest" });
  await client.setTokens({
    accessToken: "selftest-access-token",
    refreshToken: "selftest-refresh-token",
  });
  const tokens = await client.getTokens();
  await client.removeTokens();
  const cleared = await client.getTokens();

  await showHUD(
    [
      `apps=${applications.length}`,
      `front=${frontmost?.name ?? "none"}`,
      `builtin=${builtin}`,
      `other=${other}`,
      `token=${tokens?.accessToken ?? "none"}`,
      `cleared=${cleared === undefined}`,
    ].join(" "),
  );
}
