import { useEffect, useMemo, useState } from "react";
import {
  buildUnifiedCommandGroups,
  detectHotkeyConflict,
  filterUnifiedCommands,
  shortcutFromKeyEvent,
  type CommandHotkeyBinding,
  type HotkeyGroupId,
  type UnifiedCommandItem,
} from "../../settings/commandHotkeys";
import {
  aliasApply,
  aliasList,
  aliasRemove,
  commandHotkeyClear,
  commandHotkeySave,
  commandHotkeysList,
  linkList,
  search,
} from "../../ipc";
import { errorMessage, translateText, useI18n } from "../../i18n/i18n";
import { formatShortcut, hotkeyDraftState } from "../../settings/settings";
import type { AliasView, LinkView, SearchResult } from "../../types";
import { Badge } from "../ui/badge";
import { Button } from "../ui/button";
import { Card } from "../ui/card";
import { Input } from "../ui/input";
import { SettingsGroup, SettingsRow } from "./SettingsGroup";
import { SettingsPageHeader } from "./SettingsPageHeader";
import { SettingsTable, SettingsTableRow } from "./SettingsTable";

interface Props {
  platform: string;
  hotkeyDraft: string;
  appliedHotkey: string;
  applying: boolean;
  setHotkeyDraft: (value: string) => void;
  applyHotkey: () => void;
  restoreDefaultHotkey: () => void;
}

const GROUP_ORDER: HotkeyGroupId[] = ["commands", "applications", "quicklinks"];

export function HotkeyPage({
  platform,
  hotkeyDraft,
  appliedHotkey,
  applying,
  setHotkeyDraft,
  applyHotkey,
  restoreDefaultHotkey,
}: Props) {
  const { t } = useI18n();
  const draftState = hotkeyDraftState(hotkeyDraft, appliedHotkey);
  const [bindings, setBindings] = useState<CommandHotkeyBinding[]>([]);
  const [commands, setCommands] = useState<SearchResult[]>([]);
  const [links, setLinks] = useState<LinkView[]>([]);
  const [aliases, setAliases] = useState<AliasView[]>([]);
  const [filterQuery, setFilterQuery] = useState("");
  const [recordingId, setRecordingId] = useState<string | null>(null);
  const [recordingGlobal, setRecordingGlobal] = useState(false);
  const [aliasDrafts, setAliasDrafts] = useState<Record<string, string>>({});
  const [rowErrors, setRowErrors] = useState<Record<string, string>>({});

  useEffect(() => {
    let active = true;
    void Promise.all([
      commandHotkeysList().catch(() => [] as CommandHotkeyBinding[]),
      search("").catch(() => [] as SearchResult[]),
      linkList().catch(() => [] as LinkView[]),
      aliasList().catch(() => [] as AliasView[]),
    ]).then(([loadedBindings, loadedCommands, loadedLinks, loadedAliases]) => {
      if (!active) return;
      setBindings(loadedBindings);
      setCommands(loadedCommands);
      setLinks(loadedLinks);
      setAliases(loadedAliases);
    });
    return () => {
      active = false;
    };
  }, []);

  const grouped = useMemo(
    () => buildUnifiedCommandGroups(commands, links, aliases, bindings),
    [commands, links, aliases, bindings],
  );

  const filteredGroups = useMemo(() => {
    return {
      commands: filterUnifiedCommands(grouped.commands, filterQuery),
      applications: filterUnifiedCommands(grouped.applications, filterQuery),
      quicklinks: filterUnifiedCommands(grouped.quicklinks, filterQuery),
    };
  }, [grouped, filterQuery]);

  const columns = [
    { id: "command", label: t("settings.table.command"), grow: 2 },
    { id: "alias", label: t("settings.table.alias"), width: 136, noTruncate: true },
    { id: "shortcut", label: t("settings.table.shortcut"), width: 184, noTruncate: true },
  ];

  const groupLabel = (groupId: HotkeyGroupId) => {
    if (groupId === "applications") return t("settings.hotkey.groupApplications");
    if (groupId === "quicklinks") return t("settings.hotkey.groupQuicklinks");
    return t("settings.hotkey.groupCommands");
  };

  const setRowError = (commandId: string, message: string | null) => {
    setRowErrors((prev) => {
      if (message === null) {
        if (!(commandId in prev)) return prev;
        const next = { ...prev };
        delete next[commandId];
        return next;
      }
      return { ...prev, [commandId]: message };
    });
  };

  const saveInlineHotkey = async (commandId: string, shortcut: string) => {
    const err = detectHotkeyConflict(commandId, shortcut, appliedHotkey, bindings);
    if (err) {
      setRowError(commandId, err);
      return;
    }
    try {
      const saved = await commandHotkeySave(commandId, shortcut);
      setBindings((prev) => [
        ...prev.filter((item) => item.command_id !== saved.command_id),
        saved,
      ]);
      setRowError(commandId, null);
      setRecordingId(null);
    } catch (error) {
      setRowError(commandId, errorMessage(error));
    }
  };

  const clearInlineHotkey = async (commandId: string) => {
    try {
      await commandHotkeyClear(commandId);
      setBindings((prev) => prev.filter((item) => item.command_id !== commandId));
      setRowError(commandId, null);
      if (recordingId === commandId) setRecordingId(null);
    } catch (error) {
      setRowError(commandId, errorMessage(error));
    }
  };

  const commitInlineAlias = async (item: UnifiedCommandItem) => {
    const hasDraft = item.commandId in aliasDrafts;
    if (!hasDraft) return;
    const nextAlias = aliasDrafts[item.commandId].trim();
    const prevAlias = item.alias ?? "";
    if (nextAlias === prevAlias) {
      setAliasDrafts((prev) => {
        const copy = { ...prev };
        delete copy[item.commandId];
        return copy;
      });
      return;
    }
    try {
      if (!nextAlias) {
        if (prevAlias) {
          await aliasRemove(item.commandId, prevAlias);
          setAliases((prev) =>
            prev.filter((entry) => !(entry.commandId === item.commandId && entry.alias === prevAlias)),
          );
        }
      } else {
        const saved = await aliasApply(
          nextAlias,
          item.commandId,
          prevAlias ? item.commandId : undefined,
          prevAlias || undefined,
        );
        setAliases((prev) => [
          ...prev.filter(
            (entry) =>
              !(entry.commandId === item.commandId && entry.alias === prevAlias) &&
              entry.alias !== saved.alias,
          ),
          saved,
        ]);
      }
      setRowError(item.commandId, null);
      setAliasDrafts((prev) => {
        const copy = { ...prev };
        delete copy[item.commandId];
        return copy;
      });
    } catch (error) {
      setRowError(item.commandId, errorMessage(error));
    }
  };

  return (
    <div className="space-y-5">
      <SettingsGroup
        title={t("settings.hotkey.globalHeading")}
        actions={
          <Button type="button" variant="ghost" size="xs" onClick={() => void restoreDefaultHotkey()}>
            {t("common.restoreDefault")}
          </Button>
        }
      >
        <SettingsRow
          title={t("settings.hotkey.toggleLabel")}
          description={t("settings.hotkey.note", { example: "ctrl+alt+space" })}
        >
          <Button
            type="button"
            variant={recordingGlobal ? "default" : "secondary"}
            size="xs"
            className="font-mono"
            onClick={() => setRecordingGlobal((current) => !current)}
            onKeyDown={(event) => {
              if (!recordingGlobal || event.nativeEvent.isComposing) return;
              if (event.key === "Escape") {
                event.preventDefault();
                setRecordingGlobal(false);
                return;
              }
              const recorded = shortcutFromKeyEvent(event);
              if (recorded) {
                event.preventDefault();
                setHotkeyDraft(recorded);
                setRecordingGlobal(false);
              }
            }}
          >
            {recordingGlobal
              ? t("settings.hotkey.recording")
              : t("settings.hotkey.recordGlobal")}
          </Button>
          <Badge className="font-mono">{formatShortcut(appliedHotkey, platform)}</Badge>
        </SettingsRow>

        <div className="space-y-1.5 px-3.5 py-2.5">
          <div className="flex items-center gap-2">
            <Input
              value={hotkeyDraft}
              onChange={(event) => setHotkeyDraft(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                  event.preventDefault();
                  void applyHotkey();
                }
              }}
              aria-label={t("settings.hotkey.globalAria")}
              placeholder="ctrl+alt+space"
              spellCheck={false}
              autoComplete="off"
              className="h-8 font-mono text-[12.5px]"
            />
            <Button
              type="button"
              variant="default"
              size="sm"
              onClick={() => void applyHotkey()}
              disabled={applying || !draftState.dirty}
            >
              {applying ? t("common.applying") : t("common.apply")}
            </Button>
          </div>
          {draftState.hint ? (
            <div className="text-[12px] text-muted-foreground">{draftState.hint}</div>
          ) : null}
        </div>
      </SettingsGroup>

      <Card className="space-y-4 p-3.5">
        <SettingsPageHeader title={t("settings.hotkey.unifiedHeading")} />
        <Input
          value={filterQuery}
          onChange={(event) => setFilterQuery(event.target.value)}
          aria-label={t("settings.hotkey.searchAria")}
          placeholder={t("settings.hotkey.searchPlaceholder")}
          spellCheck={false}
          autoComplete="off"
        />
        {GROUP_ORDER.map((groupId) => {
          const items = filteredGroups[groupId];
          return (
            <section key={groupId} className="space-y-2">
              <div className="flex items-center justify-between">
                <h3 className="text-[12px] font-medium text-muted-foreground">
                  {groupLabel(groupId)}
                </h3>
                <span className="text-[11px] text-muted-foreground">{items.length}</span>
              </div>
              {items.length === 0 ? (
                <div className="rounded-control border border-dashed border-border py-4 text-center text-[12px] text-muted-foreground">
                  {t("settings.hotkey.emptyGroup")}
                </div>
              ) : (
                <SettingsTable columns={columns} ariaLabel={groupLabel(groupId)}>
                  {items.map((item) => {
                    const isRecording = recordingId === item.commandId;
                    const displayTitle = translateText(item.title);
                    const displaySubtitle = item.subtitle ? translateText(item.subtitle) : null;
                    const aliasValue =
                      item.commandId in aliasDrafts
                        ? aliasDrafts[item.commandId]
                        : (item.alias ?? "");
                    const rowError = rowErrors[item.commandId] ?? null;
                    return (
                      <div key={item.commandId}>
                        <SettingsTableRow columns={columns}>
                          <span className="block truncate" title={displaySubtitle ?? item.commandId}>
                            <span className="font-medium text-foreground">{displayTitle}</span>
                            {displaySubtitle ? (
                              <span className="ml-2 text-[12px] text-muted-foreground">
                                {displaySubtitle}
                              </span>
                            ) : null}
                          </span>
                          <Input
                            value={aliasValue}
                            onChange={(event) => {
                              const value = event.target.value;
                              setAliasDrafts((prev) => ({ ...prev, [item.commandId]: value }));
                            }}
                            onBlur={() => void commitInlineAlias(item)}
                            onKeyDown={(event) => {
                              if (event.key === "Enter" && !event.nativeEvent.isComposing) {
                                event.preventDefault();
                                void commitInlineAlias(item);
                              } else if (event.key === "Escape") {
                                setAliasDrafts((prev) => {
                                  const copy = { ...prev };
                                  delete copy[item.commandId];
                                  return copy;
                                });
                              }
                            }}
                            aria-label={t("settings.hotkey.aliasAria", { name: displayTitle })}
                            placeholder={t("settings.hotkey.aliasPlaceholder")}
                            className="h-7 px-2 text-[12px]"
                            spellCheck={false}
                            autoComplete="off"
                          />
                          <span className="inline-flex items-center justify-end gap-1">
                            <Button
                              type="button"
                              variant={isRecording ? "default" : "secondary"}
                              size="xs"
                              aria-label={t("settings.hotkey.recordAria")}
                              onClick={() => {
                                setRecordingId(isRecording ? null : item.commandId);
                                setRowError(item.commandId, null);
                              }}
                              onKeyDown={(event) => {
                                if (!isRecording || event.nativeEvent.isComposing) return;
                                if (event.key === "Escape") {
                                  event.preventDefault();
                                  setRecordingId(null);
                                  setRowError(item.commandId, null);
                                  return;
                                }
                                if (event.key === "Backspace" || event.key === "Delete") {
                                  event.preventDefault();
                                  void clearInlineHotkey(item.commandId);
                                  return;
                                }
                                const recorded = shortcutFromKeyEvent(event);
                                if (recorded) {
                                  event.preventDefault();
                                  void saveInlineHotkey(item.commandId, recorded);
                                }
                              }}
                              className="font-mono"
                            >
                              {isRecording
                                ? t("settings.hotkey.recording")
                                : item.shortcut
                                  ? formatShortcut(item.shortcut, platform)
                                  : t("settings.hotkey.setShortcut")}
                            </Button>
                            {item.shortcut ? (
                              <Button
                                type="button"
                                variant="ghost"
                                size="xs"
                                onClick={() => void clearInlineHotkey(item.commandId)}
                              >
                                {t("common.clear")}
                              </Button>
                            ) : null}
                          </span>
                        </SettingsTableRow>
                        {rowError ? (
                          <div className="px-3 pb-2 text-[12px] text-destructive">{rowError}</div>
                        ) : null}
                      </div>
                    );
                  })}
                </SettingsTable>
              )}
            </section>
          );
        })}
      </Card>
    </div>
  );
}
