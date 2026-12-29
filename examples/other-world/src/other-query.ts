import { showHUD } from "@raycast/api";

/**
 * Answers with a marker.
 *
 * The host starts this command when another extension asks for it, so the
 * marker tells the self-test that the session really ran.
 */
export default async function main() {
  await showHUD("other-world answered");
}
