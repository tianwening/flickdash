import { useCallback, useRef, useState } from "react";
import flickdashMark from "../assets/flickdash-mark.svg";
import { errorMessage, useI18n } from "../i18n/i18n";
import type { ToastStyle } from "../launcher/toasts";
import {
  raycastImportCommit,
  raycastImportPickFile,
  raycastImportPreview,
} from "../ipc";
import { Button } from "./ui/button";
import { Card } from "./ui/card";
import { Input } from "./ui/input";
import type { ImportCategory, ImportReport } from "./ImportView";
import { markOnboardingCompleted, saveLastImport } from "./settings/importHistory";

const DEFAULT_CATEGORIES: ImportCategory[] = ["snippets", "quicklinks", "aliases"];

type Step = "welcome" | "pick" | "passphrase" | "importing" | "done";

function fileNameOf(path: string): string {
  const parts = path.trim().split(/[\\/]/);
  return parts[parts.length - 1] || path;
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

interface OnboardingViewProps {
  onDone: () => void;
  onImported: () => void;
  notify: (message: string, style?: ToastStyle) => void;
}

export function OnboardingView({ onDone, onImported, notify }: OnboardingViewProps) {
  const { t } = useI18n();
  const [step, setStep] = useState<Step>("welcome");
  const [filePath, setFilePath] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [progress, setProgress] = useState(0);
  const passphraseRef = useRef("");

  const finish = () => {
    markOnboardingCompleted();
    onDone();
  };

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
        const answer = await raycastImportCommit(target, DEFAULT_CATEGORIES, "skip", pwd);
        setProgress(100);
        saveLastImport(answer);
        setReport(answer);
        if (answer.created > 0 || answer.updated > 0) {
          onImported();
        }
        notify(
          t("settings.import.importedCount", { count: answer.created + answer.updated }),
          "success",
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
    [notify, onImported, t],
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

  return (
    <div className="flex h-full w-full items-center justify-center bg-background/95 p-6 backdrop-blur-md">
      <Card className="w-full max-w-md space-y-5 p-6 shadow-lg">
        {step === "welcome" ? (
          <>
            <div className="space-y-2 text-center">
              <img
                src={flickdashMark}
                alt=""
                aria-hidden="true"
                className="mx-auto mb-3 size-14 select-none rounded-[14px] [box-shadow:0_6px_18px_rgba(var(--c-shadow),0.14)]"
              />
              <h1 className="text-[20px] font-semibold tracking-tight text-foreground">
                {t("onboarding.welcome.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.welcome.subtitle")}
              </p>
            </div>
            <div className="flex flex-col gap-2.5">
              <Button type="button" variant="default" size="default" onClick={() => setStep("pick")}>
                {t("onboarding.action.importFromRaycast")}
              </Button>
              <Button type="button" variant="secondary" size="default" onClick={finish}>
                {t("onboarding.action.skipToStart")}
              </Button>
            </div>
            <p className="text-center text-[11px] text-faint-foreground">
              {t("onboarding.welcome.hint")}
            </p>
          </>
        ) : null}

        {step === "pick" ? (
          <>
            <div className="space-y-2 text-center">
              <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
                {t("onboarding.pick.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.pick.subtitle")}
              </p>
            </div>
            {error ? (
              <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
                {error}
              </p>
            ) : null}
            <div className="flex flex-col gap-2.5">
              <Button type="button" variant="default" size="default" onClick={() => void chooseFile()}>
                {t("onboarding.action.chooseFile")}
              </Button>
              <div className="flex items-center justify-between gap-2">
                <Button type="button" variant="ghost" size="sm" onClick={() => setStep("welcome")}>
                  {t("onboarding.action.back")}
                </Button>
                <Button type="button" variant="ghost" size="sm" onClick={finish}>
                  {t("onboarding.action.skipToStart")}
                </Button>
              </div>
            </div>
          </>
        ) : null}

        {step === "passphrase" ? (
          <>
            <div className="space-y-2 text-center">
              <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
                {t("onboarding.passphrase.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.passphrase.subtitle", { file: fileNameOf(filePath) })}
              </p>
            </div>
            {error ? (
              <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
                {error}
              </p>
            ) : null}
            <Input
              type="password"
              name="raycast-onboarding-passphrase"
              autoComplete="off"
              autoFocus
              placeholder={t("onboarding.passphrase.placeholder")}
              aria-label={t("import.passphraseAria")}
              onChange={(event) => {
                passphraseRef.current = event.target.value;
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  submitPassphrase();
                }
              }}
            />
            <div className="flex items-center justify-between gap-2">
              <Button type="button" variant="ghost" size="sm" onClick={() => setStep("pick")}>
                {t("onboarding.action.back")}
              </Button>
              <Button type="button" variant="default" size="sm" onClick={submitPassphrase}>
                {t("onboarding.action.importNow")}
              </Button>
            </div>
          </>
        ) : null}

        {step === "importing" ? (
          <div className="space-y-4 py-2 text-center">
            <div className="space-y-1.5">
              <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
                {t("onboarding.importing.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.importing.subtitle", { file: fileNameOf(filePath) })}
              </p>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-sunken">
              <div
                className="h-full rounded-full bg-primary transition-all duration-300"
                style={{ width: `${progress}%` }}
              />
            </div>
          </div>
        ) : null}

        {step === "done" && report ? (
          <>
            <div className="space-y-2 text-center">
              <h1 className="text-[18px] font-semibold tracking-tight text-foreground">
                {t("onboarding.done.title")}
              </h1>
              <p className="text-[13px] text-muted-foreground">
                {t("onboarding.done.subtitle", {
                  created: report.created,
                  skipped: report.skipped,
                  updated: report.updated,
                })}
              </p>
            </div>
            <ul className="divide-y divide-border rounded-control border border-border bg-sunken/50 text-[12px]">
              {summarizeByCategory(report).map((row) => (
                <li key={row.category} className="flex items-center justify-between px-3 py-2">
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
            <Button type="button" variant="default" size="default" className="w-full" onClick={finish}>
              {t("onboarding.action.enterApp")}
            </Button>
          </>
        ) : null}
      </Card>
    </div>
  );
}
