import { Clipboard, Storage } from "@flickdash/api";

export default async function CopyCommand() {
  const text = await Storage.getItem("last");
  await Clipboard.copy(text ?? "Flickdash");
}
