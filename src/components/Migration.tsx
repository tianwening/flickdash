import { useEffect, useRef, useState } from "react";
import { Eye, EyeOff } from "lucide-react";
import { errorMessage, translateText, useI18n } from "../i18n/i18n";
import { raycastImportCommit, raycastImportPickFile, raycastImportPreview } from "../ipc";
import { defaultCategories, migrationSession, reviewRows, selectedCount } from "../lib/migration";
import type { ImportCategory, ImportPreview, ImportReport } from "../types";
import type { ToastStyle } from "../launcher/toasts";
import { Artwork, type ArtName } from "./icons/Artwork";
import { Button } from "./ui/button";
import { Input } from "./ui/input";
import { LoadingState } from "./ui/LoadingState";
import { saveLastImport } from "./settings/importHistory";

const art: Record<ImportCategory, ArtName> = {
  snippets: "snippets", quicklinks: "quicklinks", aliases: "aliases",
  favorites: "favorites", hotkeys: "shortcuts",
  clipboard: "clipboard", notes: "notes", layouts: "layout",
};

interface ReviewProps {
  preview: ImportPreview;
  selected: ImportCategory[];
  toggle: (id: ImportCategory) => void;
}

export function MigrationReview({ preview, selected, toggle }: ReviewProps) {
  const { t } = useI18n();
  const rows = reviewRows(preview);
  return (
    <div className="space-y-3 text-[12px]">
      <h2 className="truncate text-[14px] font-semibold">{preview.sourceFile}</h2>
      {rows.map((row) => (
        <div key={row.category} className="space-y-1">
          <label className="flex items-center gap-2">
            <input type="checkbox" className="accent-primary" checked={selected.includes(row.category)}
              disabled={!row.ready} onChange={() => toggle(row.category)} />
            <Artwork name={art[row.category]} size={22} />
            <span className="font-medium">{t(`import.cat.${row.category}.label`)}</span>
            <span className="ml-auto text-muted-foreground">
              {t("import.review.counts", { total: row.total, ready: row.ready, skipped: row.total - row.ready })}
            </span>
          </label>
          {row.ready < row.total || row.partial ? (
            <p className="text-muted-foreground">{t("import.review.skipped", {
              duplicates: row.duplicates, conflicts: row.conflicts, unsupported: row.unsupported,
              pending: row.pending, partial: row.partial,
            })}</p>
          ) : null}
          {row.category === "hotkeys" ? (
            <p className="text-muted-foreground">{row.incomplete ? t("import.review.limit") : t("import.cat.hotkeys.hint")}</p>
          ) : null}
          {row.category === "clipboard" || row.category === "notes" || row.category === "layouts" ? (
            <p className="text-muted-foreground">{t(`import.cat.${row.category}.hint`)}</p>
          ) : null}
          {row.items.length ? (
            <details open={row.category === "hotkeys"}>
              <summary className="cursor-pointer text-primary">{t("import.review.details")}</summary>
              <p className="mt-1 whitespace-pre-line break-all text-muted-foreground">
                {row.items.map((item) => {
                  const reason = item.reason && /^import\.(binding|personal)\./.test(item.reason) ? translateText(item.reason) : t(`import.status.${item.status}`);
                  return [item.key, reason].join(" · ");
                }).join("\n")}
              </p>
            </details>
          ) : null}
        </div>
      ))}
      {preview.truncated ? <p>{t("import.truncatedNote", { count: preview.items.length })}</p> : null}
      {preview.extensionCount > 0 ? (
        <details>
          <summary className="cursor-pointer">{t("import.review.extensions", { count: preview.extensionCount })}</summary>
          <p className="break-all text-muted-foreground">{preview.extensions.join(" · ")}</p>
          {preview.extensions.length < preview.extensionCount ? <p>{t("import.review.more", { count: preview.extensions.length })}</p> : null}
        </details>
      ) : null}
      <p className="text-muted-foreground">{t("import.review.store")}</p>
      <p className="text-muted-foreground">{t("import.privacyNote")}</p>
    </div>
  );
}

function MigrationReport({ report }: { report: ImportReport }) {
  const { t } = useI18n();
  const unavailable = report.entries.filter((entry) => entry.reason === "import.binding.unavailable");
  return (
    <div className="space-y-2 text-[12px]" role="status">
      <h2 className="text-[14px] font-medium">{t("onboarding.done.title")}</h2>
      <p>{t("onboarding.done.subtitle", { created: report.created, updated: report.updated, skipped: report.skipped })}</p>
      {report.selectedCategories.map((category) => {
        const rows = report.entries.filter((entry) => entry.category === category);
        const count = (key: string) => rows.filter((entry) => entry.outcome === key).length;
        return (
          <div key={category} className="flex justify-between gap-2">
            <span>{t(`import.cat.${category}.label`)}</span>
            <span>{t("onboarding.done.categoryRow", { created: count("created"), updated: count("updated"), skipped: count("skipped") })}</span>
          </div>
        );
      })}
      {unavailable.length ? <p>{t("import.review.shortcutFailures")} {unavailable.map((item) => item.key).join(" · ")}</p> : null}
    </div>
  );
}

interface Props {
  onImported: () => void;
  notify: (message: string, style?: ToastStyle) => void;
  onBack?: () => void;
  onDone?: () => void;
}

export function Migration({ onImported, notify, onBack, onDone }: Props) {
  const { t } = useI18n();
  const [session] = useState(() => migrationSession({ preview: raycastImportPreview, commit: raycastImportCommit }));
  const [preview, setPreview] = useState<ImportPreview | null>(null);
  const [report, setReport] = useState<ImportReport | null>(null);
  const [selected, setSelected] = useState<ImportCategory[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [prompt, setPrompt] = useState(false);
  const [visible, setVisible] = useState(false);
  const [busy, setBusy] = useState<"parsing" | "committing" | null>(null);
  const path = useRef("");
  const field = useRef<HTMLInputElement>(null);
  const pending = useRef(false);
  useEffect(() => () => session.cancel(), [session]);

  function reset() {
    path.current = "";
    session.cancel();
    setError(null);
    setPrompt(false);
    setVisible(false);
    setPreview(null);
    setReport(null);
  }

  async function run(action: "pick" | "unlock" | "confirm") {
    if (pending.current) return;
    pending.current = true;
    setError(null);
    try {
      if (action === "confirm") {
        if (!preview) return;
        setBusy("committing");
        const answer = await session.confirm(preview.id, selected);
        reset();
        if (!answer) return;
        if (!answer.committed) {
          setError(answer.rolledBack ? t("settings.import.rolledBack") : t("settings.import.rollbackIncomplete"));
          return;
        }
        saveLastImport(answer);
        setReport(answer);
        if (answer.created || answer.updated) onImported();
        notify(t("settings.import.importedCount", { count: answer.created + answer.updated }), "success");
        return;
      }
      if (action === "pick") {
        const chosen = await raycastImportPickFile();
        if (!chosen) return;
        reset();
        path.current = chosen;
      }
      const secret = action === "unlock" ? field.current?.value : undefined;
      setBusy("parsing");
      setVisible(false);
      const result = await session.review(path.current, secret);
      if (!result) return;
      setPrompt(false);
      setPreview(result);
      setSelected(defaultCategories(result));
    } catch (failure) {
      if (failure === "error.import.passphrase_required" || failure === "error.import.bad_passphrase") {
        setPrompt(true);
        if (failure === "error.import.bad_passphrase") setError(errorMessage(failure));
      } else {
        reset();
        setError(errorMessage(failure));
      }
    } finally {
      pending.current = false;
      setBusy(null);
    }
  }

  if (busy) return <LoadingState variant="inline" detail={t(`import.progress.${busy}`)} />;
  const count = preview ? selectedCount(preview, selected) : 0;
  return (
    <div className="space-y-3">
      {error ? <p role="alert" className="text-[12px] text-destructive">{error}</p> : null}
      {prompt ? (
        <form className="space-y-3" onSubmit={(event) => { event.preventDefault(); void run("unlock"); }}>
          <label className="text-[13px]" htmlFor="migration-passphrase">{t("import.passphraseLabel")}</label>
          <div className="flex items-center gap-2">
            <Input id="migration-passphrase" ref={field} type={visible ? "text" : "password"} required autoFocus autoComplete="off"
              placeholder={t("onboarding.passphrase.placeholder")} />
            <Button type="button" size="sm" variant="ghost" aria-label={visible ? t("settings.import.hidePassphrase") : t("settings.import.showPassphrase")} onClick={() => setVisible(!visible)}>
              {visible ? <EyeOff /> : <Eye />}
            </Button>
          </div>
          <div className="flex justify-end gap-2">
            <Button type="button" variant="ghost" onClick={reset}>{t("common.cancel")}</Button>
            <Button type="submit">{t("import.parsePreview")}</Button>
          </div>
        </form>
      ) : preview ? (
        <>
          <MigrationReview preview={preview} selected={selected} toggle={(id) =>
            setSelected((current) => current.includes(id) ? current.filter((item) => item !== id) : [...current, id])} />
          <div className="flex items-center justify-end gap-2">
            <Button type="button" variant="ghost" onClick={reset}>{t("common.cancel")}</Button>
            <Button type="button" disabled={!count} onClick={() => void run("confirm")}>
              {count ? t("import.commitCount", { count }) : t("import.review.noChanges")}
            </Button>
          </div>
        </>
      ) : (
        <>
          {report ? <MigrationReport report={report} /> : null}
          <p className="text-[12px] text-muted-foreground">{t("import.review.store")}</p>
          <div className="flex flex-wrap items-center justify-end gap-2">
            {onBack && !report ? <Button type="button" variant="ghost" onClick={onBack}>{t("onboarding.action.back")}</Button> : null}
            {onDone ? <Button type="button" variant={report ? "default" : "secondary"} onClick={onDone}>
              {report ? t("onboarding.action.enterApp") : t("onboarding.action.skipToStart")}
            </Button> : null}
            {!report || !onDone ? <Button type="button" onClick={() => void run("pick")}>{t("onboarding.action.chooseFile")}</Button> : null}
          </div>
        </>
      )}
    </div>
  );
}
