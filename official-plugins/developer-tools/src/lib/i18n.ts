import { environment } from "@flickdash/api";
import en from "../locales/en-US.json";
import zh from "../locales/zh-CN.json";

export type MessageKey = keyof typeof en;

const catalogs: Record<string, Record<MessageKey, string>> = {
  en,
  zh,
};

export function currentLanguage(): "en" | "zh" {
  return String(environment.locale ?? "").toLowerCase().startsWith("zh") ? "zh" : "en";
}

export function t(key: MessageKey, values: Record<string, string | number> = {}): string {
  const catalog = catalogs[currentLanguage()] ?? en;
  let text = catalog[key] ?? en[key] ?? key;
  for (const [name, value] of Object.entries(values)) {
    text = text.split(`{${name}}`).join(String(value));
  }
  return text;
}
