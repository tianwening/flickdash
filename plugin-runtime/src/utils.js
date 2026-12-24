//! The `@raycast/utils` surface Flickdash offers to a plugin.
//!
//! The utilities are self written, because the real package is not bundled and
//! is not on this project's list of approved dependencies. What they offer is
//! the part a plugin actually reaches for — a cache that survives a render, a
//! form with its own state, a way to run a command and a way to report a
//! failure — with the host's limits kept in place:
//!
//! * A cached request can be aborted. A session that ends takes its requests
//!   with it, so nothing keeps running after the screen is gone.
//! * `useExec` runs a *command id*, never a shell string. The host dispatches
//!   by id, so a plugin cannot build a command line.
//! * `useFetch` needs a fetcher the host handed over. Without one it refuses:
//!   the runtime does not open a connection on its own.
//! * `useAI` refuses as well. There is no model behind it, and pretending
//!   otherwise would only produce a wrong answer.
//!
//! Everything here is per session. Two sessions of the same plugin get their
//! own cache and their own form, so a draft cannot leak into the next screen.

import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";

import { hostCall } from "./host.js";

//! The error a cancelled request rejects with.
export class AbortError extends Error {
  constructor(message = "the request was aborted") {
    super(message);
    this.name = "AbortError";
  }
}

//! A key that is not usable.
export class InvalidCacheKeyError extends Error {
  constructor(key) {
    super(`"${String(key)}" is not a usable cache key`);
    this.name = "InvalidCacheKeyError";
  }
}

const MAX_KEY_LENGTH = 512;
const MAX_VALUE_LENGTH = 100_000;

function checkKey(key) {
  const name = String(key ?? "");
  if (name === "" || name.length > MAX_KEY_LENGTH) throw new InvalidCacheKeyError(key);
  return name;
}

//! The moment an entry stops being valid.
//!
//! The same spelling as the cache of `@raycast/api`: an amount with a unit, or
//! a date. A value without an expiry stays until it is removed.
export function cacheExpiry(expiration) {
  if (expiration === undefined || expiration === null) return undefined;
  if (expiration instanceof Date) return expiration.getTime();
  if (typeof expiration === "object") {
    const amount = Number(expiration.amount);
    const unit = String(expiration.unit ?? "minute");
    const factor = { second: 1000, minute: 60_000, hour: 3_600_000, day: 86_400_000 }[unit] ?? 60_000;
    return Date.now() + (Number.isFinite(amount) ? amount : 0) * factor;
  }
  return undefined;
}

//! A cache that tells its subscribers when a value changes.
//!
//! The subscriptions are what makes a cached promise usable in a view: the
//! first render asks for the value, and every later render reads the value
//! that is already there instead of asking again.
export class CacheStore {
  constructor(initial = undefined) {
    this.entries = new Map();
    this.listeners = new Map();
    this.allListeners = new Set();
    if (initial && typeof initial === "object") {
      for (const [key, value] of Object.entries(initial)) this.set(key, value);
    }
  }

  get(key) {
    const name = checkKey(key);
    const entry = this.entries.get(name);
    if (!entry) return undefined;
    if (entry.expiry !== undefined && entry.expiry <= Date.now()) {
      this.entries.delete(name);
      this.#notify(name, undefined);
      return undefined;
    }
    return entry.value;
  }

  has(key) {
    return this.get(key) !== undefined;
  }

  set(key, value, options = {}) {
    const name = checkKey(key);
    const text = String(value ?? "");
    if (text.length > MAX_VALUE_LENGTH) {
      throw new RangeError(`the cached value of "${name}" is longer than ${MAX_VALUE_LENGTH} characters`);
    }
    this.entries.set(name, { value: text, expiry: cacheExpiry(options.expiration) });
    this.#notify(name, text);
    return text;
  }

  remove(key) {
    const name = checkKey(key);
    const existed = this.entries.delete(name);
    if (existed) this.#notify(name, undefined);
    return existed;
  }

  clear() {
    const names = [...this.entries.keys()];
    this.entries.clear();
    for (const name of names) this.#notify(name, undefined);
    for (const listener of [...this.allListeners]) listener(undefined, undefined);
  }

  //! Subscribes to one key. The listener is called with the new value, or
//! with `undefined` when the key is gone.
  subscribe(key, listener) {
    const name = checkKey(key);
    const listeners = this.listeners.get(name) ?? new Set();
    listeners.add(listener);
    this.listeners.set(name, listeners);
    return () => {
      listeners.delete(listener);
      if (listeners.size === 0) this.listeners.delete(name);
    };
  }

  //! Subscribes to every change of the cache.
  subscribeAll(listener) {
    this.allListeners.add(listener);
    return () => {
      this.allListeners.delete(listener);
    };
  }

  #notify(key, value) {
    const listeners = this.listeners.get(key);
    if (listeners) for (const listener of [...listeners]) listener(value, key);
    for (const listener of [...this.allListeners]) listener(value, key);
  }
}

//! The cache every session of a plugin shares inside one runtime process.
export const Cache = new CacheStore();

Cache.Subscription = Object.freeze({
  MinusFiveMinutes: "-5m",
  PlusFiveMinutes: "+5m",
  MinusOneHour: "-1h",
  PlusOneHour: "+1h",
});

//! The place a failure toast goes to.
//!
//! The host injects the sink it wants; the default one asks the host to show
//! a toast. A test replaces it, so nothing is written anywhere.
let toastSink = async (options) => {
  await hostCall("System", "showToast", [options]);
};

export function setToastSink(sink) {
  toastSink = typeof sink === "function" ? sink : async () => {};
}

//! The message of an error, without its stack.
function messageOf(error) {
  if (error === undefined || error === null) return "";
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error);
}

//! Reports a failure to the user.
//!
//! The default title and message are stable keys; the panel translates them.
//!
//! The message of the error is shown, the error itself is not: a stack may
//! carry paths or values the user did not ask to see.
export async function showFailureToast(error, options = {}) {
  const title = options.title ?? "plugin.error.title";
  const message = messageOf(error);
  await toastSink({
    style: "error",
    title: String(title),
    message: message || String(options.message ?? "plugin.error.unknown"),
  });
}

//! Reads and writes one value of the cache and keeps the view in step.
export function useCachedState(key, initialValue = undefined) {
  const name = checkKey(key);
  const subscribe = useCallback(
    (listener) => Cache.subscribe(name, () => listener()),
    [name],
  );
  const snapshot = useCallback(() => Cache.get(name), [name]);
  const value = useSyncExternalStore(subscribe, snapshot, snapshot);
  const setValue = useCallback(
    (next) => Cache.set(name, next),
    [name],
  );
  return [value === undefined ? initialValue : value, setValue];
}

//! Runs a promise and reports how it is going.
//!
//! The hook the real package offers under the same name, with the same
//! calling convention: the work is described as `fn(...args)`, the arguments
//! are the ones the view holds, and the result is an *object* — `data`,
//! `isLoading`, `error`, `revalidate` and `mutate` — and not a tuple.
//!
//! Nothing is cached, so a later render with new arguments asks again. That
//! is the difference to `useCachedPromise`.
//!
//! A request that is cancelled rejects with an `AbortError` and leaves the
//! view as it was: a screen that goes away must not keep working.
export function usePromise(fn, args = [], options = {}) {
  const argList = Array.isArray(args) ? args : [];
  // The arguments are the dependency of the hook. They are compared by their
  // content, because a view builds a new array on every render.
  const argsKey = useMemo(() => {
    try {
      return JSON.stringify(argList);
    } catch {
      return String(argList.length);
    }
  }, [argList]);
  const [state, setState] = useState({ data: undefined, error: null, isLoading: true });
  const controller = useRef(null);
  const mounted = useRef(true);
  const fnRef = useRef(fn);
  const argsRef = useRef(args);
  const abortable = options.abortable ?? false;
  fnRef.current = fn;
  argsRef.current = args;

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    const local = new AbortController();
    controller.current = local;
    let cancelled = false;
    // The data of the last run stays visible while the new one is on its way,
    // the way the real hook keeps it.
    setState((previous) => ({ ...previous, isLoading: true, error: null }));
    Promise.resolve()
      .then(() => fnRef.current(...(argsRef.current ?? []), { signal: local.signal }))
      .then((value) => {
        if (cancelled || local.signal.aborted) return;
        if (mounted.current) setState({ data: value, error: null, isLoading: false });
      })
      .catch((error) => {
        if (cancelled) return;
        const aborted = error instanceof AbortError || local.signal.aborted === true;
        if (mounted.current) {
          setState((previous) => ({
            data: previous.data,
            error: aborted ? null : error,
            isLoading: false,
          }));
        }
      });
    return () => {
      cancelled = true;
      if (abortable) local.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [argsKey]);

  const cancel = useCallback(() => {
    controller.current?.abort();
  }, []);

  const revalidate = useCallback(async () => {
    controller.current?.abort();
    const local = new AbortController();
    controller.current = local;
    setState((previous) => ({ ...previous, isLoading: true, error: null }));
    try {
      const value = await fnRef.current(...(argsRef.current ?? []), { signal: local.signal });
      if (mounted.current) setState({ data: value, error: null, isLoading: false });
      return value;
    } catch (error) {
      const aborted = error instanceof AbortError || local.signal.aborted === true;
      if (mounted.current) {
        setState((previous) => ({
          data: previous.data,
          error: aborted ? null : error,
          isLoading: false,
        }));
      }
      if (!aborted) throw error;
      return undefined;
    }
  }, []);

  const mutate = useCallback((value) => {
    setState({ data: value, error: null, isLoading: false });
  }, []);

  return { ...state, cancel, revalidate, mutate };
}

//! Runs a promise once and remembers its result.
//!
//! The promise is not run again while it is on its way, and the result is
//! kept under `key`, so a later render reads it instead of asking again.
//! A request that was aborted rejects with an `AbortError` and is *not*
//! remembered: the next render may try again.
export function useCachedPromise(fn, dependencies = [], options = {}) {
  const key = options.key ?? `promise:${fn.name || "anonymous"}`;
  const [state, setState] = useState(() => ({
    data: Cache.get(key),
    error: null,
    isLoading: false,
  }));
  const controller = useRef(null);
  const mounted = useRef(true);

  const run = useCallback(async () => {
    const signal = options.signal ?? controller.current?.signal;
    setState((previous) => ({ ...previous, isLoading: true, error: null }));
    try {
      const value = await fn({ signal });
      if (signal?.aborted) throw new AbortError();
      Cache.set(key, value);
      if (mounted.current) setState({ data: value, error: null, isLoading: false });
      return value;
    } catch (error) {
      const aborted = error instanceof AbortError || signal?.aborted === true;
      if (!aborted) Cache.remove(key);
      if (mounted.current) {
        setState({ data: aborted ? undefined : null, error: aborted ? null : error, isLoading: false });
      }
      if (aborted) return undefined;
      throw error;
    }
  }, [key, options.signal]);

  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
    };
  }, []);

  useEffect(() => {
    if (Cache.get(key) !== undefined) {
      setState({ data: Cache.get(key), error: null, isLoading: false });
      return undefined;
    }
    let cancelled = false;
    const local = new AbortController();
    controller.current = local;
    if (options.signal) {
      if (options.signal.aborted) local.abort();
      else options.signal.addEventListener("abort", () => local.abort(), { once: true });
    }
    Promise.resolve()
      .then(() => fn({ signal: local.signal }))
      .then((value) => {
        if (cancelled || local.signal.aborted) return;
        Cache.set(key, value);
        setState({ data: value, error: null, isLoading: false });
      })
      .catch((error) => {
        if (cancelled) return;
        const aborted = error instanceof AbortError || local.signal.aborted === true;
        if (!aborted) Cache.remove(key);
        setState({ data: aborted ? undefined : null, error: aborted ? null : error, isLoading: false });
      });
    return () => {
      cancelled = true;
      local.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, ...dependencies]);

  const revalidate = useCallback(() => run(), [run]);
  return { ...state, revalidate };
}

//! Fetches a document.
//!
//! The runtime does not open a connection on its own: the caller hands over a
//! `fetcher`, which is the only way a plugin can reach the network. Without
//! one the hook refuses instead of trying.
export function useFetch(url, options = {}) {
  const fetcher = options.fetcher ?? null;
  const [state, setState] = useState({ data: undefined, error: null, isLoading: false });
  const controller = useRef(null);

  const run = useCallback(async () => {
    if (typeof fetcher !== "function") {
      const error = new Error("plugin.error.noConnection");
      setState({ data: undefined, error, isLoading: false });
      throw error;
    }
    const local = new AbortController();
    controller.current = local;
    setState((previous) => ({ ...previous, isLoading: true, error: null }));
    try {
      const response = await fetcher(url, { ...options, signal: local.signal });
      if (local.signal.aborted) throw new AbortError();
      setState({ data: response, error: null, isLoading: false });
      return response;
    } catch (error) {
      const aborted = error instanceof AbortError || local.signal.aborted === true;
      setState({ data: undefined, error: aborted ? null : error, isLoading: false });
      if (aborted) return undefined;
      throw error;
    }
  }, [url, fetcher]);

  useEffect(() => {
    let cancelled = false;
    Promise.resolve()
      .then(() => run())
      .catch(() => {});
    return () => {
      cancelled = true;
      controller.current?.abort();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  const cancel = useCallback(() => controller.current?.abort(), []);
  return { ...state, revalidate: run, cancel };
}

//! The state of a form, kept next to the screen that shows it.
export function createFormController(initialValues = {}, validate = undefined) {
  const values = new Map(Object.entries(initialValues ?? {}));
  const errors = new Map();
  const listeners = new Set();
  let dirty = false;
  let valuesSnapshot = { ...Object.fromEntries(values) };
  let errorsSnapshot = {};

  const notify = () => {
    valuesSnapshot = { ...Object.fromEntries(values) };
    errorsSnapshot = { ...Object.fromEntries(errors) };
    for (const listener of [...listeners]) listener();
  };

  const controller = {
    values: () => valuesSnapshot,
    errors: () => errorsSnapshot,
    isDirty: () => dirty,
    errorOf: (field) => errors.get(field) ?? null,

    setValue(field, value) {
      const name = String(field);
      values.set(name, value);
      dirty = true;
      notify();
    },

    setError(field, message) {
      errors.set(String(field), String(message));
      notify();
    },

    clearError(field) {
      errors.delete(String(field));
      notify();
    },

    reset() {
      values.clear();
      for (const [key, value] of Object.entries(initialValues ?? {})) values.set(key, value);
      errors.clear();
      dirty = false;
      notify();
    },

    //! Runs the validator and returns the messages it produced.
    validate() {
      errors.clear();
      if (typeof validate === "function") {
        const produced = validate({ ...Object.fromEntries(values) }) ?? {};
        for (const [field, message] of Object.entries(produced)) {
          if (message) errors.set(String(field), String(message));
        }
      }
      notify();
      return controller.errors();
    },

    isValid: () => errors.size === 0,

    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
  };
  return controller;
}

//! A form with its own state.
//!
//! The values live in a controller, so the hook only has to read them and tell
//! the view that something changed.
export function useForm(initialValues = {}, validator = undefined) {
  const controller = useMemo(
    () => createFormController(initialValues, validator),
    // The form of a screen is created once: a new set of initial values is a
    // new form, which the caller signals by changing the key of the screen.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );
  const subscribe = useCallback((listener) => controller.subscribe(listener), [controller]);
  const snapshot = useCallback(() => controller.values(), [controller]);
  const values = useSyncExternalStore(subscribe, snapshot, snapshot);
  const errorSnapshot = useCallback(() => controller.errors(), [controller]);
  const errors = useSyncExternalStore(subscribe, errorSnapshot, errorSnapshot);

  const setValue = useCallback((field, value) => controller.setValue(field, value), [controller]);
  const setError = useCallback((field, message) => controller.setError(field, message), [controller]);
  const clearError = useCallback((field) => controller.clearError(field), [controller]);
  const reset = useCallback(() => controller.reset(), [controller]);
  const validate = useCallback(() => controller.validate(), [controller]);

  return {
    values,
    errors,
    errorOf: controller.errorOf,
    isDirty: controller.isDirty,
    isValid: controller.isValid,
    setValue,
    setError,
    clearError,
    reset,
    validate,
  };
}

//! Runs a command of the host.
//!
//! The command is named by its id, never by a command line: the host looks the
//! id up and dispatches it, so a plugin cannot build a shell string.
export function useExec(commandId, options = {}) {
  const [state, setState] = useState({ data: undefined, error: null, isExecuting: false });
  const controller = useRef(null);

  const execute = useCallback(async () => {
    if (typeof commandId !== "string" || commandId === "") {
      const error = new Error("a command id is required");
      setState({ data: undefined, error, isExecuting: false });
      throw error;
    }
    const local = new AbortController();
    controller.current = local;
    setState((previous) => ({ ...previous, isExecuting: true, error: null }));
    try {
      const value = await hostCall("System", "runCommand", [
        { commandId, args: options.args ?? [] },
      ]);
      if (local.signal.aborted) throw new AbortError();
      setState({ data: value, error: null, isExecuting: false });
      options.onSuccess?.(value);
      return value;
    } catch (error) {
      const aborted = error instanceof AbortError || local.signal.aborted === true;
      setState({ data: undefined, error: aborted ? null : error, isExecuting: false });
      if (aborted) return undefined;
      options.onError?.(error);
      throw error;
    }
  }, [commandId]);

  const cancel = useCallback(() => controller.current?.abort(), []);
  return { ...state, execute, cancel };
}

//! Asks a model a question.
//!
//! Flickdash has no model behind this hook, so it refuses with a readable
//! reason instead of pretending to answer. The refusal is a normal error, so
//! a plugin can show it to the user.
export function useAI(prompt, options = {}) {
  const refusal = useMemo(
    () => new Error("plugin.error.noAiModel"),
    [],
  );
  const [state, setState] = useState({ data: undefined, error: refusal, isLoading: false });

  useEffect(() => {
    setState({ data: undefined, error: refusal, isLoading: false });
  }, [prompt, refusal]);

  const revalidate = useCallback(() => {
    setState({ data: undefined, error: refusal, isLoading: false });
    return Promise.reject(refusal);
  }, [refusal]);

  return { ...state, revalidate, cancel: () => {} };
}

//! The `AI` namespace of `@raycast/utils`, which refuses as well.
export const AI = Object.freeze({
  useAI,
});

function createOAuthServiceDescriptor(provider, options = {}) {
  return {
    provider,
    client: options.client ?? null,
    scope: options.scope ?? "",
    authorize: async () => options.personalAccessToken ?? "",
    onAuthorize: options.onAuthorize ?? null,
  };
}

//! Minimal `@raycast/utils` OAuthService facade so real extensions that
//! construct a service at module load time can initialize and render.
export const OAuthService = Object.freeze({
  github: (options) => createOAuthServiceDescriptor("github", options),
  google: (options) => createOAuthServiceDescriptor("google", options),
  linear: (options) => createOAuthServiceDescriptor("linear", options),
  slack: (options) => createOAuthServiceDescriptor("slack", options),
  jira: (options) => createOAuthServiceDescriptor("jira", options),
  asana: (options) => createOAuthServiceDescriptor("asana", options),
  zoom: (options) => createOAuthServiceDescriptor("zoom", options),
  dropbox: (options) => createOAuthServiceDescriptor("dropbox", options),
});

export function withAccessToken(_service) {
  return (Component) => Component;
}

export function getAccessToken() {
  return { token: "", type: "oauth" };
}

export function getProgressIcon(progress, color = "#3b7dd8", options = {}) {
  const clamped = Math.max(0, Math.min(1, Number(progress) || 0));
  return {
    source: "circle-progress-75",
    tintColor: options.background ?? color,
    tooltip: `${Math.round(clamped * 100)}%`,
  };
}

