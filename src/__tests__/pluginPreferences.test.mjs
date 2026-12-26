import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";

import { loadTsx } from "./tsxHarness.mjs";

const source = readFileSync(
  new URL("../components/PluginPreferences.tsx", import.meta.url),
  "utf8",
);
const i18nMock = await import("../i18n/i18n.ts");
await i18nMock.loadLocale("zh-CN");

// The manifest is read over the IPC, so the bridge is replaced by a fake
// that records what the panel asked for.
const ipcCalls = [];
const ipcMock = {
  pluginPreferencesManifest: (id) => {
    ipcCalls.push(id);
    return Promise.resolve({
      name: id,
      preferences: [],
      commands: [],
    });
  },
};
const moduleExports = loadTsx("./components/PluginPreferences.tsx", {
  "../i18n/i18n": i18nMock,
  "../ipc": ipcMock,
});

const {
  PluginPreferences,
  PluginPreferencesForm,
  PASSWORD_PREFERENCE_NOTICE,
  buildPreferenceFields,
  initialPreferenceValues,
  sanitizePreferenceValues,
  validatePreferenceValues,
  createPreferenceDraftState,
  switchPreferenceExtension,
  updatePreferenceValue,
  resetPreferenceDraft,
  applySaveFailure,
  preparePreferencePayload,
  loadPluginPreferencesManifest,
  describePreferenceManifestError,
} = moduleExports;

const PASSWORD_TYPE = "password";

const sampleManifest = {
  name: "sample-ext",
  title: "Sample Extension",
  preferences: [
    {
      name: "endpoint",
      type: "textfield",
      label: "服务地址",
      required: true,
      placeholder: "https://example.invalid",
    },
    {
      name: "enabled",
      type: "checkbox",
      label: "启用缓存",
      default: true,
    },
    {
      name: "mode",
      type: "dropdown",
      label: "模式",
      default: "fast",
      data: [
        { title: "快速", value: "fast" },
        { title: "精确", value: "accurate" },
      ],
    },
    {
      name: "apiSecret",
      type: PASSWORD_TYPE,
      label: "访问密钥",
    },
    {
      name: "targetApp",
      type: "appPicker",
      label: "目标应用",
    },
  ],
  commands: [
    {
      name: "sync",
      title: "同步",
      preferences: [
        {
          name: "interval",
          type: "textfield",
          label: "间隔秒数",
          default: "60",
        },
      ],
    },
  ],
};

function renderForm(props) {
  return renderToStaticMarkup(
    createElement(PluginPreferencesForm, {
      extensionId: "sample-ext",
      manifest: sampleManifest,
      onSave: () => {},
      ...props,
    }),
  );
}

test("builds extension and command preference fields from manifest", () => {
  const fields = buildPreferenceFields(sampleManifest);
  assert.equal(fields.length, 6);
  assert.deepEqual(
    fields.map((field) => field.key),
    ["endpoint", "enabled", "mode", "apiSecret", "targetApp", "sync:interval"],
  );
  assert.equal(fields[0].scope, "extension");
  assert.equal(fields[0].required, true);
  assert.equal(fields[2].options.length, 2);
  assert.equal(fields[5].scope, "command");
  assert.equal(fields[5].commandName, "sync");
  assert.equal(fields[5].commandTitle, "同步");
  assert.deepEqual(buildPreferenceFields(null), []);
});

test("fills defaults and respects saved overrides without storing credential field", () => {
  const fields = buildPreferenceFields(sampleManifest);
  const defaults = initialPreferenceValues(fields);
  assert.equal(defaults.endpoint, "");
  assert.equal(defaults.enabled, true);
  assert.equal(defaults.mode, "fast");
  assert.equal(defaults["sync:interval"], "60");
  assert.equal(Object.prototype.hasOwnProperty.call(defaults, "apiSecret"), false);

  const overridden = initialPreferenceValues(fields, {
    endpoint: "https://saved.invalid",
    enabled: false,
    apiSecret: "should-never-load",
  });
  assert.equal(overridden.endpoint, "https://saved.invalid");
  assert.equal(overridden.enabled, false);
  assert.equal(overridden.mode, "fast");
  assert.equal(Object.prototype.hasOwnProperty.call(overridden, "apiSecret"), false);
});

test("validates required fields and field types", () => {
  const fields = buildPreferenceFields(sampleManifest);

  const missingRequired = validatePreferenceValues(fields, {
    endpoint: "   ",
    enabled: true,
    mode: "fast",
  });
  assert.equal(missingRequired.valid, false);
  assert.match(missingRequired.errors.endpoint, /必填/);

  const invalidTypes = validatePreferenceValues(fields, {
    endpoint: "https://ok.invalid",
    enabled: "yes",
    mode: "unknown",
    targetApp: 123,
  });
  assert.equal(invalidTypes.valid, false);
  assert.match(invalidTypes.errors.enabled, /布尔/);
  assert.match(invalidTypes.errors.mode, /选项无效/);
  assert.match(invalidTypes.errors.targetApp, /字符串或应用对象/);

  const validObjectApp = validatePreferenceValues(fields, {
    endpoint: "https://ok.invalid",
    enabled: false,
    mode: "accurate",
    targetApp: { name: "Notes", path: "/Applications/Notes.app" },
  });
  assert.equal(validObjectApp.valid, true);
  assert.deepEqual(validObjectApp.errors, {});
});

test("rejects plaintext credential storage in validation, updates, sanitization, and render", () => {
  const fields = buildPreferenceFields(sampleManifest);
  const rejected = validatePreferenceValues(fields, {
    endpoint: "https://ok.invalid",
    apiSecret: "fixture-value",
  });
  assert.equal(rejected.valid, false);
  assert.equal(rejected.errors.apiSecret, PASSWORD_PREFERENCE_NOTICE);

  const requiredCredentialFields = buildPreferenceFields({
    name: "cred-ext",
    preferences: [{ name: "token", type: PASSWORD_TYPE, required: true }],
  });
  assert.equal(validatePreferenceValues(requiredCredentialFields, {}).valid, false);

  const defaultedCredentialFields = buildPreferenceFields({
    name: "cred-default-ext",
    preferences: [{ name: "token", type: PASSWORD_TYPE, default: "fixture-default" }],
  });
  assert.equal(validatePreferenceValues(defaultedCredentialFields, {}).valid, false);

  const initial = createPreferenceDraftState("sample-ext", sampleManifest);
  const attempted = updatePreferenceValue(initial, fields, "apiSecret", "do-not-store");
  assert.equal(Object.prototype.hasOwnProperty.call(attempted.values, "apiSecret"), false);
  assert.equal(attempted.errors.apiSecret, PASSWORD_PREFERENCE_NOTICE);

  const sanitized = sanitizePreferenceValues(fields, {
    endpoint: "https://ok.invalid",
    enabled: true,
    apiSecret: "do-not-store",
    undeclared: "ignored",
  });
  assert.deepEqual(sanitized, { endpoint: "https://ok.invalid", enabled: true });

  const html = renderForm({
    initialValues: { endpoint: "https://ok.invalid", apiSecret: "never-render" },
  });
  assert.ok(html.includes(PASSWORD_PREFERENCE_NOTICE));
  assert.ok(!html.includes("never-render"));
  assert.match(html, new RegExp(`type="${PASSWORD_TYPE}"[^>]*disabled=""`));
  assert.ok(!/console\s*\./.test(source));
  assert.ok(!/localStorage|sessionStorage/.test(source));
});

test("isolates preference state when switching extensions", () => {
  const manifestTwo = {
    name: "ext-two",
    preferences: [{ name: "endpoint", type: "textfield", default: "https://two.invalid" }],
  };
  const fieldsOne = buildPreferenceFields(sampleManifest);
  const stateOne = applySaveFailure(
    updatePreferenceValue(
      createPreferenceDraftState("ext-one", sampleManifest),
      fieldsOne,
      "endpoint",
      "https://one.invalid",
    ),
    "网络错误",
  );
  assert.equal(stateOne.dirty, true);
  assert.equal(stateOne.saveError, "网络错误");

  const stateTwo = switchPreferenceExtension(stateOne, "ext-two", manifestTwo, null);
  assert.equal(stateTwo.extensionId, "ext-two");
  assert.equal(stateTwo.values.endpoint, "https://two.invalid");
  assert.equal(stateTwo.dirty, false);
  assert.equal(stateTwo.saveError, null);
  assert.deepEqual(stateTwo.errors, {});
});

test("preserves input on save failure and supports reset to defaults", () => {
  const fields = buildPreferenceFields(sampleManifest);
  let state = createPreferenceDraftState("sample-ext", sampleManifest);
  state = updatePreferenceValue(state, fields, "endpoint", "https://keep-me.invalid");
  state = applySaveFailure(state, "保存失败：磁盘只读");
  assert.equal(state.values.endpoint, "https://keep-me.invalid");
  assert.equal(state.dirty, true);
  assert.equal(state.saving, false);
  assert.equal(state.saveError, "保存失败：磁盘只读");

  const payload = preparePreferencePayload(fields, state.values);
  assert.equal(payload.ok, true);
  assert.equal(payload.payload.endpoint, "https://keep-me.invalid");

  const resetState = resetPreferenceDraft(state, fields);
  assert.equal(resetState.values.endpoint, "");
  assert.equal(resetState.values.enabled, true);
  assert.equal(resetState.saveError, null);
  assert.deepEqual(resetState.errors, {});

  const html = renderForm({ error: "保存失败：磁盘只读" });
  assert.ok(html.includes('role="alert"'));
  assert.ok(html.includes("保存失败：磁盘只读"));
});

test("renders empty state when manifest has no preferences", () => {
  const html = renderForm({
    extensionId: "empty-ext",
    manifest: { name: "empty-ext", preferences: [] },
  });
  assert.ok(html.includes("此扩展未声明偏好项"));
  assert.ok(html.includes('data-extension-id="empty-ext"'));
});

test("the manifest is read over the IPC instead of being handed in", async () => {
  ipcCalls.length = 0;
  const manifest = await loadPluginPreferencesManifest("sample-ext");
  assert.deepEqual(ipcCalls, ["sample-ext"]);
  assert.equal(manifest.name, "sample-ext");
  assert.deepEqual(manifest.preferences, []);
  assert.deepEqual(manifest.commands, []);

  const asked = [];
  const loaded = await loadPluginPreferencesManifest("other-ext", (id) => {
    asked.push(id);
    return Promise.resolve(sampleManifest);
  });
  assert.deepEqual(asked, ["other-ext"]);
  assert.equal(loaded.preferences.length, 5);
});

test("a manifest that cannot be read is reported through the dictionary", () => {
  assert.equal(
    describePreferenceManifestError("error.plugin.manifest_invalid"),
    i18nMock.errorMessage("error.plugin.manifest_invalid"),
  );
  assert.equal(
    describePreferenceManifestError("error.plugin.not_found"),
    i18nMock.errorMessage("error.plugin.not_found"),
  );
});

test("the panel asks the backend for the manifest of an extension", () => {
  const html = renderToStaticMarkup(
    createElement(PluginPreferences, {
      extensionId: "sample-ext",
      onSave: () => {},
    }),
  );
  assert.ok(html.includes('data-extension-id="sample-ext"'));
  // No manifest has arrived yet, so no field is drawn.
  assert.ok(!html.includes("服务地址"));
  assert.ok(!html.includes("此扩展未声明偏好项"));
});
