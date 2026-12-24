import { ArrowUpRight } from "lucide-react";
import { useI18n } from "../../i18n/i18n";
import type { LinkView } from "../../types";
import { Button } from "../ui/button";
import { Input } from "../ui/input";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import { SettingsGroup } from "./SettingsGroup";

interface QuicklinksSettingsPageProps {
  links: LinkView[];
  platform: string;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  linkTitle: string;
  linkTarget: string;
  editingLink: LinkView | null;
  savingLink: boolean;
  onSelect: (id: string) => void;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: () => void;
  editLink: (entry: LinkView | null) => void;
  dropLink: (entry: LinkView) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function QuicklinksSettingsPage({
  links,
  platform,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  linkTitle,
  linkTarget,
  editingLink,
  savingLink,
  onSelect,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  dropLink,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: QuicklinksSettingsPageProps) {
  const { t } = useI18n();

  const rows: CommandRowData[] = links.map((link) => {
    const commandId = link.id.startsWith("link:") ? link.id : `link:${link.id}`;
    return {
      id: commandId,
      title: link.title,
      subtitle: link.valid ? link.target : `${link.target} · ${link.error ?? t("settings.links.invalidUrl")}`,
      icon: (
        <span className="inline-flex h-[30px] w-[30px] items-center justify-center rounded-[8px] bg-gradient-to-br from-violet-500 to-purple-600 text-white">
          <ArrowUpRight size={15} aria-hidden="true" />
        </span>
      ),
      alias: aliasMap.get(commandId) ?? null,
      shortcut: hotkeyMap.get(commandId) ?? null,
      conflict: conflictMap.get(commandId) ?? null,
      badge: (
        <span className="mr-1 inline-flex items-center gap-1">
          <Button
            type="button"
            variant="ghost"
            size="xs"
            onClick={(event) => {
              event.stopPropagation();
              editLink(link);
            }}
          >
            {t("common.edit")}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="xs"
            className="text-destructive hover:text-destructive"
            onClick={(event) => {
              event.stopPropagation();
              dropLink(link);
            }}
          >
            {t("common.delete")}
          </Button>
        </span>
      ),
    };
  });

  return (
    <div className="space-y-5">
      <SettingsGroup title={t("settings.commandsHeading")}>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.links.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsGroup>

      <SettingsGroup
        title={
          editingLink
            ? t("settings.links.editHeading")
            : t("settings.links.addHeading")
        }
      >
        <div className="flex flex-wrap items-center gap-2 px-3.5 py-3">
          <Input
            className="h-8 w-[160px] bg-sunken text-[12.5px]"
            value={linkTitle}
            onChange={(event) => setLinkTitle(event.target.value)}
            aria-label={t("settings.links.titleAria")}
            placeholder={t("settings.links.titlePlaceholder")}
          />
          <Input
            className="h-8 min-w-[200px] flex-1 bg-sunken text-[12.5px]"
            value={linkTarget}
            onChange={(event) => setLinkTarget(event.target.value)}
            aria-label={t("settings.links.targetAria")}
            placeholder={t("settings.links.targetPlaceholder")}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                event.preventDefault();
                saveLink();
              }
            }}
          />
          <Button type="button" variant="default" size="sm" onClick={saveLink} disabled={savingLink}>
            {editingLink ? t("common.save") : t("common.add")}
          </Button>
          {editingLink ? (
            <Button type="button" variant="ghost" size="sm" onClick={() => editLink(null)}>
              {t("common.cancel")}
            </Button>
          ) : null}
        </div>
        <div className="px-3.5 py-2 text-[11.5px] text-faint-foreground">
          {t("settings.links.note")}
        </div>
      </SettingsGroup>
    </div>
  );
}
