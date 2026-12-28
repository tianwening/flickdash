export type ToolErrorCode =
  | "error.json.empty"
  | "error.json.invalid"
  | "error.base64.empty"
  | "error.base64.invalid"
  | "error.url.invalid"
  | "error.timestamp.invalid"
  | "error.result.too_large";

export type ToolResult =
  | { ok: true; value: string }
  | { ok: false; code: ToolErrorCode; detail?: string };

export const MAX_RESULT_LENGTH = 512 * 1024;

function guardSize(value: string): ToolResult {
  if (value.length > MAX_RESULT_LENGTH) {
    return { ok: false, code: "error.result.too_large" };
  }
  return { ok: true, value };
}

export function formatJson(input: string, mode: "pretty" | "minify"): ToolResult {
  const text = input.trim();
  if (!text) return { ok: false, code: "error.json.empty" };
  try {
    const parsed: unknown = JSON.parse(text);
    const value = mode === "minify" ? JSON.stringify(parsed) : JSON.stringify(parsed, null, 2);
    if (typeof value !== "string") return { ok: false, code: "error.json.invalid" };
    return guardSize(value);
  } catch (error) {
    const detail = error instanceof Error ? error.message : undefined;
    return { ok: false, code: "error.json.invalid", detail };
  }
}

const BASE64_ALPHABET =
  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

export function encodeBase64(input: string): string {
  const bytes = new TextEncoder().encode(input);
  let output = "";
  for (let index = 0; index < bytes.length; index += 3) {
    const first = bytes[index];
    const second = bytes[index + 1];
    const third = bytes[index + 2];
    output += BASE64_ALPHABET[first >> 2];
    output += BASE64_ALPHABET[((first & 0x03) << 4) | ((second ?? 0) >> 4)];
    output += second === undefined ? "=" : BASE64_ALPHABET[((second & 0x0f) << 2) | ((third ?? 0) >> 6)];
    output += third === undefined ? "=" : BASE64_ALPHABET[third & 0x3f];
  }
  return output;
}

export function transformBase64(input: string, mode: "encode" | "decode"): ToolResult {
  if (!input.trim()) return { ok: false, code: "error.base64.empty" };
  if (mode === "encode") return guardSize(encodeBase64(input));
  return decodeBase64(input);
}

function decodeBase64(input: string): ToolResult {
  const compact = input.replace(/\s+/g, "");
  if (!compact) return { ok: false, code: "error.base64.empty" };
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(compact) || compact.length % 4 === 1) {
    return { ok: false, code: "error.base64.invalid", detail: "alphabet" };
  }
  if (compact.includes("=") && compact.length % 4 !== 0) {
    return { ok: false, code: "error.base64.invalid", detail: "padding" };
  }
  const padded = compact.padEnd(Math.ceil(compact.length / 4) * 4, "=");
  const bytes: number[] = [];
  for (let index = 0; index < padded.length; index += 4) {
    const a = BASE64_ALPHABET.indexOf(padded[index]);
    const b = BASE64_ALPHABET.indexOf(padded[index + 1]);
    const c = padded[index + 2] === "=" ? -1 : BASE64_ALPHABET.indexOf(padded[index + 2]);
    const d = padded[index + 3] === "=" ? -1 : BASE64_ALPHABET.indexOf(padded[index + 3]);
    if (a < 0 || b < 0 || c === -2 || d === -2) {
      return { ok: false, code: "error.base64.invalid", detail: "character" };
    }
    bytes.push((a << 2) | (b >> 4));
    if (c >= 0) bytes.push(((b & 0x0f) << 4) | (c >> 2));
    if (c >= 0 && d >= 0) bytes.push(((c & 0x03) << 6) | d);
  }
  try {
    const text = new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(bytes));
    return guardSize(text);
  } catch {
    return { ok: false, code: "error.base64.invalid", detail: "utf8" };
  }
}

export function transformUrl(input: string, mode: "encode" | "decode"): ToolResult {
  if (!input) return { ok: false, code: "error.url.invalid" };
  if (mode === "encode") {
    try {
      return guardSize(encodeURIComponent(input));
    } catch {
      return { ok: false, code: "error.url.invalid", detail: "surrogate" };
    }
  }
  try {
    return guardSize(decodeURIComponent(input));
  } catch {
    return { ok: false, code: "error.url.invalid", detail: "percent" };
  }
}

export type TimestampUnit = "auto" | "seconds" | "milliseconds";
export type TimestampZone = "local" | "utc";

export type TimestampResult =
  | {
      ok: true;
      iso: string;
      utc: string;
      local: string;
      unixSeconds: string;
      unixMilliseconds: string;
    }
  | { ok: false; code: "error.timestamp.invalid" };

function pad(value: number, length = 2): string {
  return String(value).padStart(length, "0");
}

function formatParts(date: Date, utc: boolean): string {
  const year = utc ? date.getUTCFullYear() : date.getFullYear();
  const month = utc ? date.getUTCMonth() : date.getMonth();
  const day = utc ? date.getUTCDate() : date.getDate();
  const hours = utc ? date.getUTCHours() : date.getHours();
  const minutes = utc ? date.getUTCMinutes() : date.getMinutes();
  const seconds = utc ? date.getUTCSeconds() : date.getSeconds();
  return `${pad(year, 4)}-${pad(month + 1)}-${pad(day)} ${pad(hours)}:${pad(minutes)}:${pad(seconds)}`;
}

function localOffset(date: Date): string {
  const minutes = -date.getTimezoneOffset();
  const sign = minutes >= 0 ? "+" : "-";
  const absolute = Math.abs(minutes);
  return `${sign}${pad(Math.floor(absolute / 60))}:${pad(absolute % 60)}`;
}

export function convertTimestamp(
  input: string,
  {
    unit = "auto",
    zone = "local",
    now = Date.now(),
  }: { unit?: TimestampUnit; zone?: TimestampZone; now?: number } = {},
): TimestampResult {
  const text = input.trim();
  let milliseconds: number;
  if (!text) {
    milliseconds = now;
  } else {
    if (!/^-?\d{1,16}$/.test(text)) return { ok: false, code: "error.timestamp.invalid" };
    const numeric = Number(text);
    if (!Number.isFinite(numeric)) return { ok: false, code: "error.timestamp.invalid" };
    const resolved =
      unit === "seconds"
        ? "seconds"
        : unit === "milliseconds"
          ? "milliseconds"
          : Math.abs(numeric) >= 100_000_000_000
            ? "milliseconds"
            : "seconds";
    milliseconds = resolved === "seconds" ? numeric * 1000 : numeric;
  }
  if (!Number.isFinite(milliseconds)) return { ok: false, code: "error.timestamp.invalid" };
  const date = new Date(milliseconds);
  if (Number.isNaN(date.getTime())) return { ok: false, code: "error.timestamp.invalid" };
  const utcText = `${formatParts(date, true)} UTC`;
  const localText = `${formatParts(date, false)} UTC${localOffset(date)}`;
  return {
    ok: true,
    iso: date.toISOString(),
    utc: utcText,
    local: zone === "utc" ? utcText : localText,
    unixSeconds: String(Math.floor(date.getTime() / 1000)),
    unixMilliseconds: String(date.getTime()),
  };
}

export function generateUuid(): string {
  const cryptoApi = globalThis.crypto;
  if (cryptoApi?.randomUUID) return cryptoApi.randomUUID();
  const bytes = new Uint8Array(16);
  cryptoApi.getRandomValues(bytes);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}
