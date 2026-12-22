import assert from "node:assert/strict";
import test from "node:test";

import {
  AI,
  AbortError,
  Cache,
  CacheStore,
  InvalidCacheKeyError,
  createFormController,
  setToastSink,
  showFailureToast,
  useAI,
  useCachedPromise,
  useCachedState,
  useExec,
  useFetch,
  useForm,
} from "../src/utils.js";
import { React, flush, render } from "./helpers/react-renderer.mjs";

const { createElement: h } = React;

test("CacheStore stores, retrieves, validates keys, and removes entries", () => {
  const store = new CacheStore({ greeting: "hello" });
  assert.equal(store.get("greeting"), "hello");
  assert.equal(store.has("greeting"), true);
  assert.equal(store.get("missing"), undefined);
  assert.equal(store.has("missing"), false);

  store.set("greeting", "world");
  assert.equal(store.get("greeting"), "world");

  assert.equal(store.remove("greeting"), true);
  assert.equal(store.remove("greeting"), false);
  assert.equal(store.get("greeting"), undefined);

  assert.throws(() => store.get(""), InvalidCacheKeyError);
  assert.throws(() => store.set("a".repeat(513), "x"), InvalidCacheKeyError);
  assert.throws(() => store.set("big", "x".repeat(100_001)), RangeError);
});

test("CacheStore notifies key and global subscribers on set, remove, expiry, and clear", () => {
  const store = new CacheStore();
  const keyEvents = [];
  const allEvents = [];

  const unsubKey = store.subscribe("alpha", (value, key) => keyEvents.push({ key, value }));
  const unsubAll = store.subscribeAll((value, key) => allEvents.push({ key, value }));

  store.set("alpha", "one");
  store.set("beta", "two");
  store.remove("alpha");
  store.clear();

  unsubKey();
  unsubAll();
  store.set("alpha", "three");

  assert.deepEqual(keyEvents, [
    { key: "alpha", value: "one" },
    { key: "alpha", value: undefined },
  ]);
  assert.ok(allEvents.some((event) => event.key === "alpha" && event.value === "one"));
  assert.ok(allEvents.some((event) => event.key === "beta" && event.value === "two"));
  assert.ok(allEvents.some((event) => event.key === undefined && event.value === undefined));
});

test("CacheStore expires entries past their TTL and notifies subscribers", async () => {
  const store = new CacheStore();
  const events = [];
  store.subscribe("short", (value) => events.push(value));

  store.set("short", "temp", { expiration: { amount: 0.02, unit: "second" } });
  assert.equal(store.get("short"), "temp");

  await new Promise((resolve) => setTimeout(resolve, 40));
  assert.equal(store.get("short"), undefined);
  assert.equal(store.has("short"), false);
  assert.deepEqual(events, ["temp", undefined]);
});

test("useCachedState reads, updates, and stays in sync with Cache", async () => {
  Cache.clear();
  let api = null;

  function Probe() {
    const [value, setValue] = useCachedState("counter", "0");
    api = { value, setValue };
    return h("span", null, value);
  }

  const view = await render(h(Probe));
  assert.equal(view.text(), "0");

  api.setValue("42");
  await flush();
  assert.equal(view.text(), "42");
  assert.equal(Cache.get("counter"), "42");

  Cache.set("counter", "99");
  await flush();
  assert.equal(view.text(), "99");
  await view.unmount();
});

test("useCachedPromise caches resolved value and avoids duplicate calls on remount", async () => {
  Cache.clear();
  let calls = 0;
  const load = async () => {
    calls += 1;
    return `value-${calls}`;
  };

  function Probe() {
    const { data, error, isLoading } = useCachedPromise(load, [], { key: "dedupe-key" });
    return h("span", null, `${isLoading ? "loading" : "idle"}:${data ?? ""}:${error ? "err" : "ok"}`);
  }

  const first = await render(h(Probe));
  await flush();
  assert.equal(first.text(), "idle:value-1:ok");
  assert.equal(calls, 1);
  await first.unmount();

  const second = await render(h(Probe));
  await flush();
  assert.equal(second.text(), "idle:value-1:ok");
  assert.equal(calls, 1);
  await second.unmount();
});

test("useCachedPromise aborts in-flight request on unmount without caching stale result", async () => {
  Cache.clear();
  let aborted = false;
  let finish = null;

  const slow = ({ signal }) =>
    new Promise((resolve, reject) => {
      signal.addEventListener("abort", () => {
        aborted = true;
        reject(new AbortError("cancelled"));
      });
      finish = () => resolve("stale");
    });

  function Probe() {
    const { data } = useCachedPromise(slow, [], { key: "abort-key" });
    return h("span", null, data ?? "pending");
  }

  const view = await render(h(Probe));
  await view.unmount();
  finish?.();
  await flush();

  assert.equal(aborted, true);
  assert.equal(Cache.get("abort-key"), undefined);
});

test("useFetch refuses without a host fetcher and supports abort with injected fetcher", async () => {
  let state = null;

  function RefusedProbe() {
    state = useFetch("https://example.invalid/data");
    return h("span", null, state.error ? state.error.message : "ok");
  }

  const refused = await render(h(RefusedProbe));
  await flush();
  assert.match(refused.text(), /does not let a plugin open a connection/);
  await refused.unmount();

  let seenSignal = null;
  const fetcher = async (_url, { signal }) => {
    seenSignal = signal;
    return "payload";
  };

  function OkProbe() {
    state = useFetch("https://example.invalid/ok", { fetcher });
    return h("span", null, state.data ?? "empty");
  }

  const ok = await render(h(OkProbe));
  await flush();
  assert.equal(ok.text(), "payload");
  assert.ok(seenSignal instanceof AbortSignal);
  await ok.unmount();
});

test("createFormController and useForm track initial, set, validate, dirty, and reset", async () => {
  const ctrl = createFormController(
    { name: "Ada", role: "eng" },
    (values) => (values.name.trim() === "" ? { name: "Required" } : {}),
  );
  assert.deepEqual(ctrl.values(), { name: "Ada", role: "eng" });
  assert.equal(ctrl.isDirty(), false);
  assert.equal(ctrl.isValid(), true);

  ctrl.setValue("name", "");
  assert.equal(ctrl.isDirty(), true);
  assert.deepEqual(ctrl.validate(), { name: "Required" });
  assert.equal(ctrl.isValid(), false);
  assert.equal(ctrl.errorOf("name"), "Required");

  ctrl.reset();
  assert.deepEqual(ctrl.values(), { name: "Ada", role: "eng" });
  assert.equal(ctrl.isDirty(), false);
  assert.equal(ctrl.isValid(), true);

  let hook = null;
  function FormProbe() {
    hook = useForm({ title: "old" });
    return h("span", null, hook.values.title);
  }

  const view = await render(h(FormProbe));
  assert.equal(view.text(), "old");
  hook.setValue("title", "new");
  await flush();
  assert.equal(view.text(), "new");
  assert.equal(hook.isDirty(), true);
  hook.reset();
  await flush();
  assert.equal(view.text(), "old");
  assert.equal(hook.isDirty(), false);
  await view.unmount();
});

test("showFailureToast reports only error message without stack trace", async () => {
  const received = [];
  setToastSink(async (options) => received.push(options));

  const error = new Error("network down");
  await showFailureToast(error, { title: "Load failed" });

  assert.deepEqual(received, [
    {
      style: "error",
      title: "Load failed",
      message: "network down",
    },
  ]);

  setToastSink(null);
});

test("useAI and AI.useAI refuse without touching the network", async () => {
  let hook = null;

  function Probe() {
    hook = useAI("summarize this");
    return h("span", null, hook.error ? hook.error.message : "none");
  }

  const view = await render(h(Probe));
  assert.match(view.text(), /does not offer an AI model/);
  assert.equal(hook.data, undefined);
  await assert.rejects(() => hook.revalidate(), /does not offer an AI model/);
  assert.equal(AI.useAI, useAI);
  await view.unmount();
});

test("useExec rejects empty command id", async () => {
  let hook = null;

  function Probe() {
    hook = useExec("");
    return h("span", null, hook.error ? hook.error.message : "ready");
  }

  const view = await render(h(Probe));
  await assert.rejects(() => hook.execute(), /command id is required/);
  await flush();
  assert.match(view.text(), /command id is required/);
  await view.unmount();
});
