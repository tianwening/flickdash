import { useEffect, useMemo, useState } from "react";
import { t } from "../i18n/i18n";

import { errorMessage as localizeError } from "../i18n/i18n";
import { pluginPreferencesManifest } from "../ipc";
import { SettingsButton, SettingsSwitch } from "./settings/Controls";
import { EmptyState } from "./ui/EmptyState";
import type {
  PluginPreferenceCommandDefinition,
  PluginPreferenceDefinition,
  PluginPreferenceKind,
  PluginPreferencesManifest,
} from "../types";
export type PreferenceKind = PluginPreferenceKind;

export interface PreferenceOption {
  title: string;
  value: string;
}

export type ManifestPreference = PluginPreferenceDefinition;

export type ManifestCommandWithPreferences = PluginPreferenceCommandDefinition;

export type PluginPreferenceManifest = PluginPreferencesManifest;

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

/** How the manifest of an extension is read. */
export type PreferenceManifestLoader = (
  extensionId: string,
) => Promise<PluginPreferenceManifest>;

export interface PluginPreferencesFormProps {
  extensionId: string;
  title?: string;
  manifest: PluginPreferenceManifest | null;
  /** Why the manifest could not be read, if it could not be read. */
  manifestError?: string | null;
  /** Whether the manifest is still on its way. */
  loading?: boolean;
  initialValues?: Record<string, unknown> | null;
  busy?: boolean;
  error?: string | null;
  onSave: (extensionId: string, values: Record<string, unknown>) => Promise<void> | void;
  onReset?: (extensionId: string) => void;
  onClose?: () => void;
}

export interface PluginPreferencesProps
  extends Omit<PluginPreferencesFormProps, "manifest" | "manifestError" | "loading"> {
  /** The reader of the manifest; the IPC call by default. */
  loadManifest?: PreferenceManifestLoader;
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
    type: raw.type as PreferenceKind,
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
  manifest: PluginPreferenceManifest | null,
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
  nextManifest: PluginPreferenceManifest | null,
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

/**
 * Reads the manifest of one extension.
 *
 * The manifest comes from the backend over the IPC, so the panel never
 * has to be handed a manifest it cannot check.
 */
export async function loadPluginPreferencesManifest(
  extensionId: string,
  loader: PreferenceManifestLoader = pluginPreferencesManifest,
): Promise<PluginPreferenceManifest> {
  const loaded = await loader(extensionId);
  return loaded ?? { name: extensionId, preferences: [], commands: [] };
}

/**
 * The wording of a manifest that could not be read.
 *
 * The backend hands out a stable code, so the dictionary decides what the
 * user sees.
 */
export function describePreferenceManifestError(reason: unknown): string {
  return reason instanceof Error ? reason.message : localizeError(reason);
}

export function PluginPreferences(props: PluginPreferencesProps) {
  const {
    extensionId,
    title,
    initialValues = null,
    busy = false,
    error = null,
    loadManifest,
    onSave,
    onReset,
    onClose,
  } = props;

  const [manifest, setManifest] = useState<PluginPreferenceManifest | null>(null);
  const [manifestError, setManifestError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setManifestError(null);
    loadPluginPreferencesManifest(extensionId, loadManifest)
      .then((loaded) => {
        if (!active) return;
        setManifest(loaded);
        setLoading(false);
      })
      .catch((reason) => {
        if (!active) return;
        setManifestError(describePreferenceManifestError(reason));
        setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [extensionId, loadManifest]);

  return (
    <PluginPreferencesForm
      extensionId={extensionId}
      title={title}
      manifest={manifest}
      manifestError={manifestError}
      loading={loading}
      initialValues={initialValues}
      busy={busy}
      error={error}
      onSave={onSave}
      onReset={onReset}
      onClose={onClose}
    />
  );
}

export function PluginPreferencesForm(props: PluginPreferencesFormProps) {
  const {
    extensionId,
    title,
    manifest,
    manifestError = null,
    loading = false,
    initialValues = null,
    busy = false,
    error = null,
    onSave,
    onReset,
    onClose,
  } = props;

  const fields = useMemo(() => buildPreferenceFields(manifest), [manifest]);
  const [draft, setDraft] = useState<PreferenceDraftState>(() =>
    createPreferenceDraftState(extensionId, manifest, initialValues),
  );

  useEffect(() => {
    setDraft((current) => {
      if (current.extensionId !== extensionId) {
        return createPreferenceDraftState(extensionId, manifest, initialValues);
      }
      // The manifest of the same extension may arrive after the first
      // render: the fields it declares are added, the values the user
      // already typed stay.
      return {
        ...current,
        values: {
          ...initialPreferenceValues(fields, current.values),
          ...current.values,
        },
        errors: {},
      };
    });
  }, [extensionId, fields, manifest, initialValues]);

  const activeDraft = draft.extensionId === extensionId
    ? draft
    : createPreferenceDraftState(extensionId, manifest, initialValues);
  const running = busy === true || activeDraft.saving;
  const displayedError = error ?? manifestError ?? activeDraft.saveError;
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
    const fieldControlClass =
      "h-[30px] min-w-0 flex-1 rounded-[8px] border border-border bg-sunken px-2.5 text-[13px] " +
      "text-foreground caret-primary outline-none transition-shadow placeholder:text-faint-foreground " +
      "focus-visible:border-primary/60 focus-visible:ring-2 focus-visible:ring-primary/40 disabled:opacity-50";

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
              className={fieldControlClass}
            />
          ) : field.type === "checkbox" ? (
            <SettingsSwitch
              id={fieldId}
              checked={rawValue === true}
              ariaLabel={field.label}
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
              className={fieldControlClass}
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
              className={fieldControlClass}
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
              className={fieldControlClass}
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
      className="space-y-3 rounded-[10px] border border-border/80 bg-elevated p-3.5"
      data-extension-id={extensionId}
      aria-busy={running}
      aria-label={t("prefs.heading", { title: title ?? manifest?.title ?? extensionId })}
    >
      <h2 className="text-[13px] font-semibold text-foreground">
        {t("prefs.heading", { title: title ?? manifest?.title ?? extensionId })}
      </h2>
      <p className="text-[12px] text-muted-foreground">
        {t("prefs.hint")}
      </p>

      {fields.length === 0 && loading ? null : fields.length === 0 ? (
        <EmptyState
          artwork="plugins"
          title={t("prefs.emptyTitle")}
          hint={t("prefs.emptyHint")}
        />
      ) : (
        <>
          {extensionFields.map(renderField)}
          {Array.from(commandGroups.entries()).map(([commandName, group]) => (
            <div key={commandName} data-command-name={commandName}>
              <h2 className="mt-2 mb-1 text-[12px] font-semibold text-muted-foreground">
                {t("prefs.commandHeading", { title: group.title })}
              </h2>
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
        <SettingsButton
          type="button"
          variant="primary"
          disabled={running || fields.length === 0}
          onClick={() => void handleSave()}
        >
          {t("plugins.savePrefs")}
        </SettingsButton>
        <SettingsButton
          type="button"
          variant="default"
          disabled={running || fields.length === 0}
          onClick={handleReset}
        >
          {t("prefs.resetDefaults")}
        </SettingsButton>
        {onClose ? (
          <SettingsButton type="button" variant="ghost" disabled={running} onClick={onClose}>
            {t("plugins.close")}
          </SettingsButton>
        ) : null}
      </div>
    </section>
  );
}
