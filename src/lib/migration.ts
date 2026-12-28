import type { ImportCategory, ImportPreview, ImportReport } from "../types";

export function reviewRows(preview: ImportPreview) {
  return preview.categories.map((row) => {
    const items = preview.items.filter((item) => item.category === row.category);
    const incomplete = row.category === "hotkeys" && items.length < row.total;
    const ready = incomplete ? 0 : Math.max(0, row.importable - row.conflicts);
    return { ...row, items, ready, incomplete };
  });
}

export function defaultCategories(preview: ImportPreview) {
  return reviewRows(preview)
    .filter(({ ready, category }) => ready > 0 && category !== "hotkeys" && category !== "clipboard")
    .map(({ category }) => category);
}

export function selectedCount(preview: ImportPreview, selected: ImportCategory[]) {
  return reviewRows(preview).reduce((sum, row) =>
    selected.includes(row.category) ? sum + row.ready : sum, 0);
}

interface Bridge {
  preview(path: string, passphrase?: string): Promise<ImportPreview>;
  commit(path: string, id: string, categories: ImportCategory[], policy: "skip", passphrase?: string): Promise<ImportReport>;
}

// The UI only holds display metadata. A confirmation consumes one successful
// preview. Picking a different file or cancelling invalidates pending callbacks.
export function migrationSession(bridge: Bridge) {
  let revision = 0;
  let current: { path: string; preview: ImportPreview; secret?: string } | undefined;
  function cancel() {
    revision++;
    current = undefined;
  }
  return {
    cancel,
    async review(path: string, secret?: string) {
      cancel();
      const token = revision;
      const preview = await bridge.preview(path, secret);
      if (token !== revision) return null;
      if (preview.encrypted) throw "error.import.passphrase_required";
      current = { path, preview, secret };
      return preview;
    },
    async confirm(id: string, selected: ImportCategory[]) {
      if (!current || current.preview.id !== id) return null;
      const { path, preview, secret } = current;
      const categories = reviewRows(preview)
        .filter((row) => row.ready > 0 && selected.includes(row.category))
        .map((row) => row.category);
      if (!categories.length) return null;
      cancel();
      return bridge.commit(path, id, categories, "skip", secret);
    },
  };
}
