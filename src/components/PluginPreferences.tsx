import { t } from "../i18n";
import { useEffect, useState } from "react";

import { errorMessage as localizeError } from "../i18n";
export type PreferenceKind =
  | "textfield"
  | "password"
  | "checkbox"
  | "dropdown"
  | "file"
  | "directory"
  | "appPicker";

export interface PreferenceOption {
  title: string;
  value: string;
}

export interface ManifestPreference {
  name: string;
  type: PreferenceKind;
  required?: boolean;
  default?: unknown;
  label?: string;
  title?: string;
  placeholder?: string;
  description?: string;
  data?: PreferenceOption[];
}

export interface ManifestCommandWithPreferences {
  name: string;
  title?: string;
  preferences?: ManifestPreference[];
}

export interface PluginPreferenceManifest {
  name: string;
  title?: string;
  preferences?: ManifestPreference[];
  commands?: ManifestCommandWithPreferences[];
}

export interface PreferenceField {
  key: string;
  name: string;
  scope: "extension" | "command";
  commandName: string | null;
  commandTitle: string | null;
  type: PreferenceKind;
  label: string;
  placeholder: string;
  description: string;
  required: boolean;
  defaultValue: unknown;
  hasDefault: boolean;
  options: PreferenceOption[];
}

export type PreferenceDraftMap = Record<string, unknown>;

export interface PreferenceValidationResult {
  valid: boolean;
  errors: Record<string, string>;
}

export interface PreferenceDraftState {
  extensionId: string;
  values: PreferenceDraftMap;
  errors: Record<string, string>;
  saveError: string | null;
  dirty: boolean;
  saving: boolean;
}

export type PreparePayloadResult =
  | { ok: true; payload: Record<string, unknown> }
  | { ok: false; errors: Record<string, string>; message: string };

export interface PluginPreferencesProps {
  extensionId: string;
  title?: string;
  manifest: PluginPreferenceManifest;
  initialValues?: Record<string, unknown> | null;
  busy?: boolean;
  error?: string | null;
  onSave: (extensionId: string, values: Record<string, unknown>) => Promise<void> | void;
  onReset?: (extensionId: string) => void;
  onClose?: () => void;
}

const PASSWORD_TYPE: PreferenceKind = "password";

export const PASSWORD_PREFERENCE_NOTICE = t("prefs.passwordNotice");

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === "object" && !Array.isArray(value);
}

function normalizeOptions(raw: unknown): PreferenceOption[] {
  if (!Array.isArray(raw)) return [];
  const options: PreferenceOption[] = [];
  for (const item of raw) {
    if (!isPlainObject(item)) continue;
    if (typeof item.value !== "string") continue;
    const optionTitle = typeof item.title === "string" && item.title.trim() !== ""
      ? item.title
      : item.value;
    options.push({ title: optionTitle, value: item.value });
  }
  return options;
}

function normalizeField(
  raw: ManifestPreference,
  scope: "extension" | "command",
  commandName: string | null,
  commandTitle: string | null,
): PreferenceField {
  const displayLabel =
    (typeof raw.label === "string" && raw.label.trim() !== "" ? raw.label : null) ??
    (typeof raw.title === "string" && raw.title.trim() !== "" ? raw.title : null) ??
    raw.name;
  const key = scope === "command" && commandName ? `${commandName}:${raw.name}` : raw.name;
  const hasDefault = Object.prototype.hasOwnProperty.call(raw, "default") && raw.default !== undefined;
  return {
    key,
    name: raw.name,
    scope,
    commandName,
    commandTitle,
    type: raw.type,
    label: displayLabel,
    placeholder: typeof raw.placeholder === "string" ? raw.placeholder : "",
    description: typeof raw.description === "string" ? raw.description : "",
    required: raw.required === true,
    defaultValue: hasDefault ? raw.default : undefined,
    hasDefault,
    options: raw.type === "dropdown" ? normalizeOptions(raw.data) : [],
  };
}

export function buildPreferenceFields(manifest: PluginPreferenceManifest | null | undefined): PreferenceField[] {
  if (!manifest || !isPlainObject(manifest)) return [];
  const fields: PreferenceField[] = [];
  const seen = new Set<string>();
  if (Array.isArray(manifest.preferences)) {
    for (const raw of manifest.preferences) {
      if (!raw || typeof raw.name !== "string" || raw.name.trim() === "") continue;
      const field = normalizeField(raw, "extension", null, null);
      if (seen.has(field.key)) continue;
      seen.add(field.key);
      fields.push(field);
    }
  }
  if (Array.isArray(manifest.commands)) {
    for (const command of manifest.commands) {
      if (!command || typeof command.name !== "string" || command.name.trim() === "") continue;
      if (!Array.isArray(command.preferences)) continue;
      const cmdTitle = typeof command.title === "string" && command.title.trim() !== ""
        ? command.title
        : command.name;
      for (const raw of command.preferences) {
        if (!raw || typeof raw.name !== "string" || raw.name.trim() === "") continue;
        const field = normalizeField(raw, "command", command.name, cmdTitle);
        if (seen.has(field.key)) continue;
        seen.add(field.key);
        fields.push(field);
      }
    }
  }
  return fields;
}

export function initialPreferenceValues(
  fields: PreferenceField[],
  saved?: Record<string, unknown> | null,
): PreferenceDraftMap {
  const result: PreferenceDraftMap = {};
  const source = isPlainObject(saved) ? saved : {};
  for (const field of fields) {
    if (field.type === PASSWORD_TYPE) continue;
    if (Object.prototype.hasOwnProperty.call(source, field.key) && source[field.key] !== null && source[field.key] !== undefined) {
      result[field.key] = source[field.key];
      continue;
    }
    if (field.hasDefault && field.defaultValue !== null && field.defaultValue !== undefined) {
      result[field.key] = field.defaultValue;
      continue;
    }
    if (field.type === "checkbox") {
      result[field.key] = false;
    } else if (field.type === "appPicker") {
      result[field.key] = "";
    } else {
      result[field.key] = "";
    }
  }
  return result;
}

export function sanitizePreferenceValues(
  fields: PreferenceField[],
  values: PreferenceDraftMap,
): Record<string, unknown> {
  const sanitized: Record<string, unknown> = {};
  const source = isPlainObject(values) ? values : {};
  for (const field of fields) {
    if (field.type === PASSWORD_TYPE) continue;
    if (!Object.prototype.hasOwnProperty.call(source, field.key)) continue;
    const entry = source[field.key];
    if (entry === null || entry === undefined) continue;
    if (field.type === "checkbox") {
      sanitized[field.key] = entry;
    } else if (field.type === "appPicker") {
      if (typeof entry === "string") {
        if (entry.trim() !== "") sanitized[field.key] = entry;
      } else if (isPlainObject(entry)) {
        sanitized[field.key] = entry;
      }
    } else if (typeof entry === "string") {
      if (entry.trim() !== "" || field.required) sanitized[field.key] = entry;
    } else {
      sanitized[field.key] = entry;
    }
  }
  return sanitized;
}

function isEmptyValue(value: unknown): boolean {
  if (value === undefined || value === null) return true;
  if (typeof value === "string") return value.trim() === "";
  return false;
}

export function validatePreferenceValues(
  fields: PreferenceField[],
  values: PreferenceDraftMap,
): PreferenceValidationResult {
  const errors: Record<string, string> = {};
  const source = isPlainObject(values) ? values : {};

  for (const field of fields) {
    const hasValue = Object.prototype.hasOwnProperty.call(source, field.key);
    const entry = hasValue ? source[field.key] : undefined;

    if (field.type === PASSWORD_TYPE) {
      if (field.required || field.hasDefault || (hasValue && !isEmptyValue(entry))) {
        errors[field.key] = PASSWORD_PREFERENCE_NOTICE;
      }
      continue;
    }

    if (isEmptyValue(entry)) {
      if (field.required) {
        errors[field.key] = t("prefs.error.required", { label: field.label });
      }
      continue;
    }

    if (field.type === "checkbox") {
      if (typeof entry !== "boolean") {
        errors[field.key] = t("prefs.error.boolean", { label: field.label });
      }
      continue;
    }

    if (field.type === "appPicker") {
      if (typeof entry !== "string" && !isPlainObject(entry)) {
        errors[field.key] = t("prefs.error.app", { label: field.label });
      }
      continue;
    }

    if (typeof entry !== "string") {
      errors[field.key] = t("prefs.error.text", { label: field.label });
      continue;
    }

    if (field.type === "dropdown" && field.options.length > 0) {
      const allowed = field.options.some((option) => option.value === entry);
      if (!allowed) {
        errors[field.key] = t("prefs.error.option", { label: field.label });
      }
    }
  }

  return {
    valid: Object.keys(errors).length === 0,
    errors,
  };
}

export function createPreferenceDraftState(
  extensionId: string,
  manifest: PluginPreferenceManifest,
  saved?: Record<string, unknown> | null,
): PreferenceDraftState {
  const fields = buildPreferenceFields(manifest);
  return {
    extensionId,
    values: initialPreferenceValues(fields, saved),
    errors: {},
    saveError: null,
    dirty: false,
    saving: false,
  };
}

export function switchPreferenceExtension(
  current: PreferenceDraftState,
  nextExtensionId: string,
  nextManifest: PluginPreferenceManifest,
  nextSaved?: Record<string, unknown> | null,
): PreferenceDraftState {
  if (current.extensionId === nextExtensionId) return current;
  return createPreferenceDraftState(nextExtensionId, nextManifest, nextSaved);
}

export function updatePreferenceValue(
  state: PreferenceDraftState,
  fields: PreferenceField[],
  fieldKey: string,
  value: unknown,
): PreferenceDraftState {
  const field = fields.find((item) => item.key === fieldKey);
  if (field && field.type === PASSWORD_TYPE) {
    return {
      ...state,
      errors: { ...state.errors, [fieldKey]: PASSWORD_PREFERENCE_NOTICE },
      saveError: null,
    };
  }
  const nextErrors = { ...state.errors };
  delete nextErrors[fieldKey];
  return {
    ...state,
    values: { ...state.values, [fieldKey]: value },
    errors: nextErrors,
    saveError: null,
    dirty: true,
  };
}

export function resetPreferenceDraft(
  state: PreferenceDraftState,
  fields: PreferenceField[],
): PreferenceDraftState {
  return {
    ...state,
    values: initialPreferenceValues(fields, null),
    errors: {},
    saveError: null,
    dirty: true,
    saving: false,
  };
}

export function applySaveFailure(
  state: PreferenceDraftState,
  errorMessage: string,
): PreferenceDraftState {
  return {
    ...state,
    saveError: errorMessage.trim() !== "" ? errorMessage : t("prefs.error.saveFailed"),
    saving: false,
  };
}

export function preparePreferencePayload(
  fields: PreferenceField[],
  values: PreferenceDraftMap,
): PreparePayloadResult {
  const validation = validatePreferenceValues(fields, values);
  if (!validation.valid) {
    const firstError = Object.values(validation.errors)[0] ?? t("prefs.error.validationFailed");
    return { ok: false, errors: validation.errors, message: firstError };
  }
  return {
    ok: true,
    payload: sanitizePreferenceValues(fields, values),
  };
}

function formatAppPickerValue(value: unknown): string {
  if (typeof value === "string") return value;
  if (isPlainObject(value)) {
    if (typeof value.name === "string") return value.name;
    if (typeof value.path === "string") return value.path;
  }
  return "";
}

export function PluginPreferences(props: PluginPreferencesProps) {
  const {
    extensionId,
    title,
    manifest,
    initialValues = null,
    busy = false,
    error = null,
    onSave,
    onReset,
    onClose,
  } = props;

  const fields = buildPreferenceFields(manifest);
  const [draft, setDraft] = useState<PreferenceDraftState>(() =>
    createPreferenceDraftState(extensionId, manifest, initialValues),
  );

  useEffect(() => {
    setDraft((current) => switchPreferenceExtension(current, extensionId, manifest, initialValues));
  }, [extensionId, manifest, initialValues]);

  const activeDraft = draft.extensionId === extensionId
    ? draft
    : createPreferenceDraftState(extensionId, manifest, initialValues);
  const running = busy === true || activeDraft.saving;
  const displayedError = error ?? activeDraft.saveError;
  const extensionFields = fields.filter((field) => field.scope === "extension");
  const commandGroups = new Map<string, { title: string; fields: PreferenceField[] }>();
  for (const field of fields) {
    if (field.scope !== "command" || !field.commandName) continue;
    const existing = commandGroups.get(field.commandName);
    if (existing) {
      existing.fields.push(field);
    } else {
      commandGroups.set(field.commandName, {
        title: field.commandTitle ?? field.commandName,
        fields: [field],
      });
    }
  }

  async function handleSave() {
    const prepared = preparePreferencePayload(fields, activeDraft.values);
    if (!prepared.ok) {
      setDraft((current) => ({
        ...current,
        errors: prepared.errors,
        saveError: prepared.message,
      }));
      return;
    }
    setDraft((current) => ({ ...current, saving: true, errors: {}, saveError: null }));
    try {
      await onSave(extensionId, prepared.payload);
      setDraft((current) => ({
        ...current,
        saving: false,
        dirty: false,
        errors: {},
        saveError: null,
      }));
    } catch (reason) {
      const message = reason instanceof Error ? reason.message : localizeError(reason);
      setDraft((current) => applySaveFailure(current, message));
    }
  }

  function handleReset() {
    setDraft((current) => resetPreferenceDraft(current, fields));
    if (onReset) onReset(extensionId);
  }

  function renderField(field: PreferenceField) {
    const fieldId = `pref-${extensionId}-${field.key}`;
    const fieldError = activeDraft.errors[field.key];
    const rawValue = activeDraft.values[field.key];
    const isPassword = field.type === PASSWORD_TYPE;

    return (
      <div key={field.key}>
        <div className="flex items-center gap-2 py-1">
          <label className="w-36 shrink-0 text-[13px] font-medium text-foreground" htmlFor={fieldId}>
            {field.label}
            {field.required ? <span aria-hidden="true"> *</span> : null}
          </label>

          {isPassword ? (
            <input
              id={fieldId}
              type="password"
              value=""
              placeholder={t("prefs.passwordPlaceholder")}
              disabled={true}
              readOnly={true}
              aria-invalid={Boolean(fieldError)}
            />
          ) : field.type === "checkbox" ? (
            <Switch
              id={fieldId}
              checked={rawValue === true}
              aria-label={field.label}
              disabled={running}
              onCheckedChange={(checked) =>
                setDraft((current) =>
                  updatePreferenceValue(current, fields, field.key, checked),
                )
              }
            />
          ) : field.type === "dropdown" ? (
            <select
              id={fieldId}
              aria-label={field.label}
              aria-invalid={Boolean(fieldError)}
              disabled={running}
              value={typeof rawValue === "string" ? rawValue : ""}
              onChange={(event) =>
                setDraft((current) =>
                  updatePreferenceValue(current, fields, field.key, event.target.value),
                )
              }
            >
              {field.required ? null : <option value="">{t("prefs.selectPlaceholder")}</option>}
              {field.options.map((option) => (
                <option key={option.value} value={option.value}>
                  {option.title}
                </option>
              ))}
            </select>
          ) : field.type === "appPicker" ? (
            <input
              id={fieldId}
              type="text"
              aria-label={field.label}
              aria-invalid={Boolean(fieldError)}
              placeholder={field.placeholder || t("prefs.appPlaceholder")}
              disabled={running}
              value={formatAppPickerValue(rawValue)}
              onChange={(event) =>
                setDraft((current) =>
                  updatePreferenceValue(current, fields, field.key, event.target.value),
                )
              }
            />
          ) : (
            <input
              id={fieldId}
              type="text"
              aria-label={field.label}
              aria-invalid={Boolean(fieldError)}
              placeholder={field.placeholder}
              disabled={running}
              value={typeof rawValue === "string" ? rawValue : ""}
              onChange={(event) =>
                setDraft((current) =>
                  updatePreferenceValue(current, fields, field.key, event.target.value),
                )
              }
            />
          )}
        </div>

        {isPassword ? (
          <p className="mt-1 text-[12px] text-muted-foreground">{PASSWORD_PREFERENCE_NOTICE}</p>
        ) : field.description ? (
          <p className="mt-1 text-[12px] text-muted-foreground">{field.description}</p>
        ) : null}

        {fieldError ? (
          <p className="mt-1 rounded-control border border-destructive/30 bg-destructive/10 px-2.5 py-1.5 text-[12px] text-destructive" role="alert">
            {fieldError}
          </p>
        ) : null}
      </div>
    );
  }

  return (
    <section
      className="space-y-3 rounded-panel border border-border bg-elevated/60 p-3.5 shadow-sm"
      data-extension-id={extensionId}
      aria-busy={running}
      aria-label={t("prefs.heading", { title: title ?? manifest.title ?? extensionId })}
    >
      <h2>{t("prefs.heading", { title: title ?? manifest.title ?? extensionId })}</h2>
      <p className="text-[12px] text-muted-foreground">
        {t("prefs.hint")}
      </p>

      {fields.length === 0 ? (
        <div className="empty">
          <div className="empty-title">{t("prefs.emptyTitle")}</div>
          <div className="empty-hint">{t("prefs.emptyHint")}</div>
        </div>
      ) : (
        <>
          {extensionFields.map(renderField)}
          {Array.from(commandGroups.entries()).map(([commandName, group]) => (
            <div key={commandName} data-command-name={commandName}>
              <h2>{t("prefs.commandHeading", { title: group.title })}</h2>
              {group.fields.map(renderField)}
            </div>
          ))}
        </>
      )}

      {displayedError ? (
        <p className="rounded-control border border-destructive/30 bg-destructive/10 px-3 py-2 text-[12px] text-destructive" role="alert">
          {displayedError}
        </p>
      ) : null}

      <div className="flex items-center gap-2 pt-1">
        <Button
          type="button"
          variant="default"
          size="sm"
          disabled={running || fields.length === 0}
          onClick={() => void handleSave()}
        >
          {t("plugins.savePrefs")}
        </Button>
        <Button
          type="button"
          variant="secondary"
          size="sm"
          disabled={running || fields.length === 0}
          onClick={handleReset}
        >
          {t("prefs.resetDefaults")}
        </Button>
        {onClose ? (
          <Button type="button" variant="ghost" size="sm" disabled={running} onClick={onClose}>
            {t("plugins.close")}
          </Button>
        ) : null}
      </div>
    </section>
  );
}
import { Button } from "./ui/button";
import { Switch } from "./ui/switch";
