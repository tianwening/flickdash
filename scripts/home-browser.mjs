// Run against an isolated production build. PLAYWRIGHT_MODULE may point to an
// existing Playwright installation outside the project. No native calls.
// node scripts/home-browser.mjs <build-dir> check|quicklink|quicklink-before|link-filter|clipboard|file-types|file-large|file-scroll|desktop|errors|emoji|emoji-before|emoji-loading|emoji-scroll|scrollbar|before|after|pipeline|wake|wake-before|memory
// pipeline reads JSON from the release home_bench example over stdio.
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { preview } from "vite";
import { readFileSync, readdirSync } from "node:fs";
import { gzipSync } from "node:zlib";
import assert from "node:assert/strict";
const { chromium } = await import(process.env.PLAYWRIGHT_MODULE || "playwright");
const [dir, mode = "check"] = process.argv.slice(2);
const rust =
  mode === "pipeline"
    ? spawn(process.env.HOME_BENCH_BIN || "src-tauri/target/release/examples/home_bench", [
        "--pipe",
      ])
    : null;
const replies = rust && createInterface({ input: rust.stdout })[Symbol.asyncIterator]();
let raw = 0,
  gzip = 0;
for (const name of readdirSync(dir + "/assets").filter((x) => x.endsWith(".js"))) {
  const data = readFileSync(dir + "/assets/" + name);
  raw += data.length;
  gzip += gzipSync(data).length;
}
console.log({ raw, gzip });
const browser = await chromium.launch({
  executablePath: process.env.CHROME_BIN,
  args: ["--enable-precise-memory-info", "--js-flags=--expose-gc"],
});
const server = await preview({
  build: { outDir: dir },
  preview: { host: "127.0.0.1", port: 0 },
  logLevel: "error",
});
const url = server.resolvedUrls.local[0];
console.log(browser.version());
async function fixture(n, dark = false, platform = "macos", holdCatalog) {
  const page = await browser.newPage({
    viewport: { width: 720, height: 500 },
    colorScheme: dark ? "dark" : "light",
  });
  if (holdCatalog) {
    await page.route("**/assets/emojis-*.js", async (route) => {
      await holdCatalog;
      await route.continue();
    });
  }
  page.on("pageerror", (e) => console.error(e));
  page.on("console", (m) => {
    if (m.type() === "error") console.error(m.text().slice(0, 300));
  });
  if (rust)
    await page.exposeFunction("queryFixture", async (wide) => {
      rust.stdin.write(n + " " + (wide ? "wide" : "empty") + "\n");
      const reply = await replies.next();
      assert(!reply.done);
      return reply.value;
    });
  await page.addInitScript(
    ({ n, legacy, platform }) => {
      localStorage.setItem("flickdash.onboardingCompleted", "1");
      const callbacks = new Map(),
        listeners = new Map();
      let next = 0;
      window.emit = (event, payload) =>
        listeners.get(event)?.forEach((id) => callbacks.get(id)?.({ event, payload }));
      window.ready = [];
      window.icons = 0;
      window.calls = [];
      window.favs = [];
      window.items = Array.from({ length: n }, (_, i) => {
        const k = (i * 7919 + 42) % n;
        return {
          id: "app:fixture." + k,
          kind: "app",
          title: (k % 10 ? "" : "设计") + "Tool " + String(k).padStart(5, "0"),
          subtitle: null,
          positions: [],
          ...(legacy ? { favorite: false, suggested: false, useCount: 0 } : {}),
        };
      }).sort((a, b) => (a.title < b.title ? -1 : 1));
      window.favs = items.slice(0, 80).map((x) => x.id);
      window.wire = JSON.stringify(items);
      window.decode = [];
      window.fetchRows = async ({ query }) => {
        const payload = window.queryFixture ? await window.queryFixture(Boolean(query)) : wire;
        const start = performance.now(),
          rows = JSON.parse(payload);
        decode.push(performance.now() - start);
        if (rows.length) rows[0].title += query;
        return rows;
      };
      window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} };
      window.__TAURI_INTERNALS__ = {
        transformCallback(fn) {
          callbacks.set(++next, fn);
          return next;
        },
        unregisterCallback(id) {
          callbacks.delete(id);
        },
        async invoke(cmd, args = {}) {
          switch (cmd) {
            case "plugin:event|listen":
              listeners.set(args.event, [...(listeners.get(args.event) || []), args.handler]);
              return args.handler;
            case "settings_get":
              return null;
            case "shown_generation":
              return 1;
            case "report_ready":
              ready.push({ generation: args.generation, ok: args.ready, at: performance.now() });
              return null;
            case "diagnostics":
              return { platform };
            case "panel_material":
            case "panel_material_apply":
              return { effective: "solid" };
            case "tools_status":
              return { memory: true, files: window.fileCount || 0, layouts: [] };
            case "favorites_list":
              return favs;
            case "search":
              return fetchRows(args);
            case "file_search":
            {
              const raw = window.searchFilesFixture
                ? window.searchFilesFixture(args)
                : window.files || [];
              const wrapPage = (value) => {
                if (!Array.isArray(value)) return value;
                if (args?.home === "preview") {
                  return {
                    rows: value.slice(0, 8),
                    total: null,
                    nextCursor: null,
                    revision: 1,
                    stale: false,
                  };
                }
                const offset =
                  typeof args?.cursor === "string" && args.cursor.startsWith("v1.1.")
                    ? Number(args.cursor.slice(5)) || 0
                    : 0;
                const limit = Math.max(1, Math.min(200, Number(args?.limit) || 100));
                const end = Math.min(value.length, offset + limit);
                return {
                  rows: value.slice(offset, end),
                  total: value.length,
                  nextCursor: end < value.length ? `v1.1.${end}` : null,
                  revision: 1,
                  stale: false,
                };
              };
              if (raw && typeof raw.then === "function") return raw.then(wrapPage);
              return wrapPage(raw);
            }
            case "file_preview_image":
              return window.previewFileFixture?.(args.path) ?? null;
            case "file_preview_text":
              return window.previewTextFixture?.(args.path) ?? null;
            case "file_preview_document":
              return window.previewDocumentFixture?.(args.path) ?? null;
            case "command_icon":
              window.icons++;
              return "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='24' height='24'/%3E";
            case "command_details":
            case "favicon_fetch":
              return null;
            case "clip_history":
              if (window.clipboardFixture) return window.clipboardFixture;
              return ["Clipboard fixture", "https://clipboard.example.test/clip"].map((text, i) => ({
                id: i === 0 ? "text-fixture" : "link-fixture",
                kind: "text",
                text,
                content_hash: String(i),
                byte_size: text.length,
                created_at: 1000,
                last_used: 1000,
                pinned: false,
              }));
            case "clip_image_preview":
              return window.clipboardPreview?.(args.id) ?? null;
            case "bookmark_open":
            case "clip_write":
            case "clip_write_and_paste":
            case "clip_restore_and_paste":
            case "link_add":
              calls.push({ cmd, args });
              return null;
            case "activate": {
              calls.push({ cmd, args });
              if (window.activationError) throw window.activationError;
              const pages = {
                "builtin:search-windows": "launcher://search-windows",
                "builtin:workspaces": "launcher://workspaces",
                "builtin:file-contents": "launcher://file-contents",
                "builtin:screenshots": "launcher://screenshots",
              };
              const page = pages[args.commandId];
              if (page) window.emit(page, {});
              return { hidden: false, kind: "app" };
            }
            case "window_search":
              return [
                {
                  id: "win-1", title: "Design doc", appName: "Preview", minimized: false,
                  screenId: 1, screenIndex: 1, screenPrimary: true,
                },
                {
                  id: "win-2", title: "Invoice 42", appName: "Preview", minimized: true,
                  screenId: 2, screenIndex: 2, screenPrimary: false,
                },
                {
                  id: "win-3", title: "Terminal", appName: "Terminal", minimized: false,
                  screenId: 2, screenIndex: 2, screenPrimary: false,
                },
              ];
            case "workspace_list":
              return [{ id: "ws-1", name: "Work", windowCount: 3 }];
            case "workspace_save":
              calls.push({ cmd, args });
              return { id: "ws-2", name: args.name, windowCount: 2 };
            case "workspace_restore":
              calls.push({ cmd, args });
              return { applied: 2, missing: 1, failed: 0, matched: 2 };
            case "workspace_remove":
              calls.push({ cmd, args });
              return null;
            case "file_content_search":
              window.fileContentQueries?.push(args.query);
              await window.fileContentGate;
              return [{
                path: "/docs/report.pdf", name: "report.pdf", isDir: false,
                subtitle: "/docs", size: 10, modified: null, depth: 0,
              }];
            case "packages_snapshot":
              await window.packagesGate;
              return { providers: [], rows: [], cleanupBytes: 0, selection: "auto" };
            case "screenshots_search":
              return {
                rows: [{ name: "shot.png", path: "/shots/shot.png", modified: 1, size: 20, matchText: "invoice 42" }],
                ocrAvailable: true,
                indexing: false,
              };
            case "window_activate":
            case "window_minimize":
              calls.push({ cmd, args });
              return null;
            case "file_open":
            case "file_reveal":
            case "favorites_reorder":
              calls.push({ cmd, args });
              return cmd === "favorites_reorder" ? args.ids : { hidden: false, kind: "app" };
            default:
              return [];
          }
        },
      };
    },
    { n, legacy: mode === "before" || mode === "wake-before", platform },
  );
  await page.goto(url);
  await page.waitForSelector(n ? ".body [data-index]" : ".body .empty", { timeout: 5000 }).catch(async (e) => {
    console.error((await page.locator("body").innerText()).slice(0, 300));
    throw e;
  });
  await page.waitForTimeout(400);
  if (["check", "quicklink", "quicklink-before", "link-filter", "clipboard", "scrollbar"].includes(mode) || mode.startsWith("emoji"))
    assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), dark ? "dark" : "light");
  return page;
}
async function checkScrollbarDrag(page) {
  const body = page.locator(".mode-emoji .body");
  const rail = page.locator(".fd-sb");
  const thumb = rail.locator(".fd-sb-thumb");
  const input = page.locator("input").first();
  const width = () => thumb.evaluate((el) => el.getBoundingClientRect().width);
  const waitForWidth = (px) => page.waitForFunction((expected) =>
    document.querySelector(".fd-sb-thumb").getBoundingClientRect().width === expected, px,
  );
  await page.evaluate(() => emit("launcher://emoji", {}));
  await body.locator('[role="option"]').first().waitFor();
  await input.focus();
  assert.equal(await rail.evaluate((el) => getComputedStyle(el).pointerEvents), "none");
  const viewport = await body.boundingBox();
  await page.mouse.move(viewport.x + 100, viewport.y + 100);
  await page.mouse.wheel(0, 500);
  await page.locator('.fd-sb[data-visible="true"]').waitFor();
  assert.equal(await width(), 3.5);

  const grip = await thumb.boundingBox();
  const x = grip.x + grip.width / 2;
  const y = grip.y + grip.height / 2;
  await page.mouse.move(x, y);
  assert.equal(await width(), 10);
  await page.mouse.down();
  assert.equal(await width(), 10);
  await page.mouse.up();
  assert.equal(await width(), 10);

  await page.mouse.down();
  const track = await rail.boundingBox();
  assert.equal(await width(), 10);
  assert.equal(track.width, 12);
  assert.ok(Math.abs(viewport.x + viewport.width - track.x - 14) < 0.1);
  await page.mouse.move(x - 25, track.y + track.height + 25, { steps: 8 });
  await page.waitForFunction(() => {
    const el = document.querySelector(".mode-emoji .body");
    return el.scrollHeight - el.clientHeight - el.scrollTop <= 1;
  });
  await body.getByRole("option").filter({ hasText: /^⅛$/ }).waitFor();
  assert.equal(await width(), 10);
  await page.mouse.up();
  await waitForWidth(3.5);
  await page.waitForFunction(() =>
    getComputedStyle(document.querySelector(".fd-sb")).pointerEvents === "none",
  );
  assert.equal(await input.evaluate((el) => document.activeElement === el), true);
}
async function checkEmoji(page, mod) {
  page.setDefaultTimeout(5000);
  const input = page.locator("input").first();
  const grid = page.locator('.mode-emoji .body [role="listbox"]:not(#home-results)');
  const options = grid.getByRole("option");
  const filter = page.locator('.mode-emoji button[aria-haspopup="listbox"]');
  const filterSearch = page.getByPlaceholder(/Search categories…|筛选分类…/);
  const actions = page.getByRole("dialog");
  const open = () => page.evaluate(() => new Promise((resolve, reject) => {
    const start = performance.now();
    const observer = new MutationObserver(() => {
      const option = document.querySelector('.mode-emoji .body button[role="option"][data-index]');
      if (!option?.getClientRects().length) return;
      observer.disconnect();
      clearTimeout(timeout);
      requestAnimationFrame(() => requestAnimationFrame(() =>
        resolve(Math.round(performance.now() - start)),
      ));
    });
    const timeout = setTimeout(() => {
      observer.disconnect();
      reject(new Error("Emoji grid did not mount"));
    }, 5000);
    observer.observe(document.body, { childList: true, subtree: true, attributes: true });
    emit("launcher://emoji", {});
  }));
  const firstMs = await open();
  await options.first().waitFor();
  assert.equal(await filter.locator("kbd").count(), 0);
  assert.equal(await filter.getAttribute("aria-keyshortcuts"), `${mod}+P`);
  const allGlyph = await filter.locator('svg[aria-hidden="true"][viewBox="0 0 16 16"]').innerHTML();
  assert.ok(allGlyph.length > 0);
  const initialOptions = await options.count();
  assert.ok(initialOptions > 0);
  const geometry = await grid.evaluate((el) => {
    const cells = [...el.querySelectorAll('[role="option"]')];
    const bounds = cells[0].getBoundingClientRect();
    return {
      cellHeight: bounds.height,
      fontSize: getComputedStyle(cells[0].querySelector("span")).fontSize,
      columns: cells.filter((cell) => cell.getBoundingClientRect().top === bounds.top).length,
      nextRow: cells[8].getBoundingClientRect().top - bounds.top,
    };
  });
  assert.deepEqual(geometry, { cellHeight: 76, fontSize: "36px", columns: 8, nextRow: 84 });
  await page.getByRole("button", { name: /← (Back|返回)/ }).click();
  await page.locator(".mode-root").waitFor();
  const reopenMs = await open();
  console.log({ firstMs, reopenMs, initialOptions });
  for (let i = 0; i < 7; i++) await input.press("ArrowDown");
  const active = grid.locator('[aria-selected="true"]');
  await page.waitForFunction(() =>
    Number(document.querySelector('.mode-emoji .body [aria-selected="true"]')?.dataset.index) >= 50,
  );
  assert.ok(await grid.evaluate((el) => el.closest(".body").scrollTop > 0));
  assert.ok(await active.evaluate((el) => {
    const viewport = el.closest(".body").getBoundingClientRect();
    const cell = el.getBoundingClientRect();
    return cell.top >= viewport.top && cell.bottom <= viewport.bottom - 55;
  }));
  const selection = await active.getAttribute("data-index");
  await filter.click();
  await filterSearch.waitFor();
  await page.keyboard.press(`${mod}+p`);
  await filterSearch.waitFor({ state: "detached" });
  await page.waitForFunction(() => document.activeElement === document.querySelector("input"));
  await filter.click();
  await filterSearch.waitFor();
  await page.keyboard.press(`${mod}+k`);
  await filterSearch.waitFor({ state: "detached" });
  await actions.waitFor();
  await page.keyboard.press(`${mod}+p`);
  await actions.waitFor({ state: "detached" });
  await filterSearch.waitFor();
  await page.keyboard.press("Escape");
  await filterSearch.waitFor({ state: "detached" });
  await page.waitForFunction(() => document.activeElement === document.querySelector("input"));
  assert.equal(await active.getAttribute("data-index"), selection);
  await input.press(`${mod}+p`);
  const animalFilter = page.getByRole("option", { name: /^(Animals & Nature|动物与自然)$/ });
  const filterName = (await animalFilter.textContent()).trim();
  await filterSearch.fill(filterName);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() =>
    document.querySelector('.mode-emoji .body [aria-selected="true"]')?.dataset.index === "0",
  );
  const target = await active.textContent();
  const animalGlyph = await filter.locator('svg[aria-hidden="true"][viewBox="0 0 16 16"]').innerHTML();
  assert.ok(animalGlyph.length > 0 && animalGlyph !== allGlyph);
  assert.equal(await active.getAttribute("data-index"), "0");
  const paste = /^(Paste|粘贴)(\s|$)/;
  for (const run of [
    () => input.press("Enter"),
    () => active.click(),
    () => page.getByRole("button", { name: paste }).click(),
    async () => {
      await input.press(`${mod}+k`);
      await page.getByRole("dialog").getByRole("option", { name: paste }).first().waitFor();
      await page.keyboard.press("Enter");
    },
  ]) {
    await page.evaluate(() => { calls.length = 0; });
    await run();
    assert.deepEqual(await page.evaluate(() => calls), [
      { cmd: "clip_write_and_paste", args: { text: target } },
    ]);
  }
  await input.press("Escape");
  await page.locator(".mode-root").waitFor();
  await open();
  const scroller = page.locator(".mode-emoji .body");
  const viewport = await scroller.boundingBox();
  await page.mouse.move(viewport.x + viewport.width - 1, viewport.y + viewport.height / 2);
  await page.mouse.wheel(0, await scroller.evaluate((el) => el.scrollHeight));
  await options.filter({ hasText: /^⅛$/ }).waitFor();
  const endOptions = await options.count();
  assert.ok(Math.max(initialOptions, endOptions) < 420);
  console.log({ endOptions });
}
async function checkEmojiLoading() {
  const { promise, resolve } = Promise.withResolvers();
  const page = await fixture(50, false, "macos", promise);
  try {
    const enter = () => page.evaluate(() => emit("launcher://emoji", {}));
    await enter();
    const dots = page.locator('.mode-emoji .body [role="status"] [aria-hidden="true"] > span');
    await dots.last().waitFor();
    assert.equal(await dots.count(), 3);
    assert.match(await page.locator('.mode-emoji .body [role="status"] > .sr-only').textContent(), /正在加载…|Loading…/);
    const { width, duration, peaks } = await dots.evaluateAll((nodes) => {
      const styles = nodes.map((node) => getComputedStyle(node));
      const animations = nodes.map((node) => node.getAnimations()[0]);
      animations.forEach((animation) => animation.pause());
      const peaks = [320, 540, 760].map((time) => {
        animations.forEach((animation) => { animation.currentTime = time; });
        const offsets = styles.map((style) => new DOMMatrixReadOnly(style.transform).m42);
        return offsets.indexOf(Math.min(...offsets));
      });
      return { width: styles[0].width, duration: styles[0].animationDuration, peaks };
    });
    assert.deepEqual({ width, duration, peaks }, { width: "10px", duration: "1.6s", peaks: [0, 1, 2] });
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.waitForFunction(() =>
      [...document.querySelectorAll('.mode-emoji .body [role="status"] [aria-hidden="true"] > span')]
        .every((dot) => getComputedStyle(dot).animationName === "none"),
    );
    await page.locator("input").first().press("Backspace");
    await page.locator(".mode-root").waitFor();
    const loaded = page.waitForResponse((response) => /\/emojis-.*\.js$/.test(response.url()));
    resolve();
    await loaded;
    await enter();
    await page.locator('.mode-emoji .body [role="option"]').first().waitFor();
    await dots.first().waitFor({ state: "detached" });
  } finally {
    resolve();
    await page.close();
  }
}
async function measureEmojiScroll(page) {
  await page.evaluate(() => emit("launcher://emoji", {}));
  await page.locator('.mode-emoji .body button[role="option"][data-index]').first().waitFor();
  const result = await page.evaluate(async () => {
    const scroller = document.querySelector(".mode-emoji .body");
    const selector = 'button[role="option"][data-index]';
    const paint = () => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const memory = () => {
      window.gc();
      return {
        nodes: document.querySelectorAll("*").length,
        heapKiB: Math.round(performance.memory.usedJSHeapSize / 1024),
      };
    };
    const limit = scroller.scrollHeight - scroller.clientHeight;
    const initial = memory();
    for (let i = 0; i < 10; i++) {
      scroller.scrollTop = limit;
      await paint();
      scroller.scrollTop = 0;
      await paint();
    }
    const afterTen = memory();
    const rounds = [];
    for (let i = 0; i < 3; i++) {
      rounds.push(await new Promise((resolve) => {
        const frames = [];
        const bounds = scroller.getBoundingClientRect();
        let start;
        let previous;
        let blank = 0;
        let peak = 0;
        const sample = (time) => {
          start ??= time;
          const elapsed = time - start;
          if (previous !== undefined) frames.push(time - previous);
          previous = time;
          const options = scroller.querySelectorAll(selector);
          peak = Math.max(peak, options.length);
          if (![0.35, 0.45, 0.55, 0.65].some((y) =>
            document.elementFromPoint(bounds.left + 45, bounds.top + y * bounds.height)?.closest(selector),
          )) blank++;
          if (elapsed >= 10000) {
            const sorted = frames.toSorted((a, b) => a - b);
            resolve({
              frames: frames.length,
              p95Ms: sorted[Math.ceil(sorted.length * 0.95) - 1],
              slowFrames: frames.filter((duration) => duration > 33.3).length,
              blank,
              peak,
            });
            return;
          }
          const fraction = elapsed / 5000;
          scroller.scrollTop = limit * (fraction <= 1 ? fraction : 2 - fraction);
          requestAnimationFrame(sample);
        };
        requestAnimationFrame(sample);
      }));
    }
    return { initial, afterTen, rounds };
  });
  console.log(JSON.stringify(result));
  for (const round of result.rounds) {
    assert.equal(
      round.blank,
      0,
      `emoji grid exposed blank frames: ${JSON.stringify(round)}`,
    );
    assert.ok(
      round.peak <= 420,
      `emoji grid mounted too many options: ${round.peak}`,
    );
  }
}
async function checkQuickLink(page) {
  page.setDefaultTimeout(5000);
  const query = page.locator("input").first();
  const param = page.getByPlaceholder("Query", { exact: true });
  const field = param.locator("..");
  const id = "link:fixture";
  await page.evaluate((id) => {
    window.fetchRows = () => [{
      id, kind: "link", title: "视频搜索", subtitle: "https://example.test/search?q={Query}", positions: [],
    }];
  }, id);
  await query.fill("video");
  await param.waitFor();
  assert.equal(await query.getAttribute("aria-activedescendant"),
    await page.getByRole("option").filter({ hasText: "视频搜索" }).getAttribute("id"));

  const idle = await field.boundingBox();
  await query.press("Tab");
  await page.waitForFunction(() => document.activeElement?.getAttribute("placeholder") === "Query");
  const empty = await field.boundingBox();
  const shortText = "中文搜索参数测试";
  await page.keyboard.insertText(shortText);
  const short = await field.boundingBox();
  const longText = `${shortText.repeat(15)} + A&B`;
  await param.fill(longText);
  await param.press("End");
  const long = await field.boundingBox();
  assert.equal(await param.inputValue(), longText);
  assert.ok(await param.evaluate((el) => el.scrollLeft > 0));
  assert.ok(long.x + long.width <= 704);
  if (mode === "quicklink") {
    assert.deepEqual(empty, idle);
    assert.equal(await field.evaluate((el) => getComputedStyle(el).minWidth), "128px");
    assert.ok(empty.width >= 128 && empty.width < 160, `empty field width: ${empty.width}`);
    assert.equal(short.x, empty.x);
    assert.equal(long.x, empty.x);
    assert.equal(long.height, empty.height);
    assert.ok(empty.width < short.width && short.width < long.width);
    await param.fill("");
    assert.deepEqual(await field.boundingBox(), empty);
    const dark = await page.evaluate(() => document.documentElement.dataset.theme === "dark");
    const previewPath = dark && process.env.QUICKLINK_PREVIEW;
    if (previewPath) {
      await page.screenshot({ path: previewPath.replace(".png", "-empty.png"), clip: { x: 0, y: 0, width: 720, height: 165 } });
      await param.fill("测试视频");
      await page.waitForTimeout(180);
      await page.screenshot({ path: previewPath, clip: { x: 0, y: 0, width: 720, height: 165 } });
    }
    await param.fill(longText);
  }
  await param.dispatchEvent("keydown", { key: "Enter", isComposing: true });
  assert.deepEqual(await page.evaluate(() => calls), []);
  await param.press("Enter");
  await page.waitForFunction(() => calls.length > 0);
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "bookmark_open", args: { url: `https://example.test/search?q=${encodeURIComponent(longText)}` } },
  ]);
  await page.waitForFunction(() => document.querySelector("input").value === "");
  await query.fill("video");
  await param.click();
  await page.waitForFunction(() => document.activeElement?.getAttribute("placeholder") === "Query");
  assert.equal(await param.inputValue(), "");
  await param.press("Backspace");
  assert.equal(await query.evaluate((el) => document.activeElement === el), true);
  assert.deepEqual(await page.evaluate(() => calls), []);
  console.log({ widths: [idle, empty, short, long].map(({ width }) => Math.round(width)) });
}
async function checkLinkAndFilter(page, mod) {
  page.setDefaultTimeout(5000);
  const key = (k) => page.keyboard.press(k);
  const input = page.locator("input").first();
  const actions = page.locator('[role="dialog"]');
  const selected = page.locator('.body [aria-selected="true"]');
  const openLabel = /Open in Default Browser|在默认浏览器中打开/;
  const copy = actions.getByRole("option", { name: /Copy Link|复制链接/ });
  const url = "https://example.test/path?share=One%20Two&next=%2Flist#item";
  const expectCall = async (cmd, args) => {
    await page.waitForFunction(() => calls.length > 0);
    assert.deepEqual(await page.evaluate(() => calls.splice(0)), [{ cmd, args }]);
  };
  await page.evaluate(() => { window.fetchRows = () => []; });
  for (const method of ["enter", "row", "footer", "panel"]) {
    await input.fill(url);
    await selected.getByText(openLabel).waitFor();
    if (method === "enter") await key("Enter");
    if (method === "row") await selected.click();
    if (method === "footer") await page.getByRole("button", { name: openLabel }).click();
    if (method === "panel") {
      await key(mod + "+k");
      await actions.getByRole("option", { name: openLabel }).waitFor();
      await key("Enter");
    }
    await expectCall("bookmark_open", { url });
    await page.waitForFunction(() => document.querySelector("input").value === "");
  }
  await input.fill(url);
  await selected.getByText(openLabel).waitFor();
  for (const flags of [{ repeat: true }, { isComposing: true }, { altKey: true }]) {
    await input.dispatchEvent("keydown", {
      key: "C", shiftKey: true, [mod === "Meta" ? "metaKey" : "ctrlKey"]: true, ...flags,
    });
  }
  assert.deepEqual(await page.evaluate(() => calls), []);
  await key(mod + "+Shift+C");
  await expectCall("clip_write", { text: url });
  await page.getByText(/Link copied|已复制链接/).waitFor();
  await key(mod + "+k");
  await actions.locator("input").fill("zzzz");
  await key(mod + "+Shift+C");
  assert.deepEqual(await page.evaluate(() => calls), []);
  await actions.locator("input").fill("");
  await copy.click();
  await expectCall("clip_write", { text: url });
  await key(mod + "+k");
  await actions.getByRole("option", { name: /Save as Quicklink|存为快捷链接/ }).click();
  const editor = page.locator('form');
  await editor.waitFor();
  assert.equal(await editor.locator("input").nth(1).inputValue(), url);
  await key("Escape");
  await editor.waitFor({ state: "detached" });
  assert.deepEqual(await page.evaluate(() => calls), []);
  await key(mod + "+k");
  await actions.getByRole("option", { name: /Save as Quicklink|存为快捷链接/ }).click();
  await editor.locator("input").first().fill("Share fixture");
  await key(mod + "+Enter");
  await expectCall("link_add", { title: "Share fixture", target: url });
  await editor.waitFor({ state: "detached" });

  await page.evaluate(() => emit("launcher://clipboard-history", {}));
  await page.getByText("Clipboard fixture", { exact: true }).first().waitFor();
  await key(mod + "+p");
  const options = page.locator('ul[role="listbox"]:not(.body ul)').getByRole("option");
  await options.first().waitFor();
  const glyphs = await options.evaluateAll((rows) => rows.map((row) =>
    row.querySelector('svg[aria-hidden="true"]')?.innerHTML
  ));
  assert.equal(glyphs.length, 7);
  assert.ok(glyphs.every(Boolean));
  assert.equal(new Set(glyphs).size, glyphs.length);
  await options.filter({ hasText: /^(Links|链接)$/ }).click();
  await page.getByText("Clipboard fixture", { exact: true }).first().waitFor({ state: "detached" });
  await key("Enter");
  await expectCall("clip_restore_and_paste", { id: "link-fixture" });
  console.log(mod, "direct URL actions and clipboard filtering OK");
}

async function checkClipboardPreview(page, mod) {
  await page.evaluate(() => {
    window.clipboardFixture = ["image-first", "image-second"].map((id, index) => ({
      id, kind: "image", text: null, content_hash: id, byte_size: 2048,
      created_at: 1000, last_used: 1000, pinned: false,
      image_dimensions: { width: 1632 + index, height: 1802 },
    }));
    window.clipboardFixture.push({
      id: "text-last", kind: "text", text: "Plain fixture", content_hash: "text-last",
      byte_size: 13, created_at: 999, last_used: 999, pinned: false,
    });
    window.pendingPreviews = {};
    window.previewRequests = [];
    window.clipboardPreview = (id) => new Promise((resolve) => {
      window.previewRequests.push(id);
      window.pendingPreviews[id] = resolve;
    });
    window.emit("launcher://clipboard-history", {});
  });
  const titles = page.locator(".clip-history .row-title");
  const selected = page.locator('.clip-history [aria-selected="true"] .row-title');
  const preview = page.locator(".clip-history aside");
  const firstRender = [/^(Image|图片) \(1632×1802\)$/, /^(Image|图片) \(1633×1802\)$/, /^Plain fixture$/];
  const verifyTitles = async () => {
    const labels = await titles.allTextContents();
    assert.equal(labels.length, firstRender.length);
    labels.forEach((label, index) => assert.match(label, firstRender[index]));
  };
  await titles.last().waitFor();
  await verifyTitles();
  const dimensions = preview.getByText("1632 × 1802", { exact: true });
  await dimensions.waitFor();
  assert.equal(await preview.getByText(/Image metadata recorded|已记录图片摘要/).count(), 0);
  const before = await dimensions.boundingBox();
  await page.waitForFunction(() => window.previewRequests.length === 2);
  await page.evaluate(() => window.pendingPreviews["image-first"](
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aNMcAAAAASUVORK5CYII=",
  ));
  await page.waitForFunction(() => document.querySelector(".clip-history aside img")?.naturalWidth > 0);
  await verifyTitles();
  assert.deepEqual(await dimensions.boundingBox(), before);
  await page.keyboard.press("ArrowDown");
  assert.match(await selected.textContent(), firstRender[1]);
  await page.evaluate(() => window.pendingPreviews["image-second"](null));
  await preview.getByText(/Image metadata recorded|已记录图片摘要/).waitFor();
  await verifyTitles();
  assert.deepEqual(await page.evaluate(() => window.previewRequests), ["image-first", "image-second"]);
  const input = page.locator("input").first();
  await page.keyboard.press(mod + "+p");
  const options = page.locator('ul[role="listbox"]:not(.body ul)').getByRole("option");
  await options.filter({ hasText: /^(Images|图片)$/ }).click();
  await input.fill("1633 x 1802");
  await page.waitForFunction(() => document.querySelectorAll(".clip-history .row-title").length === 1);
  assert.match(await selected.textContent(), firstRender[1]);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.calls.length > 0);
  assert.deepEqual(await page.evaluate(() => window.calls.splice(0)), [
    { cmd: "clip_restore_and_paste", args: { id: "image-second" } },
  ]);

  await input.fill("");
  await page.keyboard.press(mod + "+p");
  await options.filter({ hasText: /^(Text|文本)$/ }).click();
  await titles.filter({ hasText: "Plain fixture" }).waitFor();
  assert.deepEqual(await titles.allTextContents(), ["Plain fixture"]);
  await page.keyboard.press("Escape");
  await titles.first().waitFor({ state: "detached" });
  await page.evaluate(() => {
    window.originalClipboardFixture = window.clipboardFixture;
    window.clipboardFixture = new Promise((resolve) => { window.finishOldHistory = resolve; });
    window.emit("launcher://clipboard-history", {});
  });
  await page.locator('.clip-history[aria-busy="true"]').waitFor();
  await page.keyboard.press("Escape");
  await page.locator(".clip-history").waitFor({ state: "detached" });
  await page.evaluate(() => {
    window.clipboardFixture = window.originalClipboardFixture;
    window.emit("launcher://clipboard-history", {});
  });
  await titles.last().waitFor();
  await page.evaluate(async () => {
    window.finishOldHistory([]);
    // Give the old IPC reply and any resulting React commit time to land.
    await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)));
  });
  await verifyTitles();

  await page.keyboard.press("Escape");
  await titles.first().waitFor({ state: "detached" });
  await page.evaluate(() => {
    const [image] = window.originalClipboardFixture;
    window.clipboardFixture = Array.from({ length: 64 }, (_, index) => ({
      id: `text-${index}`, kind: "text", text: `Text fixture ${index + 1}`,
      byte_size: 16, created_at: 1000, last_used: 1000, pinned: false,
    })).concat(image);
    window.retriedPreviewRequests = 0;
    window.clipboardPreview = () => {
      window.retriedPreviewRequests += 1;
      if (window.retriedPreviewRequests === 1) throw new Error("Temporary preview fixture error");
      return "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aNMcAAAAASUVORK5CYII=";
    };
    window.emit("launcher://clipboard-history", {});
  });
  await titles.last().waitFor();
  await titles.nth(50).scrollIntoViewIfNeeded();
  assert.equal(await titles.nth(50).textContent(), "Text fixture 51");
  await titles.last().scrollIntoViewIfNeeded();
  assert.match(await titles.last().textContent(), firstRender[0]);
  await page.waitForFunction(() => window.retriedPreviewRequests === 1);
  await input.fill("1632×1802");
  await page.waitForFunction(() => document.querySelectorAll(".clip-history .row-title").length === 1);
  assert.match(await selected.textContent(), firstRender[0]);
  await page.waitForFunction(() => document.querySelector(".clip-history aside img")?.naturalWidth > 0);
  assert.equal(await page.evaluate(() => window.retriedPreviewRequests), 2);
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => window.calls.length > 0);
  assert.deepEqual(await page.evaluate(() => window.calls.splice(0)), [
    { cmd: "clip_restore_and_paste", args: { id: "image-first" } },
  ]);
}
async function checkRecentFileTypes(page, mod) {
  await page.evaluate(() => {
    const row = (name, modified) => ({ name, path: "/fixture/" + name, isDir: false, size: 68, modified });
    const reports = Array.from({ length: 65 }, (_, index) => row(`report-${index + 1}.txt`, 1700001000 - index));
    const image = row("older.PNG", 1700000000);
    const all = [...reports, image];
    window.fileCount = all.length;
    window.searchFilesFixture = ({ query, recentFilter }) => {
      let list = all;
      if (recentFilter?.kind === "extensions") {
        list = list.filter((item) =>
          recentFilter.extensions.some((ext) => item.name.toLowerCase().endsWith("." + ext)),
        );
      } else if (recentFilter?.kind === "directories") {
        list = list.filter((item) => item.isDir);
      }
      if (query) {
        list = list.filter((item) => item.name.toLowerCase().includes(query.toLowerCase()));
      }
      return list;
    };
    window.previewFileFixture = (path) => path === image.path
      ? "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aNMcAAAAASUVORK5CYII="
      : null;
    window.emit("launcher://file-search", {});
  });
  const results = page.locator('.file-search [role="option"]');
  const selected = page.locator('.file-search [aria-selected="true"]');
  const options = page.locator('ul[role="listbox"]:not(.body ul)').getByRole("option");
  const input = page.locator("input").first();
  await selected.getByText("report-1.txt", { exact: true }).waitFor();
  assert.equal(await results.getByText("older.PNG", { exact: true }).count(), 0);
  await page.keyboard.press(mod + "+p");
  await options.filter({ hasText: /^(Image|图片)$/ }).click();
  await selected.getByText("older.PNG", { exact: true }).waitFor({ timeout: 5000 });
  await page.waitForFunction(() => document.querySelector(".file-search img")?.naturalWidth > 0);
  for (const method of ["enter", "row", "footer", "panel"]) {
    if (method === "enter") await page.keyboard.press("Enter");
    if (method === "row") await selected.click();
    if (method === "footer") await page.getByRole("button", { name: /^(Open|打开)/ }).click();
    if (method === "panel") {
      await page.keyboard.press(mod + "+k");
      await page.locator('[role="dialog"]').waitFor();
      await page.keyboard.press("Enter");
    }
    await page.waitForFunction(() => window.calls.length > 0);
    assert.deepEqual(await page.evaluate(() => window.calls.splice(0)), [
      { cmd: "file_open", args: { path: "/fixture/older.PNG" } },
    ]);
  }
  await input.fill("report");
  await selected.waitFor({ state: "detached" });
  await page.keyboard.press("Enter");
  assert.deepEqual(await page.evaluate(() => window.calls), []);
  await page.keyboard.press(mod + "+p");
  await options.filter({ hasText: /^(All|全部)$/i }).click();
  await selected.getByText("report-1.txt", { exact: true }).waitFor();
  const list = page.locator(".file-search div[data-scrollbar-inset-bottom]");
  await list.evaluate((element) => { element.scrollTop = element.scrollHeight * 0.75; });
  await results.getByText("report-51.txt", { exact: true }).waitFor();
  await list.evaluate((element) => { element.scrollTop = element.scrollHeight; });
  await results.getByText("report-65.txt", { exact: true }).waitFor();

  await input.fill("");
  await selected.getByText("report-1.txt", { exact: true }).waitFor();
  await page.evaluate(() => {
    window.pendingFileSearches = [];
    window.searchFilesFixture = (args) => new Promise((resolve) => {
      window.pendingFileSearches.push({ args, resolve });
    });
  });
  await page.keyboard.press(mod + "+p");
  await options.filter({ hasText: /^(Image|图片)$/ }).click();
  await page.waitForFunction(() => window.pendingFileSearches.length === 1);
  const imageRequest = await page.evaluate(() => window.pendingFileSearches[0].args);
  assert.equal(imageRequest.recentFilter.kind, "extensions");
  assert.ok(imageRequest.recentFilter.extensions.includes("png"));
  await input.fill("new");
  await page.waitForFunction(() => window.pendingFileSearches.length === 2);
  assert.equal(
    await page.evaluate(() => window.pendingFileSearches[1].args.recentFilter?.kind),
    "extensions",
  );
  await page.evaluate(() => {
    window.pendingFileSearches[0].resolve({
      rows: [{ name: "stale.png", path: "/fixture/stale.png", isDir: false, size: 68, modified: 1 }],
      total: 1,
      nextCursor: null,
      revision: 1,
      stale: false,
    });
  });
  await page.evaluate(() => new Promise((resolve) =>
    requestAnimationFrame(() => requestAnimationFrame(resolve))));
  assert.equal(await results.getByText("stale.png", { exact: true }).count(), 0);
  await page.evaluate(() => {
    window.pendingFileSearches[1].resolve({
      rows: [{ name: "new.png", path: "/fixture/new.png", isDir: false, size: 68, modified: 2 }],
      total: 1,
      nextCursor: null,
      revision: 1,
      stale: false,
    });
  });
  await selected.getByText("new.png", { exact: true }).waitFor();
  assert.equal(await results.getByText("stale.png", { exact: true }).count(), 0);
}

async function installLargeFileFixture(page, count = 10000) {
  await page.evaluate((total) => {
    const now = Math.floor(Date.now() / 1000);
    const rows = Array.from({ length: total }, (_, i) => {
      const name = `report-${String(i).padStart(5, "0")}.txt`;
      return {
        name,
        path: `/fixture/reports/${name}`,
        isDir: false,
        subtitle: "/fixture/reports",
        size: 1024 + i,
        modified: now - i * 3600,
      };
    });
    window.fileCount = rows.length;
    window.searchFilesFixture = ({ query }) => {
      if (!query) return rows;
      const needle = query.toLowerCase();
      return rows.filter((row) => row.name.toLowerCase().includes(needle));
    };
  }, count);
}

async function openLargeFileFixture(page, count = 10000) {
  await installLargeFileFixture(page, count);
  await page.evaluate(() => window.emit("launcher://file-search", {}));
}

async function checkLargeFileList(page) {
  await openLargeFileFixture(page);
  const results = page.locator('.file-search [role="option"]');
  const selected = page.locator('.file-search [aria-selected="true"]');
  const scroller = page.locator(".file-search div[data-scrollbar-inset-bottom]").first();
  const input = page.locator("input").first();
  await selected.getByText("report-00000.txt", { exact: true }).waitFor();
  assert.equal(await selected.getAttribute("aria-setsize"), "10000");
  assert.equal(await selected.getAttribute("aria-posinset"), "1");
  const top = await results.count();
  assert.ok(top > 0 && top < 140, `expected a bounded top slice, got ${top}`);
  const countStatus = await page.locator('footer [role="status"], [role="status"]').first().textContent();
  assert.ok(countStatus && /100/.test(countStatus) && /10000/.test(countStatus), `expected loaded count in footer, got ${countStatus}`);
  const scrollHeight = await scroller.evaluate((el) => el.scrollHeight);
  assert.ok(scrollHeight > 2000, `expected paged listing height, got ${scrollHeight}`);

  await input.focus();
  await page.keyboard.press("ArrowUp");
  await selected.getByText("report-00099.txt", { exact: true }).waitFor();
  assert.equal(await selected.getAttribute("data-index"), "99");
  assert.equal(await selected.getAttribute("aria-posinset"), "100");
  const bottom = await results.count();
  assert.ok(bottom > 0 && bottom < 140, `expected a bounded bottom slice, got ${bottom}`);
  const lastVisible = await selected.evaluate((el) => {
    const row = el.getBoundingClientRect();
    const frame = el.closest('div[data-scrollbar-inset-bottom]').getBoundingClientRect();
    return row.top >= frame.top - 1 && row.bottom <= frame.bottom + 1;
  });
  assert.ok(lastVisible, "the selected last row should be scrolled into view");

  await page.keyboard.press("ArrowDown");
  await selected.getByText("report-00100.txt", { exact: true }).waitFor();
  assert.equal(await selected.getAttribute("data-index"), "100");
  const pageTwoCount = await page.locator('footer [role="status"], [role="status"]').first().textContent();
  assert.ok(pageTwoCount && /200/.test(pageTwoCount) && /10000/.test(pageTwoCount), `expected 200 loaded count after prefetch, got ${pageTwoCount}`);
  await scroller.evaluate((el) => { el.scrollTop = 0; });
  await input.focus();
  for (let i = 0; i < 55; i++) await page.keyboard.press("ArrowDown");
  await selected.getByText("report-00155.txt", { exact: true }).waitFor();
  assert.equal(await selected.getAttribute("data-index"), "155");
  const fromEdge = await selected.evaluate((el) => {
    const row = el.getBoundingClientRect();
    const frame = el.closest('div[data-scrollbar-inset-bottom]').getBoundingClientRect();
    return row.top >= frame.top - 1 && row.bottom <= frame.bottom + 53;
  });
  assert.ok(fromEdge, "the row past fifty should clear the footer overlay");
  const mounted = await results.count();
  assert.ok(mounted > 0 && mounted < 140, `expected a bounded mid slice, got ${mounted}`);
  const geometry = await page.evaluate(() => {
    const frame = document.querySelector(".file-search div[data-scrollbar-inset-bottom]");
    const box = frame.getBoundingClientRect();
    const rows = [...document.querySelectorAll('.file-search [role="option"]')]
      .map((el) => ({ index: Number(el.dataset.index), rect: el.getBoundingClientRect() }))
      .filter(({ rect }) => rect.bottom > box.top && rect.top < box.bottom)
      .sort((a, b) => a.rect.top - b.rect.top);
    const gaps = rows.slice(1).map((row, i) => Math.round((row.rect.top - rows[i].rect.bottom) * 2) / 2);
    return { count: rows.length, first: rows[0]?.index, last: rows.at(-1)?.index, gaps };
  });
  assert.ok(geometry.count > 0, "expected rows inside the viewport");
  assert.ok(geometry.gaps.every((gap) => gap >= 0 && gap <= 2), `unexpected row gaps: ${geometry.gaps}`);

  await page.evaluate(() => window.calls.splice(0));
  await page.locator("input").first().press("Enter");
  await page.waitForFunction(() => window.calls.length > 0);
  assert.deepEqual(await page.evaluate(() => window.calls.splice(0)), [
    { cmd: "file_open", args: { path: "/fixture/reports/report-00155.txt" } },
  ]);

  // Crossing the first page prefetch threshold pulls subsequent pages cleanly.
  await scroller.evaluate((el) => { el.scrollTop = el.scrollHeight; });
  await page.waitForFunction(() => {
    const match = (document.querySelector('[role="status"]')?.textContent || "").match(/\d+/);
    return match && Number(match[0]) >= 300;
  });
  await scroller.evaluate((el) => { el.scrollTop = el.scrollHeight; });
  await results.getByText("report-00299.txt", { exact: true }).waitFor();
  const middle = await results.count();
  assert.ok(middle > 0 && middle < 140, `expected a bounded middle slice, got ${middle}`);
  const loadedAfterScroll = await page.evaluate(() => {
    const match = (document.querySelector('[role="status"]')?.textContent || "").match(/\d+/);
    return match ? Number(match[0]) : 0;
  });
  assert.ok(loadedAfterScroll >= 300, `expected at least 300 loaded rows, got ${loadedAfterScroll}`);
  const atEnd = await results.count();
  assert.ok(atEnd > 0 && atEnd < 140, `expected a bounded final slice, got ${atEnd}`);
  return { mounted: { top, middle, bottom, atEnd }, scrollHeight };
}

async function measureFileScroll(page) {
  await installLargeFileFixture(page);
  const openMs = await page.evaluate(() => new Promise((resolve) => {
    const start = performance.now();
    window.emit("launcher://file-search", {});
    const tick = () => {
      if (document.querySelector('.file-search [role="option"]')) resolve(performance.now() - start);
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }));
  await page.locator('.file-search [role="option"]').first().waitFor();
  await page.keyboard.press("Escape");
  await page.locator(".file-search").waitFor({ state: "detached" });
  const warmOpenMs = await page.evaluate(() => new Promise((resolve) => {
    const start = performance.now();
    window.emit("launcher://file-search", {});
    const tick = () => {
      if (document.querySelector('.file-search [role="option"]')) resolve(performance.now() - start);
      else requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }));
  await page.locator('.file-search [role="option"]').first().waitFor();
  const result = await page.evaluate(async () => {
    const scroller = document.querySelector(".file-search div[data-scrollbar-inset-bottom]");
    const selector = '.file-search [role="option"]';
    const input = document.querySelector("input");
    const paint = () => new Promise((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(resolve)));
    const memory = () => {
      window.gc?.();
      return {
        nodes: document.querySelectorAll("*").length,
        heapKiB: Math.round(performance.memory.usedJSHeapSize / 1024),
      };
    };
    const initial = memory();
    const nav = [];
    for (let j = 0; j < 110; j++) {
      const start = performance.now();
      input.dispatchEvent(new KeyboardEvent("keydown", {
        key: "ArrowDown", bubbles: true, cancelable: true,
      }));
      await paint();
      if (j >= 10) nav.push(performance.now() - start);
    }
    const selectedAfterKeys = Number(
      document.querySelector('.file-search [aria-selected="true"]')?.dataset.index,
    );
    nav.sort((a, b) => a - b);
    const navMs = [nav[49], nav[94]].map((value) => +value.toFixed(2));
    scroller.scrollTop = 0;
    await paint();
    const limit = scroller.scrollHeight - scroller.clientHeight;
    let peak = 0;
    for (let i = 0; i < 10; i++) {
      scroller.scrollTop = limit;
      await paint();
      peak = Math.max(peak, document.querySelectorAll(selector).length);
      scroller.scrollTop = 0;
      await paint();
      peak = Math.max(peak, document.querySelectorAll(selector).length);
    }
    const afterTen = memory();
    const rounds = [];
    const speed = 1800;
    for (let i = 0; i < 3; i++) {
      const origin = i === 0 ? 0 : i === 1 ? Math.floor(limit / 2) : limit;
      const direction = i === 2 ? -1 : 1;
      scroller.scrollTop = origin;
      await paint();
      rounds.push(await new Promise((resolve) => {
        const frames = [];
        const bounds = scroller.getBoundingClientRect();
        let start;
        let previous;
        let blank = 0;
        const sample = (time) => {
          start ??= time;
          const elapsed = time - start;
          if (previous !== undefined) frames.push(time - previous);
          previous = time;
          peak = Math.max(peak, document.querySelectorAll(selector).length);
          if (![0.25, 0.45, 0.65, 0.85].some((y) =>
            document.elementFromPoint(bounds.left + 100, bounds.top + y * bounds.height)?.closest(selector),
          )) blank++;
          if (elapsed >= 10000) {
            const sorted = frames.toSorted((a, b) => a - b);
            resolve({
              frames: frames.length,
              p95Ms: sorted[Math.ceil(sorted.length * 0.95) - 1],
              slowFrames: frames.filter((duration) => duration > 33.3).length,
              blank,
            });
            return;
          }
          const next = origin + direction * (elapsed / 1000) * speed;
          scroller.scrollTop = Math.max(0, Math.min(limit, next));
          requestAnimationFrame(sample);
        };
        requestAnimationFrame(sample);
      }));
    }
    return {
      navMs,
      selectedAfterKeys,
      initial,
      afterTen,
      peak,
      rounds,
      final: memory(),
      scrollHeight: scroller.scrollHeight,
    };
  });
  console.log(JSON.stringify({
    openMs: +openMs.toFixed(2),
    warmOpenMs: +warmOpenMs.toFixed(2),
    ...result,
  }));
}

async function checkDesktopSearch(page, mod) {
  const key = (k) => page.keyboard.press(k);
  const wait = () =>
    page.evaluate(
      () =>
        new Promise((r) =>
          requestAnimationFrame(() =>
            requestAnimationFrame(() => requestAnimationFrame(() => r())),
          ),
        ),
    );
  const input = page.locator("input").first();
  const rows = page.locator("#desktop-search-results [role=option]");
  const panel = page.locator("[role=dialog]");
  const loading = page.locator('.body [role="status"][aria-busy="true"]');
  const builtin = (id) => ({
    id, kind: "builtin", title: id.replace("builtin:", "builtin.") + ".title",
    subtitle: null, positions: [],
  });
  await page.evaluate(() => {
    const gate = Promise.withResolvers();
    window.releaseHomeSearch = gate.resolve;
    window.fetchRows = async ({ query }) => {
      if (!query) return [];
      await gate.promise;
      return [{ id: "builtin:search-windows", kind: "builtin", title: "builtin.search-windows.title", subtitle: null, positions: [] }];
    };
  });

  await input.fill("windows");
  await loading.waitFor();
  assert.match(await loading.locator(".sr-only").textContent(), /正在搜索…|Searching…/);
  assert.equal(await loading.locator('[aria-hidden="true"] > span').count(), 3);
  await key("Enter");
  assert.deepEqual(await page.evaluate(() => window.calls), []);
  await page.evaluate(() => window.releaseHomeSearch());
  await page.locator('.body [aria-selected="true"]').waitFor();
  await key("Enter");
  await wait();
  await rows.first().waitFor();
  assert.equal(await rows.count(), 3);
  assert.equal(await rows.first().getAttribute("aria-selected"), "true");
  const placeholder = await page.locator("input").first().getAttribute("placeholder");
  assert.match(placeholder, /窗口|window/i);
  assert.equal(await page.locator("button[aria-label]").count() > 0, true);

  await page.evaluate(() => { window.calls = []; });
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "window_activate", args: { id: "win-1" } },
  ]);

  await rows.nth(1).click();
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "window_activate", args: { id: "win-2" } },
  ]);

  // The window list narrows to one application or one display.
  await key(mod + "+p");
  await wait();
  const scopeOptions = page.locator('ul[role="listbox"]:not(.body ul)').getByRole("option");
  await scopeOptions.first().waitFor();
  assert.equal(await scopeOptions.count(), 5);
  await scopeOptions.filter({ hasText: /屏幕 2|Screen 2/ }).click();
  await wait();
  assert.equal(await rows.count(), 2);

  await key(mod + "+k");
  await wait();
  await panel.getByRole("option", { name: /最小化窗口|Minimize Window/ }).waitFor();
  await page.evaluate(() => { window.calls = []; });
  await panel.getByRole("option", { name: /最小化窗口|Minimize Window/ }).click();
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "window_minimize", args: { id: "win-2" } },
  ]);

  await key(mod + "+p");
  await wait();
  await scopeOptions.filter({ hasText: /^(全部|All)$/i }).click();
  await wait();
  assert.equal(await rows.count(), 3);

  await key(mod + "+k");
  await wait();
  await panel.getByRole("option", { name: /切换到窗口|Switch to Window/ }).waitFor();
  await panel.getByRole("option", { name: /保存当前布局|Save Current Layout/ }).waitFor();
  await key("Escape");
  await wait();

  await key(mod + "+k");
  await wait();
  await panel.getByRole("option", { name: /工作区|Workspaces/ }).first().click();
  await wait();
  await rows.first().waitFor();
  assert.equal(await rows.count(), 1);

  await page.evaluate(() => { window.calls = []; });
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "workspace_restore", args: { id: "ws-1", dryRun: true } },
  ]);

  await key(mod + "+k");
  await wait();
  await panel.getByRole("option", { name: /恢复工作区|Restore Workspace/ }).click();
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "workspace_restore", args: { id: "ws-1", dryRun: false } },
  ]);

  await key(mod + "+k");
  await wait();
  await panel.getByRole("option", { name: /保存当前布局|Save Current Layout/ }).click();
  await wait();
  await page.locator("form input").first().fill("Morning");
  await key(mod + "+Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "workspace_save", args: { name: "Morning" } },
  ]);
  await page.locator("form").waitFor({ state: "detached" });

  await page.evaluate(() => {
    window.fetchRows = ({ query }) =>
      query ? [{ id: "builtin:file-contents", kind: "builtin", title: "builtin.file-contents.title", subtitle: null, positions: [] }] : [];
  });
  await key("Escape");
  await wait();
  // The first Escape clears the shared query, the second one leaves the
  // workspaces subview and returns to the home list.
  await key("Escape");
  await wait();
  await input.fill("invoice");
  await wait();
  await key("Enter");
  await wait();
  // Entering the view clears the shared query, so the keyword is typed again
  // inside the file content search.
  await page.evaluate(() => {
    window.fileContentQueries = [];
    window.fileContentGate = new Promise((resolve) => {
      window.releaseFileContent = resolve;
    });
  });
  await input.dispatchEvent("compositionstart");
  await input.fill("invoice");
  await page.waitForTimeout(300);
  assert.equal(await loading.count(), 0);
  assert.equal(await rows.count(), 0);
  assert.deepEqual(await page.evaluate(() => window.fileContentQueries), []);
  await input.dispatchEvent("compositionend");
  await loading.waitFor();
  const label = loading.getByText(/正在加载…|Loading…/);
  assert.equal(await label.evaluate((element) => getComputedStyle(element).position), "absolute");
  assert.equal(await loading.locator('[aria-hidden="true"] > span').count(), 3);
  await page.evaluate(() => window.releaseFileContent());
  await wait();
  await rows.first().waitFor();
  assert.deepEqual(await page.evaluate(() => window.fileContentQueries), ["invoice"]);
  await page.evaluate(() => { window.calls = []; });
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls.splice(0)), [
    { cmd: "file_open", args: { path: "/docs/report.pdf" } },
  ]);

  await page.evaluate(() => {
    const gate = Promise.withResolvers();
    window.packagesGate = gate.promise;
    window.releasePackages = gate.resolve;
    window.emit("launcher://packages", {});
  });
  const detail = loading.getByText(/正在读取本地包管理器…|Reading from your local package manager…/);
  await detail.waitFor();
  assert.equal(await loading.locator(".sr-only").count(), 0);
  assert.equal(await loading.locator('[aria-hidden="true"] > span').count(), 3);
  await page.evaluate(() => window.releasePackages());
  await loading.waitFor({ state: "detached" });
  console.log(mod, "desktop search pages OK");
}

async function checkErrors(page, mod) {
  page.setDefaultTimeout(5000);
  await page.waitForFunction(() => document.documentElement.dataset.material === "solid");
  const input = page.locator("input").first();
  const selected = page.locator('.body [aria-selected="true"]');
  const actions = page.locator('[role="dialog"]');
  const trash = /Empty Trash|清空废纸篓/;
  const query = "trashfixture";
  const commandId = "builtin:system.empty-trash";
  await page.evaluate((id) => {
    window.fetchRows = ({ query }) => {
      if (query === "failedfixture" && !window.searchRecovered) throw "error.search.unavailable: synthetic detail";
      return [{ id, kind: "builtin", title: "builtin.system.empty-trash.title", subtitle: null, positions: [] }];
    };
  }, commandId);
  await input.fill(query);
  await selected.getByText(trash).waitFor();
  await page.setViewportSize({ width: 360, height: 460 });
  const failures = [
    ["enter", "error.system.empty_trash_failed", /Could not empty the Trash|未能清空废纸篓/],
    ["row", "error.system.automation_denied", /macOS denied automation|macOS 未允许自动化/],
    ["footer", "error.system.unsupported", /not supported on this platform|当前平台不支持/],
    ["panel", "error.command.not_found", /no longer available|该项目已不可用/],
  ];
  for (const [method, code, label] of failures) {
    await page.evaluate((code) => { window.activationError = code + ": synthetic detail"; }, code);
    if (method === "enter") await input.press("Enter");
    if (method === "row") await selected.click();
    if (method === "footer") await page.getByRole("button", { name: trash }).click();
    if (method === "panel") {
      await input.press(mod + "+k");
      await actions.getByRole("option", { name: trash }).waitFor();
      await page.keyboard.press("Enter");
    }
    const error = page.getByRole("alert").filter({ hasText: label });
    await error.waitFor();
    assert.deepEqual(await page.evaluate(() => calls.splice(0)), [{ cmd: "activate", args: { commandId, query } }]);
    assert.equal(await input.inputValue(), query);
    assert.equal(await page.getByText(/synthetic detail/).count(), 0);
    assert.ok(await error.evaluate((item) => {
      const text = item.querySelector(".wrap-anywhere");
      return text && text.scrollWidth <= text.clientWidth && item.getBoundingClientRect().width <= 320;
    }));
    // Each route is a fresh user action outside the repeat-activation guard.
    await page.waitForTimeout(360);
  }
  await input.fill("failedfixture");
  const searchError = page.locator(".body").getByRole("alert").filter({ hasText: /search is unavailable|搜索不可用/ });
  await searchError.waitFor();
  await input.press("Enter");
  assert.deepEqual(await page.evaluate(() => calls), []);
  await page.evaluate(() => { window.searchRecovered = true; });
  await page.locator(".body").getByRole("button", { name: /Retry|重试/ }).click();
  await searchError.waitFor({ state: "detached" });
  await selected.getByText(trash).waitFor();
  assert.equal(await input.inputValue(), "failedfixture");
  assert.equal(await input.evaluate((element) => element === document.activeElement), true);
  console.log(mod, "four failed activation routes, wrapping, and recovery from search failure OK");
}

async function check(page, n) {
  const key = (k) => page.keyboard.press(k);
  const wait = async () =>
    page.evaluate(
      () =>
        new Promise((r) =>
          requestAnimationFrame(() =>
            requestAnimationFrame(() => requestAnimationFrame(() => r())),
          ),
        ),
    );
  const input = page.locator("input").first();
  const active = async (index) => {
    await page.waitForFunction(
      (i) => document.querySelector(".body [aria-selected=true]")?.dataset.index === String(i),
      index,
      { timeout: 2000 },
    );
    await wait();
    const [id, top, bottom, limit, mounted, total, step] = await page.evaluate(() => {
      const body = document.querySelector(".body");
      const row = document.getElementById(
        document.querySelector("input").getAttribute("aria-activedescendant"),
      );
      const rect = row.getBoundingClientRect(),
        b = body.getBoundingClientRect();
      return [
        row.id,
        rect.top - b.top,
        b.bottom - rect.bottom,
        Math.ceil(b.height / 39) + 88 + 1,
        body.querySelectorAll("[data-index]").length,
        row.ariaSetSize,
        row.ariaPosInSet,
      ];
    });
    assert.equal(id, "home-row-" + index);
    assert.equal(+step, index + 1);
    assert.equal(+total, n);
    assert(
      mounted <= limit && top >= -1 && bottom >= 50 - 1,
      JSON.stringify({ top, bottom, limit, mounted }),
    );
  };
  const filterButton = page.locator("button[aria-haspopup=listbox]");
  const checkHomeSearch = async () => {
    assert.equal(await filterButton.count(), 0);
    assert.doesNotMatch(await input.evaluate(el => el.parentElement.parentElement.innerText), /\d+\s*(条|items)/);
    for (const modifier of ["metaKey", "ctrlKey"]) {
      const unhandled = await input.evaluate((el, mod) =>
        el.dispatchEvent(new KeyboardEvent("keydown", {
          key: "p", [mod]: true, bubbles: true, cancelable: true,
        })), modifier);
      assert.equal(unhandled, true);
      await wait();
      assert.equal(await page.locator("ul[role=listbox]").count(), 0);
    }
  };
  await active(0);
  await checkHomeSearch();
  await key("ArrowUp");
  await active(n - 1);
  await key("ArrowDown");
  await active(0);
  await key("End");
  await active(n - 1);
  assert(await page.evaluate(() => {
    const body = document.querySelector(".body");
    const rail = document.querySelector(".fd-sb");
    const thumb = rail.querySelector(".fd-sb-thumb");
    return document.querySelectorAll(".fd-sb").length === 1 &&
      body.dataset.scrollbarInsetBottom === "52" &&
      parseFloat(getComputedStyle(body).paddingRight) >= 14 &&
      body.scrollHeight - body.clientHeight - body.scrollTop <= 1 &&
      rail.dataset.visible === "true" &&
      Math.abs(rail.getBoundingClientRect().bottom - thumb.getBoundingClientRect().bottom - 2) <= 1;
  }), "global scrollbar must reach the end of the complete list");
  await key("Home");
  await active(0);
  if (n === 50) return;
  for (let i = 0; i < 50; i++) await key("ArrowDown");
  await active(50);
  await page.evaluate(() => {
    document.querySelector(".body").scrollTop = 100;
  });
  await wait();
  assert.equal(await page.locator(".body").evaluate((el) => el.scrollTop), 100);
  await key("ArrowDown");
  await active(51);
  if (n !== 10000) return;
  console.log("offscreen OK");
  await key("Meta+k");
  await wait();
  await key("Meta+p");
  await wait();
  assert.equal(await page.locator("[role=dialog]").count(), 1);
  await key("ArrowDown");
  assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("data-index"), "51");
  await page.locator("[role=dialog] input").fill("zzzz");
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), []);
  await key("Escape");
  await wait();
  assert(await input.evaluate((el) => el === document.activeElement));
  await key("Meta+k");
  await wait();
  await page.mouse.click(100, 130);
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), []);
  console.log("overlays OK");
  await page.evaluate(() => {
    window.fetchRows = ({ query }) => {
      if (!query) return [];
      if (query === "param") return [{
        id: "link:param", title: "Example", kind: "link", subtitle: "{Query}", positions: [],
      }, ...items.slice(0, 187)];
      if (query === "old")
        return new Promise((resolve) => {
          window.late = () => resolve([items[0]]);
        });
      const target = {
        id: "link:target",
        kind: "link",
        title: "Target",
        subtitle: null,
        positions: [],
      };
      return [...items.slice(0, 80), target];
    };
  });
  await input.fill("param");
  await wait();
  await checkHomeSearch();
  assert.equal(await page.locator('input[placeholder="Query"]').count(), 1);
  assert.equal(await input.inputValue(), "param");
  await input.fill("old");
  await wait();
  await input.fill("new");
  await wait();
  await page.evaluate(() => late());
  await wait();
  assert.equal(await input.inputValue(), "new");
  assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("aria-setsize"), "81");
  const primary = page.locator("button").filter({ hasText: "Target" }).last();
  for (const method of ["enter", "click", "footer", "panel"]) {
    await page.evaluate(() => {
      window.calls = [];
    });
    await input.fill("new");
    await wait();
    await key("ArrowUp");
    await wait();
    assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("data-index"), "80");
    if (method === "enter") await key("Enter");
    if (method === "click") await page.locator(".body [data-index='80']").click();
    if (method === "footer") await primary.click({ timeout: 2000 });
    if (method === "panel") {
      await key("Meta+k");
      await wait();
      await key("Enter");
    }
    await wait();
    assert.deepEqual(
      await page.evaluate(() => calls),
      [{ cmd: "activate", args: { commandId: "link:target", query: "new" } }],
      method,
    );
  }
  await page.evaluate(() => {
    window.calls = [];
  });
  await input.fill("");
  await wait();
  await key("Enter");
  await wait();
  assert.equal(await page.locator(".body [data-index]").count(), 0);
  assert.deepEqual(await page.evaluate(() => calls), []);
  await page.evaluate(() => {
    window.fetchRows = () => [items[0]];
    window.files = Array.from({ length: 100 }, (_, i) => ({
      path: "/fixture/" + i,
      name: "Doc" + i,
      subtitle: null,
    }));
  });
  const selectedRow = page.locator(".body [aria-selected=true]");
  for (const method of ["enter", "click", "footer", "panel"]) {
    await page.evaluate(() => { window.calls = []; });
    await input.fill("doc-" + method);
    await wait();
    assert.equal(await selectedRow.getAttribute("aria-setsize"), "9");
    await key("ArrowDown");
    await wait();
    await key("Meta+k");
    await wait();
    await page.locator("[role=dialog] [role=option]").filter({
      hasText: /查看所有匹配文件|Show all matching files/,
    }).click({ timeout: 2000 });
    await wait();
    assert.equal(await selectedRow.getAttribute("aria-setsize"), "101");
    assert.equal(await selectedRow.getAttribute("data-index"), "1");
    await key("ArrowUp");
    await key("ArrowUp");
    await wait();
    assert.equal(await selectedRow.getAttribute("data-index"), "100");
    if (method === "enter") {
      await key("Enter");
      await key("Enter"); // repeated activation is suppressed
    }
    if (method === "click") await page.locator(".body [data-index='100']").click();
    if (method === "footer") await page.locator("button").filter({ hasText: "Doc99" }).last().click({timeout: 2000});
    if (method === "panel") {
      await key("Control+k");
      await wait();
      await key("Enter");
    }
    await wait();
    assert.deepEqual(await page.evaluate(() => calls), [
      { cmd: "file_open", args: { path: "/fixture/99" } },
    ], method);
  }
  await page.evaluate(() => { window.calls = []; });
  await key("Meta+k");
  await wait();
  await page.locator("[role=dialog] input").fill("zzzz");
  await key("Meta+Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), []);
  assert.equal(await page.locator("[role=dialog]").count(), 1);
  await key("Escape");
  await wait();
  await key("Control+Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), [
    { cmd: "file_reveal", args: { path: "/fixture/99" } },
  ]);
  console.log("mixed results and dispatch OK");
  await page.evaluate(() => {
    window.files = [];
    window.calls = [];
    window.favs = items.slice(0, 80).map((x) => x.id);
    window.fetchRows = () =>
      items.slice(0, 100).map((x, i) => ({ ...x, favorite: i < 80, suggested: i >= 80 && i < 86 }));
  });
  await input.fill("");
  await wait();
  await page.evaluate(() => emit("launcher://index-updated", {}));
  await wait();
  await key("End");
  await wait();
  for (let i = 0; i < 20; i++) await key("ArrowUp");
  await wait();
  assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("data-index"), "79");
  await key("ArrowDown");
  await wait();
  assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("data-index"), "80");
  await key("Home");
  await wait();
  await page.evaluate(() => {
    const dt = (window.transfer = new DataTransfer());
    document
      .querySelector("[data-index='0']")
      .dispatchEvent(new DragEvent("dragstart", { bubbles: true, dataTransfer: dt }));
    document.querySelector(".body").scrollTop = 2300;
  });
  await wait();
  await page.evaluate(() => {
    if (!document.querySelector("[data-index='0']")) throw Error("drag source lost");
    const dest = document.querySelector("[data-index='62']");
    for (const type of ["dragover", "drop"])
      dest.dispatchEvent(
        new DragEvent(type, {
          bubbles: true,
          cancelable: true,
          clientY: dest.getBoundingClientRect().top + 1,
          dataTransfer: transfer,
        }),
      );
  });
  await wait();
  const drag = await page.evaluate(() => calls);
  assert.equal(drag.length, 1);
  assert.equal(drag[0].cmd, "favorites_reorder");
  assert.equal(drag[0].args.ids[61], await page.evaluate(() => items[0].id));
  await page.evaluate(() => {
    window.calls = [];
    window.fetchRows = () => [
      { id: "calculator:2+2", title: "= 4", subtitle: "2+2", kind: "calculator", positions: [] },
      items[1],
    ];
  });
  await input.fill("2+2");
  await wait();
  await page.locator(".body [data-index='0']").evaluate((el) => (el.style.minHeight = "216px"));
  await wait();
  assert(
    await page.evaluate(
      () =>
        document.querySelector("[data-index='1']").getBoundingClientRect().top >
        document.querySelector("[data-index='0']").getBoundingClientRect().bottom,
    ),
  );
  await key("ArrowDown");
  await wait();
  await key("Meta+k");
  await wait();
  await page.evaluate(() => {
    window.fetchRows = () => [items[3]];
    emit("launcher://index-updated", {});
  });
  await wait();
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), []);
  await page.evaluate(() => {
    window.fetchRows = () => [items[2], items[3], items[4]];
  });
  await input.fill("refresh");
  await wait();
  await key("ArrowDown");
  await page.evaluate(() => {
    window.fetchRows = () => [items[4], items[2], items[3]];
    emit("launcher://index-updated", {});
  });
  await wait();
  assert.equal(await page.locator(".body [aria-selected=true]").getAttribute("data-index"), "2");
  await key("Enter");
  await wait();
  assert.deepEqual(await page.evaluate(() => calls), [{
    cmd: "activate", args: { commandId: await page.evaluate(() => items[3].id), query: "refresh" },
  }]);
  await key("Meta+k");
  await wait();
  await page.evaluate(() => emit("launcher://hidden", null));
  await wait();
  await page.evaluate(() => emit("launcher://shown", { generation: 2 }));
  await wait();
  await checkHomeSearch();
  assert.equal(await page.locator(".body [data-index]").count(), 3);
  console.log("drag, card, invalidation OK");
  await page.evaluate(() => { window.fetchRows = () => []; });
  await input.fill("unmatched");
  await wait();
  await key("Enter"); // File search fallback
  await filterButton.waitFor({ timeout: 2000 });
  for (const mod of ["Control", "Meta"]) {
    await key(mod + "+p");
    await wait();
    assert.equal(await filterButton.getAttribute("aria-expanded"), "true");
    await key(mod + "+k");
    await wait();
    assert.equal(await filterButton.getAttribute("aria-expanded"), "false");
    assert.equal(await page.locator("[role=dialog]").count(), 1);
    await key(mod + "+p");
    await wait();
    assert.equal(await page.locator("[role=dialog]").count(), 0);
    assert.equal(await filterButton.getAttribute("aria-expanded"), "true");
    await key(mod + "+p");
    await wait();
    assert.equal(await filterButton.getAttribute("aria-expanded"), "false");
    assert.equal(await input.inputValue(), "unmatched");
  }
  console.log("file subview filters OK");
}

async function bench(page, scroll) {
  return page.evaluate(async (scroll) => {
    const body = document.querySelector(".body");
    const raf = () => new Promise((resolve) => requestAnimationFrame(resolve));
    const stats = () => {
      window.gc?.();
      return [
        document.querySelectorAll("*").length,
        Math.round(performance.memory.usedJSHeapSize / 1024),
        icons,
      ];
    };
    const measure = () => body.querySelectorAll("[data-index]").length;
    const p = (a, q) => +a.sort((x, y) => x - y)[Math.ceil(a.length * q) - 1].toFixed(2);
    const first = stats();
    const initial = measure();
    const input = document.querySelector("input");
    const times = [],
      latencies = { wide: [], empty: [] };
    for (let j = 0; j < (scroll ? 110 : 220); j++) {
      const start = performance.now();
      const count = decode.length;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(
        input,
        j % 2 ? "" : "tool",
      );
      input.dispatchEvent(new Event("input", { bubbles: true }));
      while (decode.length === count) {
        if (performance.now() - start > 5000) throw Error("query timed out");
        await raf();
      }
      await raf();
      await raf();
      while (
        !body.querySelector("[data-index]")?.textContent.includes(items[0].title + input.value)
      ) {
        if (performance.now() - start > 5000) throw Error("row timed out");
        await raf();
      }
      if (j >= 20) latencies[j % 2 ? "empty" : "wide"].push(performance.now() - start);
      if (j >= 10) times.push(performance.now() - start);
    }
    if (!scroll)
      return Object.fromEntries(
        Object.entries(latencies).map(([key, samples]) => [
          key,
          [samples.length, p(samples, 0.5), p(samples, 0.95)],
        ]),
      );
    let peak = initial;
    for (let i = 0; i < 20; i++) {
      body.scrollTop = i % 2 ? 0 : body.scrollHeight;
      await raf();
      await raf();
      await raf();
      peak = Math.max(peak, measure());
    }
    const after = stats(),
      runs = [];
    if (scroll)
      for (let k = 0; k < 3; k++) {
        const intervals = [];
        body.scrollTop = 0;
        await raf();
        await raf();
        let blank = 0,
          jump = 0,
          start = await raf(),
          prev = start,
          y = 0;
        body.dispatchEvent(new WheelEvent("wheel", { bubbles: true, deltaY: 80 }));
        while (prev - start < 10000) {
          const now = await raf();
          intervals.push(now - prev);
          prev = now;
          const rect = body.getBoundingClientRect();
          if (
            ![0, 3, -3].some((d) =>
              document.elementFromPoint(200, rect.top + 160 + d)?.closest("[data-index]"),
            )
          )
            blank++;
          if (Math.abs(body.scrollTop - y) > 2) jump++;
          const max = body.scrollHeight - body.clientHeight;
          y = Math.round(max * (1 - Math.abs((((now - start) / 1000) % 2) - 1)));
          body.scrollTop = y;
          peak = Math.max(peak, measure());
        }
        runs.push([
          intervals.length,
          p(intervals, 0.95),
          intervals.filter((x) => x > 33.3).length,
          blank,
          jump,
        ]);
      }
    return {
      first,
      after,
      initial,
      peak,
      decode: [p(decode, 0.5), p(decode, 0.95)],
      visible: [p(times, 0.5), p(times, 0.95)],
      runs,
      final: stats(),
    };
  }, scroll);
}
async function wake(page) {
  return page.evaluate(async () => {
    const cold = ready[0];
    const samples = [];
    const frame = () => new Promise((resolve) => requestAnimationFrame(resolve));
    for (let generation = 2; generation <= 101; generation++) {
      emit("launcher://hidden", null);
      document.querySelector("input").blur();
      await frame();
      const start = performance.now();
      emit("launcher://shown", { generation });
      for (let j = 0; j < 15 && ready.at(-1)?.generation !== generation; j++) await frame();
      const result = ready.at(-1);
      if (!result?.ok || result.generation !== generation) throw Error("not ready");
      samples.push(result.at - start);
      await frame();
      await frame();
    }
    samples.sort((a, b) => a - b);
    return { cold, samples: samples.length, p50: samples[49], p95: samples[94] };
  });
}
async function memory(page) {
  return page.evaluate(async () => {
    const body = document.querySelector(".body");
    const samples = [];
    const frame = () => new Promise(resolve => requestAnimationFrame(resolve));
    for (let round = 0; round <= 50; round++) {
      if (round > 0) {
        for (const y of [body.scrollHeight, 0]) {
          body.scrollTop = y;
          for (let i = 0; i < 5; i++) await frame();
        }
      }
      if (round % 10 === 0) {
        window.gc();
        samples.push({
          round, nodes: document.querySelectorAll("*").length,
          heapKiB: Math.round(performance.memory.usedJSHeapSize / 1024), icons,
        });
      }
    }
    return samples;
  });
}
try {
  const sizes = ["quicklink", "quicklink-before", "link-filter", "clipboard", "file-types", "file-large", "file-scroll", "desktop", "errors", "scrollbar"].includes(mode) || mode.startsWith("emoji") ? [] : mode.startsWith("wake") || mode === "memory" ? [10000] : [50, 1000, 10000];
  for (const n of sizes) {
    const page = await fixture(n);
    if (mode.startsWith("wake")) console.log(await wake(page));
    else if (mode === "memory") console.log(await memory(page));
    else if (mode === "check") await check(page, n);
    else console.log(n, JSON.stringify(await bench(page, mode !== "pipeline")));
    await page.close();
  }
  if (mode === "check") {
    const page = await fixture(10000, true);
    await check(page, 10000);
    await page.close();
  }
  if (mode.startsWith("quicklink")) {
    for (const [platform, dark] of [["macos", false], ["windows", true]]) {
      const page = await fixture(50, dark, platform);
      console.log({ platform, dark });
      await checkQuickLink(page);
      await page.close();
    }
  }
  if (mode === "link-filter") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(50, dark, platform);
      await checkLinkAndFilter(page, mod);
      await page.close();
    }
  }
  if (mode === "clipboard") {
    for (const [platform, dark] of [["macos", false], ["windows", true]]) {
      const page = await fixture(50, dark, platform);
      await checkClipboardPreview(page, platform === "macos" ? "Meta" : "Control");
      console.log({ platform, dark, clipboardPreview: "passed" });
      await page.close();
    }
  }
  if (mode === "file-types") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(50, dark, platform);
      await checkRecentFileTypes(page, mod);
      console.log({ platform, dark, recentFileTypes: "passed" });
      await page.close();
    }
  }
  if (mode === "file-large") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(50, dark, platform);
      const stats = await checkLargeFileList(page, mod);
      console.log({ platform, dark, fileLarge: "passed", ...stats });
      await page.close();
    }
  }
  if (mode === "file-scroll") {
    const page = await fixture(50);
    await measureFileScroll(page);
    await page.close();
  }
  if (mode === "desktop") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(0, dark, platform);
      await checkDesktopSearch(page, mod);
      await page.close();
    }
  }
  if (mode === "errors") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(50, dark, platform);
      await checkErrors(page, mod);
      await page.close();
    }
  }
  if (mode === "emoji" || mode === "emoji-before") {
    for (const [platform, mod, dark] of [["macos", "Meta", false], ["windows", "Control", true]]) {
      const page = await fixture(50, dark, platform);
      await checkEmoji(page, mod);
      await page.close();
    }
  }
  if (mode === "emoji" || mode === "emoji-loading") await checkEmojiLoading();
  if (mode === "scrollbar") {
    for (const [platform, dark] of [["macos", false], ["windows", true]]) {
      const page = await fixture(50, dark, platform);
      await checkScrollbarDrag(page);
      console.log({ platform, dark, scrollbarDrag: "passed" });
      await page.close();
    }
  }
  if (mode === "emoji-scroll") {
    const page = await fixture(50);
    await measureEmojiScroll(page);
    await page.close();
  }
} finally {
  rust?.stdin.end();
  await browser.close();
  await server.close();
}
