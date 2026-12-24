import { useState } from "react";
import { FileSearch, Folder } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import { fileRootsPick } from "../../ipc";
import { addAuthorizedRoot } from "../../settings/privacyPolicy";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup } from "./SettingsGroup";

interface FilesSettingsPageProps {
  authorizedRoots: string[];
  onAuthorizeRoot: (root: string) => void;
  onRevokeRoot: (root: string) => void;
  error?: string;
  platform?: string;
  selectedId?: string | null;
  aliasMap?: Map<string, string>;
  hotkeyMap?: Map<string, string>;
  conflictMap?: Map<string, string>;
  onSelect?: (id: string) => void;
  onSaveAlias?: (commandId: string, alias: string) => void;
  onClearAlias?: (commandId: string) => void;
  onSaveHotkey?: (commandId: string, shortcut: string) => void;
  onClearHotkey?: (commandId: string) => void;
}

export function FilesSettingsPage({
  authorizedRoots,
  onAuthorizeRoot,
  onRevokeRoot,
  error = "",
  platform = "macos",
  selectedId = null,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: FilesSettingsPageProps) {
  const { t } = useI18n();
  const [rootInput, setRootInput] = useState("");

  const handleAddRoot = () => {
    const next = addAuthorizedRoot(authorizedRoots, rootInput);
    if (next !== authorizedRoots) {
      onAuthorizeRoot(rootInput.trim());
    }
    setRootInput("");
  };

  const handlePickRoot = async () => {
    const picked = await fileRootsPick();
    if (!picked) return;
    onAuthorizeRoot(picked);
  };

  const commandRows: CommandRowData[] = [
    {
      id: "builtin:file-search",
      title: t("builtin.file-search.title"),
      subtitle: t("builtin.file-search.description"),
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-sky-500 to-sky-600 text-white">
          <FileSearch size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap?.get("builtin:file-search") ?? null,
      shortcut: hotkeyMap?.get("builtin:file-search") ?? null,
      conflict: conflictMap?.get("builtin:file-search") ?? null,
    },
  ];

  return (
    <div className="space-y-5">
      {error ? (
        <div className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {error}
        </div>
      ) : null}

      {onSaveAlias && onSaveHotkey ? (
        <SettingsGroup title={t("settings.commandsHeading")}>
          <CommandListCard
            items={commandRows}
            platform={platform}
            selectedId={selectedId}
            emptyText={t("settings.page.shortcuts.empty")}
            onSelect={onSelect}
            onSaveAlias={onSaveAlias}
            onClearAlias={onClearAlias}
            onSaveHotkey={onSaveHotkey}
            onClearHotkey={onClearHotkey}
          />
        </SettingsGroup>
      ) : null}

      <SettingsGroup
        title={t("settings.privacy.rootsHeading")}
        actions={
          <Button type="button" variant="default" size="xs" onClick={() => void handlePickRoot()}>
            {t("settings.privacy.pickFolder")}
          </Button>
        }
      >
        <div className="flex items-center gap-2 px-3.5 py-3">
          <Input
            type="text"
            placeholder={t("settings.privacy.rootsPlaceholder")}
            value={rootInput}
            onChange={(event) => setRootInput(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                handleAddRoot();
              }
            }}
          />
          <Button type="button" variant="secondary" size="sm" onClick={handleAddRoot}>
            {t("settings.privacy.authorize")}
          </Button>
        </div>
        {authorizedRoots.length === 0 ? (
          <div className="px-3.5 py-5 text-center text-[12px] text-faint-foreground">
            {t("settings.files.emptyRoots")}
          </div>
        ) : (
          authorizedRoots.map((root) => (
            <div key={root} className="flex items-center justify-between gap-3 px-3.5 py-2.5 text-[13px]">
              <span className="flex min-w-0 items-center gap-2.5">
                <span className="inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-[7px] bg-blue-500/15 text-blue-600 dark:text-blue-400">
                  <Folder size={14} aria-hidden="true" />
                </span>
                <span className="truncate font-mono text-[12px] text-foreground">{root}</span>
              </span>
              <Button type="button" variant="ghost" size="xs" onClick={() => onRevokeRoot(root)}>
                {t("common.remove")}
              </Button>
            </div>
          ))
        )}
      </SettingsGroup>
    </div>
  );
}
