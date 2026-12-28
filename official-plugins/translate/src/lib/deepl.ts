export const SECRET_KEY = "deeplApiKey";

export const SOURCE_LANGUAGES = [
  { value: "", key: "lang.auto" },
  { value: "EN", key: "lang.en" },
  { value: "ZH", key: "lang.zh" },
  { value: "JA", key: "lang.ja" },
  { value: "DE", key: "lang.de" },
  { value: "FR", key: "lang.fr" },
  { value: "ES", key: "lang.es" },
] as const;

export const TARGET_LANGUAGES = [
  { value: "ZH-HANS", key: "lang.zhHans" },
  { value: "EN-US", key: "lang.en" },
  { value: "JA", key: "lang.ja" },
  { value: "DE", key: "lang.de" },
  { value: "FR", key: "lang.fr" },
  { value: "ES", key: "lang.es" },
] as const;

export interface TranslationRequest {
  url: string;
  headers: Record<string, string>;
  body: string;
}

export function endpointForPlan(plan: unknown): string {
  return plan === "pro"
    ? "https://api.deepl.com/v2/translate"
    : "https://api-free.deepl.com/v2/translate";
}

export function normalizeSource(language: unknown): string {
  const value = String(language ?? "").toUpperCase();
  return SOURCE_LANGUAGES.some((entry) => entry.value === value) ? value : "";
}

export function normalizeTarget(language: unknown, fallback = "ZH-HANS"): string {
  const value = String(language ?? "").toUpperCase();
  if (TARGET_LANGUAGES.some((entry) => entry.value === value)) return value;
  return TARGET_LANGUAGES.some((entry) => entry.value === fallback) ? fallback : "ZH-HANS";
}

export function buildTranslateRequest(
  input: {
    text: string;
    source?: unknown;
    target?: unknown;
    apiKey: string;
    plan?: unknown;
  },
): TranslationRequest {
  const params = new URLSearchParams();
  params.set("text", input.text);
  params.set("target_lang", normalizeTarget(input.target));
  const source = normalizeSource(input.source);
  if (source !== "") params.set("source_lang", source);
  return {
    url: endpointForPlan(input.plan),
    headers: {
      Authorization: `DeepL-Auth-Key ${input.apiKey}`,
      "Content-Type": "application/x-www-form-urlencoded",
    },
    body: params.toString(),
  };
}

export type TranslationResult =
  | { ok: true; text: string; detectedSource?: string }
  | { ok: false; code: string };

export function parseTranslateResponse(status: number, body: string): TranslationResult {
  if (status === 401 || status === 403) return { ok: false, code: "error.translate.auth" };
  if (status === 429) return { ok: false, code: "error.translate.quota" };
  if (status === 456) return { ok: false, code: "error.translate.quota" };
  if (status < 200 || status >= 300) return { ok: false, code: "error.translate.http" };
  let parsed: unknown;
  try {
    parsed = JSON.parse(body);
  } catch {
    return { ok: false, code: "error.translate.response" };
  }
  const translations = (parsed as { translations?: unknown } | null)?.translations;
  if (!Array.isArray(translations) || translations.length === 0) {
    return { ok: false, code: "error.translate.response" };
  }
  const first = translations[0] as { text?: unknown; detected_source_language?: unknown };
  if (typeof first?.text !== "string") return { ok: false, code: "error.translate.response" };
  return {
    ok: true,
    text: first.text,
    detectedSource:
      typeof first.detected_source_language === "string"
        ? first.detected_source_language
        : undefined,
  };
}

export function resolveApiKeyFromSubmission(
  submitted: unknown,
  stored: string | null,
): { key: string | null; shouldSave: boolean } {
  const candidate = typeof submitted === "string" ? submitted.trim() : "";
  if (candidate !== "") return { key: candidate, shouldSave: true };
  const saved = typeof stored === "string" && stored.trim() !== "" ? stored.trim() : null;
  return { key: saved, shouldSave: false };
}
