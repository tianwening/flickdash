import { launchCommand, showHUD } from "@raycast/api";

/**
 * Tries to launch a command of the extension itself.
 *
 * The host has to refuse it: a command that may start its own extension can
 * loop forever. The refusal is reported so the self-test can see it.
 */
export default async function main() {
  let outcome = "accepted";
  try {
    await launchCommand({ name: "Other Query" });
  } catch {
    outcome = "refused";
  }
  await showHUD(`same extension launch: ${outcome}`);
}
