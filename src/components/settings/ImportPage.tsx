import { useCallback, useRef, useState } from "react";

import { raycastImportCommit, raycastImportPreview } from "../../ipc";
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

  const pickFile = useCallback(() => {
    // There is no native dialog in the build: the path is typed, exactly like
    // the source of a local plugin. The field is only brought into focus.
    pathField.current?.focus();
  }, []);

  const runPreview = useCallback(async () => {
    const target = path.trim();
    if (target === "") {
      setError("请先输入导出文件的绝对路径");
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
      setError(String(failure));
      if (String(failure).includes("密码")) setPassphraseState("refused");
    } finally {
      setBusy(false);
    }
  }, [forgetPassphrase, path]);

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
          answer.rolledBack ? "导入失败，已回滚" : "导入失败，回滚未完成",
          answer.rolledBack ? "warning" : "error",
        );
      } else {
        notify(`已导入 ${answer.created + answer.updated} 项`, "info");
      }
      // The rows are in the database now, so the lists and the index have to
      // catch up before anything can be searched or run.
      if (answer.created > 0 || answer.updated > 0) onImported();
    } catch (failure) {
      setError(String(failure));
    } finally {
      // The passphrase has done its job either way.
      forgetPassphrase();
      setBusy(false);
    }
  }, [busy, forgetPassphrase, notify, onImported, path, policy, preview, selected]);

  const toggleCategory = useCallback((category: ImportCategory) => {
    setSelected((current) =>
      current.includes(category)
        ? current.filter((entry) => entry !== category)
        : [...current, category],
    );
  }, []);

  return (
    <>
      {!skippedOnboarding && (
        <section className="settings-section">
          <h2>一次性迁移（可选）</h2>
          <p className="settings-hint">
            如果你是新用户，可以直接使用「扩展商店」，无需从 Raycast 迁移。导入完成后数据只写入 Flickdash 自有表，不保留任何 Raycast 运行时依赖。
          </p>
          <button
            type="button"
            onClick={() => {
              try {
                globalThis.localStorage?.setItem(ONBOARDING_SKIP_KEY, "1");
              } catch {
                // ignore storage errors
              }
              setSkippedOnboarding(true);
            }}
          >
            跳过引导
          </button>
        </section>
      )}
      <section className="settings-section">
        <h2>导出文件</h2>
        <div className="settings-row">
          <input
            ref={pathField}
            placeholder="Raycast 单独导出的 JSON 文件的绝对路径"
            aria-label="导出文件路径"
            value={path}
            onChange={(event) => {
              setPath(event.target.value);
              setPreview(null);
              setReport(null);
              setError(null);
            }}
          />
        </div>
        <p className="settings-hint">
          先在 Raycast 中单独导出 Snippets 或 Quicklinks（公开 JSON，无需密码）。密码只用于加密归档，且在本次导入结束后立即从内存清除。
        </p>
      </section>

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
    </>
  );
}
