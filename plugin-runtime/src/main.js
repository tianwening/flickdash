import readline from "node:readline";
import { createElement } from "react";
import * as React from "react";
import * as JSXRuntime from "react/jsx-runtime";

import { NavigationRoot } from "./api.js";
import * as raycastApi from "./api.js";
import { rejectAll, send, setCurrentSession, settle } from "./host.js";
import { createModuleLoader } from "./loader.js";
import { Surface } from "./reconciler.js";

for (const method of ["log", "info", "debug", "warn", "error", "trace"]) {
  console[method] = (...args) => {
    process.stderr.write(`${args.map((value) => String(value)).join(" ")}\n`);
  };
}

const reactModule = { ...React, createElement };
reactModule.default = reactModule;
const jsxModule = { ...JSXRuntime };
jsxModule.default = jsxModule;

const shims = {
  react: reactModule,
  "react/jsx-runtime": jsxModule,
  "react/jsx-dev-runtime": jsxModule,
  "@raycast/api": raycastApi,
};

const sessions = new Map();
let bootConfig = {};

function describe(error) {
  if (!(error instanceof Error)) return String(error);
  const headline = `${error.name || "Error"}: ${error.message}`;
  const stack = String(error.stack || "");
  if (!stack) return headline;
  return stack.startsWith(headline) ? stack : `${headline}\n${stack}`;
}

class Session {
  constructor(id, entry, mode) {
    this.id = id;
    this.entry = entry;
    this.mode = mode;
    this.surface = null;
    this.navigation = {};
    this.depth = 1;
  }

  fail(error) {
    send({ type: "failed", sessionId: this.id, message: describe(error) });
    sessions.delete(this.id);
  }

  mount(element) {
    this.surface = new Surface({
      onTree: (tree) => send({ type: "render", sessionId: this.id, tree }),
      onError: (error) => this.fail(error),
    });
    this.surface.render(
      createElement(NavigationRoot, {
        initial: element,
        controls: this.navigation,
        onStackChange: (depth) => {
          this.depth = depth;
        },
      }),
    );
  }

  unmount() {
    this.surface?.unmount();
    this.surface = null;
  }
}

function startSession(message) {
  const { sessionId, entry, mode } = message;
  setCurrentSession(sessionId);
  const session = new Session(sessionId, entry, mode);
  sessions.set(sessionId, session);
  try {
    const loader = createModuleLoader(entry, shims);
    const moduleExports = loader.load(entry);
    const main = moduleExports?.default ?? moduleExports;
    const launchProps = {
      launchType: "userInitiated",
      arguments: {},
      ...(message.context ?? {}),
    };
    if (mode === "no-view") {
      if (typeof main !== "function") {
        throw new Error("a no-view command must default-export a function");
      }
      Promise.resolve(main(launchProps)).then(
        () => {
          send({ type: "finished", sessionId });
          sessions.delete(sessionId);
        },
        (error) => session.fail(error),
      );
      return;
    }
    if (typeof main !== "function") {
      throw new Error("a view command must default-export a component");
    }
    session.mount(createElement(main, launchProps));
  } catch (error) {
    session.fail(error);
  }
}

function dispatch(message) {
  const session = sessions.get(message.sessionId);
  if (!session?.surface) return;
  setCurrentSession(message.sessionId);
  try {
    session.surface.dispatch(message.handlerId, message.args ?? []);
  } catch (error) {
    session.fail(error);
  }
}

function stopSession(message) {
  const session = sessions.get(message.sessionId);
  if (!session) return;
  session.unmount();
  sessions.delete(message.sessionId);
  rejectAll("session stopped");
}

function popNavigation(message) {
  const session = sessions.get(message.sessionId);
  if (!session || session.depth <= 1) return;
  session.navigation.pop?.();
}

function handle(message) {
  switch (message.type) {
    case "boot":
      bootConfig = message.config ?? {};
      send({ type: "ready", nodeVersion: process.version, config: bootConfig });
      break;
    case "start":
      startSession(message);
      break;
    case "dispatch":
      dispatch(message);
      break;
    case "hostResult":
      settle(message.callId, message.ok, message.value, message.error);
      break;
    case "popNavigation":
      popNavigation(message);
      break;
    case "stop":
      stopSession(message);
      break;
    case "shutdown":
      process.exit(0);
      break;
    default:
      break;
  }
}

function attributeFailure(error) {
  if (sessions.size === 1) {
    const [session] = sessions.values();
    session.fail(error);
    return;
  }
  process.stderr.write(`${describe(error)}\n`);
}

process.on("uncaughtException", attributeFailure);
process.on("unhandledRejection", attributeFailure);

const lines = readline.createInterface({ input: process.stdin });
lines.on("line", (line) => {
  if (line.trim() === "") return;
  let message;
  try {
    message = JSON.parse(line);
  } catch {
    return;
  }
  try {
    handle(message);
  } catch (error) {
    attributeFailure(error);
  }
});
