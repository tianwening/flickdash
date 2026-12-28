import crypto from "node:crypto";

const PKCS8_PREFIX = Buffer.from("302e020100300506032b657004220420", "hex");
const SPKI_PREFIX_LENGTH = 12;

/**
 * Serialize a registry value the same way Rust's `serde_json::to_vec` does for
 * `serde_json::Value` (compact, object keys sorted by UTF-8 bytes).
 */
export function canonicalJsonText(value) {
  if (value === null) return "null";
  const kind = typeof value;
  if (kind === "string" || kind === "boolean") return JSON.stringify(value);
  if (kind === "number") {
    if (!Number.isSafeInteger(value)) {
      throw new Error("registry signing only supports safe integer numbers");
    }
    return JSON.stringify(value);
  }
  if (Array.isArray(value)) {
    return `[${value.map(canonicalJsonText).join(",")}]`;
  }
  if (kind === "object") {
    const keys = Object.keys(value)
      .filter((key) => value[key] !== undefined)
      .sort((left, right) => Buffer.compare(Buffer.from(left, "utf8"), Buffer.from(right, "utf8")));
    return `{${keys
      .map((key) => `${JSON.stringify(key)}:${canonicalJsonText(value[key])}`)
      .join(",")}}`;
  }
  throw new Error(`unsupported registry value type: ${kind}`);
}

/** Canonical bytes covered by the registry signature (signature field removed). */
export function registrySigningPayload(registry) {
  if (!registry || typeof registry !== "object" || Array.isArray(registry)) {
    throw new Error("registry must be a JSON object");
  }
  const { signature: _signature, ...rest } = registry;
  return Buffer.from(canonicalJsonText(rest), "utf8");
}

function privateKeyFromSeed(seedBase64) {
  const seed = Buffer.from(String(seedBase64 ?? "").trim(), "base64");
  if (seed.length !== 32) {
    throw new Error("registry private key must be a base64-encoded 32-byte Ed25519 seed");
  }
  return crypto.createPrivateKey({
    key: Buffer.concat([PKCS8_PREFIX, seed]),
    format: "der",
    type: "pkcs8",
  });
}

/** Derive the base64 32-byte public key from a base64 private seed. */
export function registryPublicKeyFromSeed(seedBase64) {
  const spki = crypto
    .createPublicKey(privateKeyFromSeed(seedBase64))
    .export({ format: "der", type: "spki" });
  return spki.subarray(SPKI_PREFIX_LENGTH).toString("base64");
}

/** Generate a fresh Ed25519 key pair for registry signing. */
export function generateRegistryKeyPair() {
  const privateKey = crypto.randomBytes(32).toString("base64");
  return { privateKey, publicKey: registryPublicKeyFromSeed(privateKey) };
}

/**
 * Return a copy of the registry with a detached top-level Ed25519 signature.
 * Matches `flickdash_core::store_registry::verify_registry_signature`.
 */
export function signRegistry(registry, { privateKey, keyId }) {
  if (typeof keyId !== "string" || keyId.trim() === "") {
    throw new Error("signing a registry requires a non-empty key id");
  }
  const signature = crypto.sign(null, registrySigningPayload(registry), privateKeyFromSeed(privateKey));
  return {
    ...registry,
    signature: {
      algorithm: "ed25519",
      keyId: keyId.trim(),
      value: signature.toString("base64"),
    },
  };
}
