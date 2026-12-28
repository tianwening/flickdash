import assert from "node:assert/strict";
import test from "node:test";
import { loadTsx } from "./tsxHarness.mjs";

const calls = [];
let response = null;
const favicon = loadTsx("./lib/favicon.ts", {
  "../ipc": {
    faviconFetch: async (host) => {
      calls.push(host);
      return response;
    },
  },
});

test("normalizeHost strips www and accepts only web addresses", () => {
  assert.equal(favicon.normalizeHost("https://www.example.com/a?b=1"), "example.com");
  assert.equal(favicon.normalizeHost("http://Sub.Example.co.uk/"), "sub.example.co.uk");
  assert.equal(favicon.normalizeHost("file:///tmp/index.html"), null);
  assert.equal(favicon.normalizeHost("not a url"), null);
  assert.equal(favicon.normalizeHost(""), null);
});

test("a missing favicon is cached until the negative entry expires", async () => {
  const realNow = Date.now;
  let now = 1_000_000;
  Date.now = () => now;
  try {
    response = null;
    assert.equal(await favicon.faviconDataUrl("missing.example"), null);
    assert.equal(await favicon.faviconDataUrl("missing.example"), null);
    assert.deepEqual(calls, ["missing.example"]);

    now += 5 * 60 * 1000 - 1;
    assert.equal(await favicon.faviconDataUrl("missing.example"), null);
    assert.equal(calls.length, 1);

    response = "data:image/png;base64,AAAA";
    now += 1;
    assert.equal(await favicon.faviconDataUrl("missing.example"), response);
    assert.equal(calls.length, 2);

    now += 10 * 60 * 1000;
    assert.equal(await favicon.faviconDataUrl("missing.example"), response);
    assert.equal(calls.length, 2);
  } finally {
    Date.now = realNow;
  }
});
