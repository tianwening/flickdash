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

//! The rejection a stopped session gets for the calls it left open.
//!
//! Stopping is deliberate, so this is not a plugin error: the global rejection
//! handler must not report it, and it must not be attributed to whichever
//! session happens to be left.
export class SessionStoppedError extends Error {
  constructor(reason) {
    super(reason);
    this.name = "SessionStoppedError";
  }
}

export function setCurrentSession(sessionId) {
  currentSessionId = sessionId;
}

export function runInSession(sessionId, callback) {
  return sessionStorage.run(sessionId, callback);
}

export function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

export function hostCall(api, method, args) {
  return new Promise((resolve, reject) => {
    const sessionId = sessionStorage.getStore() ?? currentSessionId;
    if (!sessionId) {
      reject(new Error(`${api}.${method} called outside a session`));
      return;
    }
    const callId = nextCallId++;
    pending.set(callId, { resolve, reject, sessionId });
    const calls = bySession.get(sessionId) ?? new Set();
    bySession.set(sessionId, calls);
    calls.add(callId);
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
    entry.reject(new Error(String(error ?? "host call failed")));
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
    entry?.reject(new SessionStoppedError(reason));
  }
  return rejected;
}
