//! Pending host calls, keyed by `callId`.
//!
//! A call belongs to the session that made it, and only that session may settle
//! it: `callId` is a single counter for the whole runtime, so a `hostResult`
//! without the session it came from would otherwise be able to answer the call
//! of an unrelated session.
import { AsyncLocalStorage } from "node:async_hooks";

const sessionStorage = new AsyncLocalStorage();
let currentSessionId = null;
let nextCallId = 1;
const pending = new Map();
const bySession = new Map();
const activeSessions = new Map();
let nextSessionToken = 1;

//! Stable, serialisable errors returned to plugins.
//!
//! The first `: ` separates the code from optional diagnostic detail, which is
//! the same shape the Rust host uses. Plugin authors can branch on `code`
//! without parsing a human sentence.
export class FlickdashError extends Error {
  constructor(code, detail, options) {
    const key = typeof code === "string" && code !== "" ? code : "error.plugin.unknown";
    super(detail ? `${key}: ${detail}` : key, options);
    this.name = "FlickdashError";
    this.code = key;
  }
}

function errorFromHost(value) {
  if (value instanceof FlickdashError) return value;
  const text = String(value ?? "error.plugin.host_call_failed");
  const index = text.indexOf(": ");
  return new FlickdashError(index > 0 ? text.slice(0, index) : text, index > 0 ? text.slice(index + 2) : "");
}

export function cancelledError() {
  return new FlickdashError("error.cancelled");
}

//! Starts a fresh execution generation for a session id.
//!
//! Session ids are supplied by the host, and a host may reuse one for a new
//! command after the previous one was stopped. The token distinguishes those
//! lifetimes: an asynchronous callback captured by the old command keeps its
//! old token and can never make a host call on behalf of the new one.
export function beginSession(sessionId) {
  const token = { sessionId: String(sessionId), generation: nextSessionToken++ };
  activeSessions.set(token.sessionId, token.generation);
  return token;
}

export function endSession(context) {
  const sessionId = typeof context === "string" ? context : context?.sessionId;
  if (!sessionId) return;
  const expected = typeof context === "string" ? undefined : context?.generation;
  if (expected === undefined || activeSessions.get(sessionId) === expected) {
    activeSessions.delete(sessionId);
  }
}

//! The rejection a stopped session gets for the calls it left open.
//!
//! Stopping is deliberate, so this is not a plugin error: the global rejection
//! handler must not report it, and it must not be attributed to whichever
//! session happens to be left.
export class SessionStoppedError extends Error {
  constructor(reason) {
    const code = "error.plugin.session_stopped";
    super(reason && reason !== code ? `${code}: ${reason}` : code);
    this.name = "SessionStoppedError";
    this.code = code;
  }
}

export function setCurrentSession(sessionId) {
  currentSessionId = sessionId;
}

export function runInSession(sessionId, callback) {
  const context = typeof sessionId === "object" && sessionId !== null
    ? sessionId
    : { sessionId, generation: activeSessions.get(sessionId) ?? 0 };
  return sessionStorage.run(context, callback);
}

export function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

function requestCancel(sessionId, callId) {
  try {
    send({ type: "cancelHostCall", sessionId, callId });
  } catch {
    // The host may already be gone while a session is being torn down.
  }
}

export function hostCall(api, method, args, options = {}) {
  return new Promise((resolve, reject) => {
    const context = sessionStorage.getStore();
    const sessionId = context?.sessionId ?? currentSessionId;
    if (!sessionId) {
      reject(new FlickdashError("error.plugin.no_session"));
      return;
    }
    if (context && activeSessions.get(sessionId) !== context.generation) {
      reject(new SessionStoppedError("error.plugin.session_stopped"));
      return;
    }
    if (context === undefined && !activeSessions.has(sessionId)) {
      reject(new SessionStoppedError("error.plugin.session_stopped"));
      return;
    }
    const signal = options?.signal;
    if (signal?.aborted) {
      reject(cancelledError());
      return;
    }
    const callId = nextCallId++;
    const entry = { resolve, reject, sessionId, cleanup: null };
    pending.set(callId, entry);
    const calls = bySession.get(sessionId) ?? new Set();
    bySession.set(sessionId, calls);
    calls.add(callId);
    if (signal && typeof signal.addEventListener === "function") {
      const onAbort = () => {
        if (!forget(callId)) return;
        requestCancel(sessionId, callId);
        reject(cancelledError());
      };
      signal.addEventListener("abort", onAbort, { once: true });
      entry.cleanup = () => signal.removeEventListener("abort", onAbort);
    }
    try {
      send({
        type: "hostCall",
        sessionId,
        callId,
        api,
        method,
        args: args ?? [],
      });
    } catch (error) {
      forget(callId);
      reject(error);
    }
  });
}

function forget(callId) {
  const entry = pending.get(callId);
  pending.delete(callId);
  if (!entry) return null;
  entry.cleanup?.();
  const calls = bySession.get(entry.sessionId);
  if (calls) {
    calls.delete(callId);
    if (calls.size === 0) bySession.delete(entry.sessionId);
  }
  return entry;
}

export function settle(callId, ok, value, error, sessionId) {
  const numericId = Number(callId);
  const existing = pending.get(numericId);
  if (!existing) return false;
  if (sessionId !== undefined && sessionId !== null && existing.sessionId !== String(sessionId)) {
    return false;
  }
  const entry = forget(numericId);
  if (!entry) return false;
  if (ok) {
    entry.resolve(value === undefined ? null : value);
  } else {
    entry.reject(errorFromHost(error));
  }
  return true;
}

/// Rejects the calls a single session left open.
///
/// Stopping one session must not break another one that is waiting for an
/// answer: with one shared table the rejection reached every session, which
/// reported a healthy plugin as failed.
export function rejectAll(sessionId, reason) {
  const calls = bySession.get(sessionId);
  if (!calls) return 0;
  const rejected = calls.size;
  bySession.delete(sessionId);
  for (const callId of calls) {
    const entry = pending.get(callId);
    pending.delete(callId);
    if (entry) requestCancel(sessionId, callId);
    entry?.cleanup?.();
    entry?.reject(new SessionStoppedError(reason || "error.plugin.session_stopped"));
  }
  return rejected;
}
