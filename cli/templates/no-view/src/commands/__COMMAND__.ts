import { showHUD } from "@flickdash/api";

export default async function Command(): Promise<void> {
  await showHUD("__TITLE__");
}
