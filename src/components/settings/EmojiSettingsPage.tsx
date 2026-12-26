import { useI18n } from "../../i18n/i18n";
import { platformModifier } from "../../interaction/contract";
import {
  EMOJI_SKIN_TONE_OPTIONS,
  type EmojiPrimaryAction,
  type EmojiSkinTone,
} from "../../lib/emojiLogic";
import { CommandListCard, type CommandRowData } from "./CommandListCard";
import {
  SegmentedControl,
  SettingsArtTile,
  SettingsButton,
  SettingsCard,
  SettingsFootnote,
  SettingsGroupTitle,
  SettingsHeroCard,
  SettingsRowC,
} from "./Controls";
import { SET_FOCUS_RING } from "./styles";

interface EmojiSettingsPageProps {
  platform: string;
  skinTone: EmojiSkinTone;
  primaryAction: EmojiPrimaryAction;
  pinnedCount: number;
  recentCount: number;
  selectedId: string | null;
  aliasMap: Map<string, string>;
  hotkeyMap: Map<string, string>;
  conflictMap: Map<string, string>;
  onSkinToneChange: (tone: EmojiSkinTone) => void;
  onPrimaryActionChange: (action: EmojiPrimaryAction) => void;
  onClearPinned: () => void;
  onClearRecent: () => void;
  onSelect: (id: string) => void;
  onSaveAlias: (commandId: string, alias: string) => void;
  onClearAlias: (commandId: string) => void;
  onSaveHotkey: (commandId: string, shortcut: string) => void;
  onClearHotkey: (commandId: string) => void;
}

export function EmojiSettingsPage({
  platform,
  skinTone,
  primaryAction,
  pinnedCount,
  recentCount,
  selectedId,
  aliasMap,
  hotkeyMap,
  conflictMap,
  onSkinToneChange,
  onPrimaryActionChange,
  onClearPinned,
  onClearRecent,
  onSelect,
  onSaveAlias,
  onClearAlias,
  onSaveHotkey,
  onClearHotkey,
}: EmojiSettingsPageProps) {
  const { t } = useI18n();
  const mod = platformModifier(platform);
  const filterShortcut = platform === "windows" ? `${mod}+P` : `${mod}P`;
  const actionShortcut = platform === "windows" ? `${mod}+K` : `${mod}K`;

  const rows: CommandRowData[] = [
    {
      id: "builtin:emoji",
      title: t("builtin.emoji.title"),
      icon: <SettingsArtTile name="emoji" size={24} />,
      alias: aliasMap.get("builtin:emoji") ?? null,
      shortcut: hotkeyMap.get("builtin:emoji") ?? null,
      conflict: conflictMap.get("builtin:emoji") ?? null,
    },
  ];

  return (
    <>
      <SettingsHeroCard
        icon={<SettingsArtTile name="emoji" size={34} />}
        title={t("settings.nav.emoji")}
        description={t("settings.page.emoji.subtitle")}
      />

      <SettingsGroupTitle>{t("settings.commandsHeading")}</SettingsGroupTitle>
      <SettingsCard>
        <CommandListCard
          items={rows}
          platform={platform}
          selectedId={selectedId}
          emptyText={t("settings.page.emoji.empty")}
          onSelect={onSelect}
          onSaveAlias={onSaveAlias}
          onClearAlias={onClearAlias}
          onSaveHotkey={onSaveHotkey}
          onClearHotkey={onClearHotkey}
        />
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.emoji.preferencesGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.emoji.primaryActionLabel")}
          sub={t("settings.page.emoji.primaryActionDesc")}
        >
          <SegmentedControl<EmojiPrimaryAction>
            value={primaryAction}
            ariaLabel={t("settings.page.emoji.primaryActionLabel")}
            options={[
              { value: "paste", label: t("settings.page.emoji.actionPaste") },
              { value: "copy", label: t("settings.page.emoji.actionCopy") },
            ]}
            onChange={onPrimaryActionChange}
          />
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.page.emoji.skinToneLabel")}
          sub={t("settings.page.emoji.skinToneDesc")}
        >
          <div
            className="inline-flex items-center gap-1 rounded-[7px] bg-sunken p-0.5"
            role="radiogroup"
            aria-label={t("settings.page.emoji.skinToneLabel")}
          >
            {EMOJI_SKIN_TONE_OPTIONS.map((option) => {
              const active = skinTone === option.id;
              const label = t(option.labelKey);
              return (
                <button
                  key={option.id}
                  type="button"
                  role="radio"
                  aria-checked={active}
                  aria-label={label}
                  title={label}
                  onClick={() => onSkinToneChange(option.id)}
                  className={[
                    "inline-flex h-[26px] w-[28px] cursor-pointer items-center justify-center rounded-[5px] border-0 text-[16px] leading-none transition-colors",
                    SET_FOCUS_RING,
                    active
                      ? "bg-elevated shadow-[0_1px_2px_rgba(0,0,0,0.18)]"
                      : "bg-transparent hover:bg-elevated/60",
                  ].join(" ")}
                >
                  <span aria-hidden="true">{option.preview}</span>
                </button>
              );
            })}
          </div>
        </SettingsRowC>
      </SettingsCard>

      <SettingsGroupTitle>{t("settings.page.emoji.dataGroup")}</SettingsGroupTitle>
      <SettingsCard>
        <SettingsRowC
          label={t("settings.page.emoji.recentLabel")}
          sub={
            recentCount > 0
              ? t("settings.page.emoji.recentCount", { count: recentCount })
              : t("settings.page.emoji.recentEmpty")
          }
        >
          <SettingsButton disabled={recentCount === 0} onClick={onClearRecent}>
            {t("settings.page.emoji.clearRecent")}
          </SettingsButton>
        </SettingsRowC>

        <SettingsRowC
          label={t("settings.page.emoji.pinnedLabel")}
          sub={
            pinnedCount > 0
              ? t("settings.page.emoji.pinnedCount", { count: pinnedCount })
              : t("settings.page.emoji.pinnedEmpty")
          }
        >
          <SettingsButton disabled={pinnedCount === 0} onClick={onClearPinned}>
            {t("settings.page.emoji.clearPinned")}
          </SettingsButton>
        </SettingsRowC>
      </SettingsCard>

      <SettingsFootnote>
        {t("settings.page.emoji.footnote", { filterShortcut, actionShortcut })}
      </SettingsFootnote>
    </>
  );
}
