import type { ImportCategory, ImportReport } from "../ImportView";

const ONBOARDING_COMPLETED_KEY = "flickdash.onboardingCompleted";
const LAST_IMPORT_KEY = "flickdash.raycastLastImport";

export interface LastImportRecord {
  sourceFile: string;
  finishedAt: number;
  created: number;
  updated: number;
  skipped: number;
  failed: number;
  categories: ImportCategory[];
}

export function isOnboardingCompleted(): boolean {
  try {
    return globalThis.localStorage?.getItem(ONBOARDING_COMPLETED_KEY) === "1";
  } catch {
    return true;
  }
}

export function markOnboardingCompleted(): void {
  try {
    globalThis.localStorage?.setItem(ONBOARDING_COMPLETED_KEY, "1");
  } catch {
    // ignore storage errors
  }
}

export function loadLastImport(): LastImportRecord | null {
  try {
    const raw = globalThis.localStorage?.getItem(LAST_IMPORT_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<LastImportRecord>;
    if (typeof parsed.sourceFile !== "string" || typeof parsed.finishedAt !== "number") {
      return null;
    }
    return {
      sourceFile: parsed.sourceFile,
      finishedAt: parsed.finishedAt,
      created: typeof parsed.created === "number" ? parsed.created : 0,
      updated: typeof parsed.updated === "number" ? parsed.updated : 0,
      skipped: typeof parsed.skipped === "number" ? parsed.skipped : 0,
      failed: typeof parsed.failed === "number" ? parsed.failed : 0,
      categories: Array.isArray(parsed.categories) ? parsed.categories : [],
    };
  } catch {
    return null;
  }
}

export function saveLastImport(report: ImportReport): LastImportRecord {
  const record: LastImportRecord = {
    sourceFile: report.sourceFile,
    finishedAt: report.finishedAt || Date.now(),
    created: report.created,
    updated: report.updated,
    skipped: report.skipped,
    failed: report.failed,
    categories: report.selectedCategories,
  };
  try {
    globalThis.localStorage?.setItem(LAST_IMPORT_KEY, JSON.stringify(record));
  } catch {
    // ignore storage errors
  }
  return record;
}
