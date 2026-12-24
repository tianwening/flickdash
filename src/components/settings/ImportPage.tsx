import { useCallback, useRef, useState } from "react";
import { Braces, Check, Eye, EyeOff, Info, Link2, Type } from "lucide-react";
import { errorMessage, useI18n } from "../../i18n/i18n";
import {
  raycastImportCommit,
  raycastImportPickFile,
  raycastImportPreview,
} from "../../ipc";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import type { ImportCategory, ImportReport } from "../ImportView";
import { loadLastImport, saveLastImport, type LastImportRecord } from "./importHistory";

const DEFAULT_CATEGORIES: ImportCategory[] = ["snippets", "quicklinks", "aliases"];

type Step = "pick" | "passphrase" | "importing" | "done";

interface Props {
  /** Refreshes the alias, link and snippet lists after a write. */
  onImported: () => void;
  notify: (message: string, style?: "info" | "error" | "warning") => void;
}

/** The name of a path, without the directories in front of it. */
function fileNameOf(path: string): string {
  const trimmed = path.trim();
  if (trimmed === "") return "";
  const parts = trimmed.split(/[\\/]/);
  return parts[parts.length - 1] || trimmed;
}

function summarizeByCategory(report: ImportReport) {
  const counts = new Map<ImportCategory, { created: number; updated: number; skipped: number; failed: number }>();
  for (const category of DEFAULT_CATEGORIES) {
    counts.set(category, { created: 0, updated: 0, skipped: 0, failed: 0 });
  }
  for (const entry of report.entries) {
    const bucket = counts.get(entry.category) ?? { created: 0, updated: 0, skipped: 0, failed: 0 };
    bucket[entry.outcome] += 1;
    counts.set(entry.category, bucket);
  }
  return DEFAULT_CATEGORIES.map((category) => ({
    category,
    ...counts.get(category)!,
  }));
}

export function ImportPage({ onImported, notify }: Props) {
  const { t } = useI18n();
  const [step, setStep] = useState<Step>("pick");
  const [filePath, setFilePath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [progress, setProgress] = useState(0);
  const [selected, setSelected] = useState<ImportCategory[]>(DEFAULT_CATEGORIES);
  const [showPassphrase, setShowPassphrase] = useState(false);
  const [lastImport, setLastImport] = useState<LastImportRecord | null>(() => loadLastImport());
  const passphraseRef = useRef("");

  const toggleCategory = useCallback((category: ImportCategory) => {
    setSelected((current) =>
      current.includes(category)
        ? current.filter((item) => item !== category)
        : [...current, category],
    );
  }, []);

  const allSelected = selected.length === DEFAULT_CATEGORIES.length;

  const runImport = useCallback(
    async (target: string, pwd: string) => {
      setStep("importing");
      setError(null);
      setProgress(25);
      try {
        const preview = await raycastImportPreview(target, pwd === "" ? undefined : pwd);
        if (preview.encrypted) {
          passphraseRef.current = "";
          setProgress(0);
          setStep("passphrase");
          return;
        }
        setProgress(65);
        const answer = await raycastImportCommit(
          target,
          selected.length > 0 ? selected : DEFAULT_CATEGORIES,
          "skip",
          pwd,
        );
        setProgress(100);
        setLastImport(saveLastImport(answer));
        setReport(answer);
        if (answer.created > 0 || answer.updated > 0) {
          onImported();
        }
        notify(
          t("settings.import.importedCount", { count: answer.created + answer.updated }),
          "info",
        );
        setStep("done");
      } catch (failure) {
        const raw = typeof failure === "string" ? failure : String(failure);
        if (raw.includes("error.import.bad_passphrase") || raw.includes("error.import.encrypted_unsupported")) {
          passphraseRef.current = "";
          setProgress(0);
          setError(raw.includes("error.import.bad_passphrase") ? errorMessage(failure) : null);
          setStep("passphrase");
          return;
        }
        setProgress(0);
        setError(errorMessage(failure));
        setStep("pick");
      } finally {
        passphraseRef.current = "";
      }
    },
    [notify, onImported, selected, t],
  );

  const chooseFile = useCallback(async () => {
    setError(null);
    const chosen = await raycastImportPickFile();
    if (!chosen) return;
    setFilePath(chosen);
    passphraseRef.current = "";
    await runImport(chosen, "");
  }, [runImport]);

  const submitPassphrase = useCallback(() => {
    if (!filePath) return;
    void runImport(filePath, passphraseRef.current);
  }, [filePath, runImport]);

  const categoryMeta: { id: ImportCategory; icon: typeof Braces; badge: string }[] = [
    { id: "snippets", icon: Braces, badge: "bg-amber-600/90 text-white" },
    { id: "quicklinks", icon: Link2, badge: "bg-sky-500/90 text-white" },
    { id: "aliases", icon: Type, badge: "bg-zinc-700 text-white" },
  ];

  return (
    <div className="space-y-4">
      {lastImport && !report ? (
        <Card className="flex flex-wrap items-center justify-between gap-2 px-3.5 py-2.5 text-[12px]">
          <span className="font-medium text-foreground">
            {t("settings.import.lastImportHeading")}
          </span>
          <span className="text-muted-foreground">
            {t("settings.import.lastImportSummary", {
              file: lastImport.sourceFile,
              created: lastImport.created,
              updated: lastImport.updated,
              skipped: lastImport.skipped,
            })}
          </span>
        </Card>
      ) : null}

      <Card className="divide-y divide-border overflow-hidden">
        <div className="flex items-center justify-between gap-4 px-4 py-3.5">
          <div className="min-w-0">
            <div className="text-[13px] font-medium text-foreground">
              {t("settings.import.rowTitle")}
            </div>
            <div className="truncate text-[12px] text-muted-foreground">
              {filePath ? fileNameOf(filePath) : t("settings.import.rowSubtitle")}
            </div>
          </div>
          <Button type="button" variant="secondary" size="sm" onClick={() => void chooseFile()}>
            {t("settings.import.pickButton")}
          </Button>
        </div>

        <div className="flex items-center justify-between gap-4 px-4 py-3">
          <span className="shrink-0 text-[13px] font-medium text-foreground">
            {t("import.passphraseLabel")}
          </span>
          <div className="flex items-center gap-1.5">
            <Input
              type={showPassphrase ? "text" : "password"}
              name="raycast-settings-passphrase"
              autoComplete="off"
              autoFocus={step === "passphrase"}
              className="h-8 w-52 text-[12px]"
              placeholder={t("onboarding.passphrase.placeholder")}
              aria-label={t("import.passphraseAria")}
              onChange={(event) => {
                passphraseRef.current = event.target.value;
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter" && filePath) {
                  event.preventDefault();
                  submitPassphrase();
                }
              }}
            />
            <Button
              type="button"
              variant="ghost"
              size="icon"
              className="h-8 w-8 text-muted-foreground"
              aria-label={
                showPassphrase
                  ? t("settings.import.hidePassphrase")
                  : t("settings.import.showPassphrase")
              }
              onClick={() => setShowPassphrase((v) => !v)}
            >
              {showPassphrase ? <EyeOff className="h-4 w-4" /> : <Eye className="h-4 w-4" />}
            </Button>
          </div>
        </div>

        <div className="space-y-3 px-4 py-3.5">
          <div className="grid grid-cols-2 gap-x-6 gap-y-2.5">
            {categoryMeta.map(({ id, icon: Icon, badge }) => {
              const checked = selected.includes(id);
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => toggleCategory(id)}
                  className="flex items-center gap-2.5 text-left text-[13px] text-foreground"
                >
                  <span
                    className={
                      checked
                        ? "flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] bg-primary text-primary-foreground"
                        : "flex h-4 w-4 shrink-0 items-center justify-center rounded-[4px] border border-border-strong bg-background"
                    }
                  >
                    {checked ? <Check className="h-3 w-3" strokeWidth={3} /> : null}
                  </span>
                  <span className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-[6px] ${badge}`}>
                    <Icon className="h-3.5 w-3.5" />
                  </span>
                  <span className="truncate">{t(`import.cat.${id}.label`)}</span>
                </button>
              );
            })}
          </div>
          <button
            type="button"
            onClick={() => setSelected(allSelected ? [] : DEFAULT_CATEGORIES)}
            className="text-[12px] font-medium text-primary hover:underline"
          >
            {allSelected ? t("settings.import.deselectAll") : t("settings.import.selectAll")}
          </button>
        </div>

        <div className="flex items-center gap-2 px-4 py-2.5 text-[12px] text-muted-foreground">
          <Info className="h-3.5 w-3.5 shrink-0" />
          <span>{t("settings.import.conflictNote")}</span>
        </div>

        {error ? (
          <div className="bg-destructive/10 px-4 py-2.5 text-[12px] text-destructive" role="alert">
            {error}
          </div>
        ) : null}

        {step === "importing" ? (
          <div className="space-y-2 px-4 py-3">
            <div className="text-[12px] text-muted-foreground">
              {t("onboarding.importing.subtitle", { file: fileNameOf(filePath) })}
            </div>
            <div className="h-1.5 w-full overflow-hidden rounded-full bg-sunken">
              <div
                className="h-full rounded-full bg-primary transition-all duration-300"
                style={{ width: `${progress}%` }}
              />
            </div>
          </div>
        ) : null}

        {step === "done" && report ? (
          <div className="space-y-2.5 px-4 py-3">
            <div className="flex items-center justify-between text-[12px]">
              <span className="font-medium text-foreground">{t("onboarding.done.title")}</span>
              <span className="text-muted-foreground">
                {t("onboarding.done.subtitle", {
                  created: report.created,
                  skipped: report.skipped,
                  updated: report.updated,
                })}
              </span>
            </div>
            <ul className="divide-y divide-border rounded-control border border-border bg-sunken/50 text-[12px]">
              {summarizeByCategory(report).map((row) => (
                <li key={row.category} className="flex items-center justify-between px-3 py-1.5">
                  <span className="font-medium text-foreground">
                    {t(`import.cat.${row.category}.label`)}
                  </span>
                  <span className="text-muted-foreground">
                    {t("onboarding.done.categoryRow", {
                      created: row.created,
                      updated: row.updated,
                      skipped: row.skipped,
                    })}
                  </span>
                </li>
              ))}
            </ul>
          </div>
        ) : null}

        <div className="flex items-center justify-between px-4 py-3">
          <span className="text-[13px] font-medium text-foreground">
            {t("onboarding.action.importNow")}
          </span>
          <Button
            type="button"
            variant="default"
            size="sm"
            disabled={!filePath || selected.length === 0 || step === "importing"}
            onClick={submitPassphrase}
          >
            {t("onboarding.action.importNow")}
          </Button>
        </div>
      </Card>
    </div>
  );
}
