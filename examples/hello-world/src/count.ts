import { LocalStorage, showHUD } from "@raycast/api";

export default async function main() {
  const stored = await LocalStorage.getItem("greet-count");
  const next = Number(stored ?? "0") + 1;
  await LocalStorage.setItem("greet-count", String(next));
  await showHUD(`Counter is now ${next}`);
}
