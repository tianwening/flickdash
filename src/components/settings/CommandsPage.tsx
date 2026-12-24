import { useEffect, useState } from "react";
import { useI18n } from "../../i18n/i18n";
import type { LinkView } from "../../types";
import { Button } from "../ui/button";
import { HotkeyPage } from "./HotkeyPage";
import { LinksPage } from "./LinksPage";

export type CommandsTab = "shortcuts" | "quicklinks";

interface CommandsPageProps {
  initialTab?: CommandsTab;
  platform: string;
  hotkeyDraft: string;
  appliedHotkey: string;
  applying: boolean;
  setHotkeyDraft: (value: string) => void;
  applyHotkey: () => void;
  restoreDefaultHotkey: () => void;
  links: LinkView[];
  linkTitle: string;
  linkTarget: string;
  editingLink: LinkView | null;
  savingLink: boolean;
  setLinkTitle: (value: string) => void;
  setLinkTarget: (value: string) => void;
  saveLink: () => void;
  editLink: (entry: LinkView | null) => void;
  dropLink: (entry: LinkView) => void;
}

export function CommandsPage({
  initialTab = "shortcuts",
  platform,
  hotkeyDraft,
  appliedHotkey,
  applying,
  setHotkeyDraft,
  applyHotkey,
  restoreDefaultHotkey,
  links,
  linkTitle,
  linkTarget,
  editingLink,
  savingLink,
  setLinkTitle,
  setLinkTarget,
  saveLink,
  editLink,
  dropLink,
}: CommandsPageProps) {
  const { t } = useI18n();
  const [tab, setTab] = useState<CommandsTab>(initialTab);

  useEffect(() => {
    setTab(initialTab);
  }, [initialTab]);

  return (
    <div className="space-y-4">
      <div className="inline-flex items-center gap-0.5 rounded-control border border-border bg-sunken p-0.5">
        <Button
          type="button"
          size="xs"
          variant={tab === "shortcuts" ? "default" : "ghost"}
          onClick={() => setTab("shortcuts")}
        >
          {t("settings.commands.tabShortcuts")}
        </Button>
        <Button
          type="button"
          size="xs"
          variant={tab === "quicklinks" ? "default" : "ghost"}
          onClick={() => setTab("quicklinks")}
        >
          {t("settings.commands.tabQuicklinks")}
        </Button>
      </div>

      {tab === "shortcuts" ? (
        <HotkeyPage
          platform={platform}
          hotkeyDraft={hotkeyDraft}
          appliedHotkey={appliedHotkey}
          applying={applying}
          setHotkeyDraft={setHotkeyDraft}
          applyHotkey={applyHotkey}
          restoreDefaultHotkey={restoreDefaultHotkey}
        />
      ) : (
        <LinksPage
          links={links}
          linkTitle={linkTitle}
          linkTarget={linkTarget}
          editingLink={editingLink}
          savingLink={savingLink}
          setLinkTitle={setLinkTitle}
          setLinkTarget={setLinkTarget}
          saveLink={saveLink}
          editLink={editLink}
          dropLink={dropLink}
        />
      )}
    </div>
  );
}
