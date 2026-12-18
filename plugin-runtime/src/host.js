let currentSessionId = null;
let nextCallId = 1;
const pending = new Map();

export function setCurrentSession(sessionId) {
  currentSessionId = sessionId;
}

export function send(message) {
  process.stdout.write(`${JSON.stringify(message)}\n`);
}

export function hostCall(api, method, args) {
  return new Promise((resolve, reject) => {
    if (!currentSessionId) {
      reject(new Error(`${api}.${method} called outside a session`));
      return;
    }
    const callId = nextCallId++;
    pending.set(callId, { resolve, reject });
    try {
      send({
        type: "hostCall",
        sessionId: currentSessionId,
        callId,
        api,
        method,
        args: args ?? [],
      });
    } catch (error) {
      pending.delete(callId);
      reject(error);
    }
  });
}

export function settle(callId, ok, value, error) {
  const entry = pending.get(Number(callId));
  if (!entry) return;
  pending.delete(Number(callId));
  if (ok) {
    entry.resolve(value === undefined ? null : value);
  } else {
    entry.reject(new Error(String(error ?? "host call failed")));
  }
}

export function rejectAll(reason) {
  for (const [, entry] of pending) {
    entry.reject(new Error(reason));
  }
  pending.clear();
}
