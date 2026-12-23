import { useCallback, useRef, useState } from "react";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import { SettingsPageHeader } from "./SettingsPageHeader";

import {
  raycastImportCommit,
  raycastImportPickFile,
  raycastImportPreview,
} from "../../ipc";
import { useI18n } from "../../i18n";
import {
  canCommit,
  categoriesOf,
  conflictPolicyOf,
  ImportView,
  type ImportCategory,
  type ConflictPolicy,
  type ImportPreview,
  type ImportReport,
  type PassphraseState,
} from "../ImportView";

import { errorMessage } from "../../i18n";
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

/**
 * The import page of the settings.
 *
 * This is the only place that owns the two things `ImportView` deliberately
 * does not: the path of the file, and the passphrase. The passphrase lives in a
 * ref rather than in state, so it is never part of a render and never ends up
 * in the markup; what the view gets is the *fact* that one was typed. It is
 * cleared as soon as an import finished or was cancelled.
 */
const ONBOARDING_SKIP_KEY = "flickdash.raycastMigrationSkipped";

export function ImportPage({ onImported, notify }: Props) {
  const { t } = useI18n();
  const [skippedOnboarding, setSkippedOnboarding] = useState<boolean>(() => {
    try {
      return globalThis.localStorage?.getItem(ONBOARDING_SKIP_KEY) === "1";
    } catch {
      return false;
    }
  });
  const [path, setPath] = useState("");
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [selected, setSelected] = useState<ImportCategory[]>([
    "snippets",
    "quicklinks",
    "aliases",
  ]);
  const [policy, setPolicy] = useState<ConflictPolicy>("skip");
  const [passphraseState, setPassphraseState] = useState<PassphraseState>("empty");
  const [row, setRow] = useState(0);
  const passphrase = useRef("");
  const pathField = useRef<HTMLInputElement | null>(null);

  const forgetPassphrase = useCallback(() => {
    passphrase.current = "";
    setPassphraseState("empty");
  }, []);

  /** Drops everything of the file that was open, without writing anything. */
  const reset = useCallback(() => {
    setPreview(null);
    setReport(null);
    setError(null);
    setRow(0);
    forgetPassphrase();
  }, [forgetPassphrase]);

  const pickFile = useCallback(async () => {
    const chosen = await raycastImportPickFile();
    if (chosen) {
      setPath(chosen);
      setPreview(null);
      setReport(null);
      setError(null);
      setRow(0);
    }
  }, []);

  const runPreview = useCallback(async () => {
    const target = path.trim();
    if (target === "") {
      setError(t("settings.import.errorMissingPath"));
      return;
    }
    setBusy(true);
    setError(null);
    setReport(null);
    try {
      const answer = await raycastImportPreview(
        target,
        passphrase.current === "" ? undefined : passphrase.current,
      );
      setPreview(answer);
      setRow(0);
      if (answer.encrypted) {
        // The backend refused it without using the passphrase; keeping it
        // around would only suggest it could still be used.
        forgetPassphrase();
      }
    } catch (failure) {
      setPreview(null);
      const raw = typeof failure === "string" ? failure : String(failure);
      const sep = raw.indexOf(": ");
      const detail = sep >= 0 ? raw.slice(sep + 2).trim() : "";
      const base = errorMessage(failure);
      setError(detail ? `${base} (${detail})` : base);
      // The backend answers with a stable code, so the check is on the code
      // and not on a translated sentence.
      if (String(failure).includes("error.import.bad_passphrase")) {
        setPassphraseState("refused");
      }
    } finally {
      setBusy(false);
    }
  }, [forgetPassphrase, path, t]);

  const commit = useCallback(async () => {
    const target = path.trim();
    if (!canCommit({ preview, selected, policy, encrypted: preview?.encrypted, busy })) {
      return;
    }
    setBusy(true);
    setError(null);
    try {
      const answer = await raycastImportCommit(target, selected, policy, passphrase.current);
      setReport(answer);
      setPreview(null);
      if (answer.failed > 0) {
        notify(
          answer.rolledBack
            ? t("settings.import.rolledBack")
            : t("settings.import.rollbackIncomplete"),
          answer.rolledBack ? "warning" : "error",
        );
      } else {
        notify(
          t("settings.import.importedCount", { count: answer.created + answer.updated }),
          "info",
        );
      }
      // The rows are in the database now, so the lists and the index have to
      // catch up before anything can be searched or run.
      if (answer.created > 0 || answer.updated > 0) onImported();
    } catch (failure) {
      setError(errorMessage(failure));
    } finally {
      // The passphrase has done its job either way.
      forgetPassphrase();
      setBusy(false);
    }
  }, [busy, forgetPassphrase, notify, onImported, path, policy, preview, selected, t]);

  const toggleCategory = useCallback((category: ImportCategory) => {
    setSelected((current) =>
      current.includes(category)
        ? current.filter((entry) => entry !== category)
        : [...current, category],
    );
  }, []);

  return (
    <div className="space-y-4">
      {!skippedOnboarding && (
        <Card className="space-y-2.5 p-3.5">
          <SettingsPageHeader
            title={t("settings.import.onboardingHeading")}
            description={t("settings.import.onboardingDesc")}
          />
          <Button
            type="button"
            variant="secondary"
            size="sm"
            onClick={() => {
              try {
                globalThis.localStorage?.setItem(ONBOARDING_SKIP_KEY, "1");
              } catch {
                // ignore storage errors
              }
              setSkippedOnboarding(true);
            }}
          >
            {t("settings.import.skipOnboarding")}
          </Button>
        </Card>
      )}
      <Card className="space-y-2.5 p-3.5">
        <SettingsPageHeader title={t("settings.import.fileHeading")} />
        <div className="flex items-center gap-2">
          <Input
            ref={pathField}
            placeholder={t("settings.import.filePlaceholder")}
            aria-label={t("settings.import.fileAria")}
            value={path}
            onChange={(event) => {
              setPath(event.target.value);
              setPreview(null);
              setReport(null);
              setError(null);
            }}
          />
        </div>
        <p className="text-[12px] text-muted-foreground">
          {t("settings.import.fileHint")}
        </p>
      </Card>

      <ImportView
        sourceName={fileNameOf(path)}
        preview={preview}
        report={report}
        error={error}
        busy={busy}
        encrypted={preview?.encrypted ?? path.trim().toLowerCase().endsWith(".rayconfig")}
        selected={categoriesOf(selected)}
        policy={conflictPolicyOf(policy)}
        passphraseState={passphraseState}
        selectedRow={row}
        onPickFile={pickFile}
        onPreview={() => void runPreview()}
        onPassphraseChange={(value) => {
          passphrase.current = value;
          setPassphraseState(value === "" ? "empty" : "entered");
        }}
        onToggleCategory={toggleCategory}
        onPolicyChange={setPolicy}
        onCommit={() => void commit()}
        onCancel={reset}
        onSelectRow={setRow}
        onBack={reset}
      />
    </div>
  );
}
