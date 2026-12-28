const timer = ms => new Promise(r => setTimeout(r, ms));
const raf = () => new Promise(requestAnimationFrame);
async function until(predicate, label = "condition") {
  for (let i = 0; i < 400 && !predicate(); i++) await timer(20);
  if (!predicate()) throw Error("Fixture not ready: " + label);
}

await until(() => document.querySelector(".body [data-index], .body [role='option']"), "home");
await timer(400);

const events = {
  files: "launcher://file-search",
  emoji: "launcher://emoji",
  bookmarks: "launcher://bookmarks",
  browser: "launcher://browser",
  "search-windows": "launcher://search-windows",
  workspaces: "launcher://workspaces",
  "file-contents": "launcher://file-contents",
  screenshots: "launcher://screenshots",
};
const scrollers = {
  files: ".file-search div[data-scrollbar-inset-bottom]",
  emoji: ".mode-emoji .body",
  bookmarks: ".mode-bookmarks .body",
  browser: ".mode-browser .body",
  "search-windows": ".mode-search-windows .body",
  workspaces: ".mode-workspaces .body",
  "file-contents": ".mode-file-contents .body",
  screenshots: ".mode-screenshots .body",
  home: ".body",
};
const optionsSelectors = {
  files: ".file-search [role='option']",
  emoji: ".mode-emoji [role='option'][data-index]",
  bookmarks: ".mode-bookmarks [role='option']",
  browser: ".mode-browser [role='option']",
  "search-windows": "#desktop-search-results [role='option']",
  workspaces: "#desktop-search-results [role='option']",
  "file-contents": "#desktop-search-results [role='option']",
  screenshots: "#desktop-search-results [role='option']",
  home: ".body [role='option'][data-index]",
};
if (!(view in scrollers)) throw Error("Unknown view: " + view);

const begin = performance.now();
if (view !== "home") {
  emit(events[view], {});
  await until(() => document.querySelector(scrollers[view]), view + " scroller");
  if (view === "file-contents") {
    const input = document.querySelector("input");
    const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
    setter.call(input, "report");
    input.dispatchEvent(new Event("input", { bubbles: true }));
  }
}
const optionsSelector = optionsSelectors[view];
await until(
  () => document.querySelector(scrollers[view])?.querySelector("[data-virtual-index], [role='option']"),
  view + " options",
);
await timer(500);

const scroller = document.querySelector(scrollers[view]);
const openMs = Math.round(performance.now() - begin);
const bounds = scroller.getBoundingClientRect();
const x = Math.round(bounds.left + Math.min(100, bounds.width * 0.3));
const y = Math.round(bounds.top + bounds.height * 0.45);
const limit = scroller.scrollHeight - scroller.clientHeight;
const coveredSelector = "[data-virtual-index], [role='option']";
const mounted = () => scroller.querySelectorAll(optionsSelector).length;
const hasContent = () => [0.25, 0.40, 0.55, 0.70, 0.85].some(p =>
  document.elementFromPoint(x, bounds.top + bounds.height * p)?.closest(coveredSelector));

function stats(frames) {
  const sorted = frames.toSorted((a, b) => a - b);
  const at = (q) => +sorted[Math.min(sorted.length - 1, Math.max(0, Math.ceil(sorted.length * q) - 1))].toFixed(2);
  return {
    samples: frames.length,
    avg: +(frames.reduce((a, b) => a + b, 0) / Math.max(1, frames.length)).toFixed(2),
    p50: at(0.50), p95: at(0.95), p99: at(0.99),
    max: +Math.max(0, ...frames).toFixed(2),
    over8_33: frames.filter(v => v > 8.33).length,
    over16_7: frames.filter(v => v > 16.7).length,
    over33_3: frames.filter(v => v > 33.3).length,
    over50: frames.filter(v => v > 50).length,
  };
}

async function wheel(direction) {
  scroller.scrollTop = direction > 0 ? 0 : limit;
  await timer(700);
  await raf();
  const frames = [];
  let blanks = 0, blankRun = 0, maxBlankRun = 0, peak = 0;
  const speed = 8000;
  const duration = 3000;
  const ticks = Math.ceil(rate * duration / 1000);
  const step = Math.max(1, Math.round(speed / rate));
  const before = Math.round(scroller.scrollTop);
  webkit.messageHandlers.wheel.postMessage({ x, y, ticks, dy: -direction * step });
  let previous = await raf();
  const start = previous;
  while (previous - start < duration + 200) {
    const now = await raf();
    frames.push(now - previous);
    previous = now;
    peak = Math.max(peak, mounted());
    if (!hasContent()) {
      blanks++;
      maxBlankRun = Math.max(maxBlankRun, ++blankRun);
    } else blankRun = 0;
  }
  await timer(350);
  return {
    direction, before, after: Math.round(scroller.scrollTop), limit, step, ticks,
    blanks, maxBlankRun, peak, ...stats(frames),
  };
}

async function drag() {
  scroller.scrollTop = 0;
  await timer(700);
  await raf();
  const frames = [];
  let blanks = 0, blankRun = 0, maxBlankRun = 0, peak = 0;
  const target = Math.min(limit, Math.round(8000 * 3));
  const count = Math.max(1, Math.round(rate * 0.75));
  let previous = await raf();
  for (let i = 1; i <= count; i++) {
    scroller.scrollTop = Math.round(target * i / count);
    const now = await raf();
    frames.push(now - previous);
    previous = now;
    peak = Math.max(peak, mounted());
    if (!hasContent()) {
      blanks++;
      maxBlankRun = Math.max(maxBlankRun, ++blankRun);
    } else blankRun = 0;
  }
  await timer(350);
  return {
    count, target, after: Math.round(scroller.scrollTop), limit,
    blanks, maxBlankRun, peak, ...stats(frames),
  };
}

async function jump() {
  scroller.scrollTop = 0;
  await timer(600);
  await raf();
  const frames = [];
  let blanks = 0, blankRun = 0, maxBlankRun = 0, peak = 0;
  const target = Math.round(limit * 0.5);
  scroller.scrollTop = target;
  let previous = await raf();
  for (let i = 0; i < 24; i++) {
    const now = await raf();
    frames.push(now - previous);
    previous = now;
    peak = Math.max(peak, mounted());
    if (!hasContent()) {
      blanks++;
      maxBlankRun = Math.max(maxBlankRun, ++blankRun);
    } else blankRun = 0;
  }
  await timer(300);
  return { target, after: Math.round(scroller.scrollTop), limit, blanks, maxBlankRun, peak, ...stats(frames) };
}

const results = [];
if (scenario === "wheel") {
  results.push({ kind: "wheel", ...(await wheel(1)) });
  results.push({ kind: "wheel", ...(await wheel(-1)) });
} else if (scenario === "drag") {
  results.push({ kind: "drag", ...(await drag()) });
  results.push({ kind: "jump", ...(await jump()) });
} else if (scenario === "all") {
  results.push({ kind: "wheel", ...(await wheel(1)) });
  results.push({ kind: "wheel", ...(await wheel(-1)) });
  results.push({ kind: "drag", ...(await drag()) });
  results.push({ kind: "jump", ...(await jump()) });
}
return JSON.stringify({
  view, scenario, rate, displayHz, openMs, limit,
  resting: mounted(),
  scrollHeight: scroller.scrollHeight,
  clientHeight: scroller.clientHeight,
  results,
});
