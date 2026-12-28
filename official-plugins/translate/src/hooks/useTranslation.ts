import { createElement, useEffect, useRef, useState } from "react";
import {
  Network,
  Secrets,
  getPreferenceValues,
  showToast,
  useNavigation,
} from "@flickdash/api";
import { TranslationResult } from "../components/TranslationResult";
import {
  SECRET_KEY,
  buildTranslateRequest,
  normalizeTarget,
  parseTranslateResponse,
  resolveApiKeyFromSubmission,
} from "../lib/deepl";
import { t, type MessageKey } from "../lib/i18n";

interface TranslationPreferences {
  plan?: string;
  defaultTarget?: string;
}

function errorKey(error: unknown): MessageKey {
  const code =
    error && typeof error === "object" && "code" in error
      ? String((error as { code?: unknown }).code)
      : "";
  if (code === "error.cancelled") return "error.translate.cancelled";
  return "error.translate.network";
}

export function useTranslation() {
  const { push } = useNavigation();
  const [preferences] = useState<TranslationPreferences>(() =>
    getPreferenceValues<TranslationPreferences>(),
  );
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | undefined>();
  const controllerRef = useRef<AbortController | null>(null);

  useEffect(() => () => controllerRef.current?.abort(), []);

  const cancel = () => {
    controllerRef.current?.abort();
  };

  const fail = (code: MessageKey) => {
    const message = t(code);
    setError(message);
    void showToast({ style: "error", title: message });
  };

  const translate = async (values: Record<string, unknown>) => {
    if (busy) return;
    const text = String(values.text ?? "");
    if (text.trim() === "") {
      fail("error.translate.empty");
      return;
    }
    setError(undefined);
    setBusy(true);
    const controller = new AbortController();
    controllerRef.current = controller;
    try {
      const stored = await Secrets.get(SECRET_KEY).catch(() => null);
      const { key, shouldSave } = resolveApiKeyFromSubmission(values.apiKey, stored);
      if (!key) {
        fail("error.translate.missingKey");
        return;
      }
      const request = buildTranslateRequest({
        text,
        source: values.source,
        target: normalizeTarget(values.target, normalizeTarget(preferences.defaultTarget)),
        apiKey: key,
        plan: preferences.plan,
      });
      let response;
      try {
        response = await Network.fetch(
          {
            url: request.url,
            method: "POST",
            headers: request.headers,
            body: request.body,
          },
          { signal: controller.signal },
        );
      } catch (networkError) {
        fail(errorKey(networkError));
        return;
      }
      const parsed = parseTranslateResponse(response.status, response.body);
      if (!parsed.ok) {
        fail(parsed.code as MessageKey);
        return;
      }
      if (shouldSave) {
        await Secrets.set(SECRET_KEY, key);
        void showToast({ style: "success", title: t("toast.savedKey") });
      }
      push(
        createElement(TranslationResult, {
          original: text,
          translated: parsed.text,
          detected: parsed.detectedSource,
        }),
      );
    } catch (unexpected) {
      fail(errorKey(unexpected));
    } finally {
      if (controllerRef.current === controller) {
        controllerRef.current = null;
        setBusy(false);
      }
    }
  };

  const forgetKey = async () => {
    await Secrets.delete(SECRET_KEY);
    setError(undefined);
    void showToast({ style: "success", title: t("toast.forgotKey") });
  };

  return {
    busy,
    error,
    setError,
    cancel,
    translate,
    forgetKey,
    preferences,
  };
}
