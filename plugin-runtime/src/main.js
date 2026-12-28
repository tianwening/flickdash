import { createFlickdashApi } from "./flickdash.js";
import readline from "node:readline";
import { createElement } from "react";
import * as React from "react";
import * as JSXRuntime from "react/jsx-runtime";

import { NavigationRoot, createEnvironment, runWithEnvironment } from "./api.js";
import * as raycastApi from "./api.js";
import * as raycastUtils from "./utils.js";
import { createFormState, setCurrentForm } from "./forms.js";
import {
  SessionStoppedError,
  beginSession,
  endSession,
  rejectAll,
  runInSession,
  send,
  settle,
} from "./host.js";
import { packageContext } from "./icons.js";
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
  "@raycast/utils": raycastUtils,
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
  constructor(id, entry, mode, message) {
    this.id = id;
    this.entry = entry;
    this.mode = mode;
    this.context = beginSession(id);
    this.surface = null;
    this.navigation = {};
    this.depth = 1;
    this.stopped = false;
    // Where the plugin lives. An icon may only point inside it, so the tree the
    // host validates never carries a path the host did not judge.
    this.assets = packageContext(entry);
    this.environment = createEnvironment({
      paths: {
        assetsPath: this.assets.assetsPath ?? "",
        extensionPath: this.assets.packageDir ?? "",
        supportPath: this.assets.packageDir ?? "",
      },
      context: {
        appearance: message.context?.appearance,
        commandName: message.context?.commandName,
        commandMode: message.context?.commandMode ?? mode,
        launchType: message.context?.launchType ?? "userInitiated",
        extensionName: message.context?.extension ?? "",
        extensionVersion: message.context?.extensionVersion,
        locale: message.context?.locale,
      },
    });
    //! Values, refusals and secret fields of the form this session shows.
    this.form = createFormState();
  }

  fail(error) {
    // A session that was stopped on purpose must not report a failure: the host
    // already dropped it, and the rejection of its own pending calls is the
    // expected end of its life.
    if (this.stopped) return;
    this.stopped = true;
    endSession(this.context);
    rejectAll(this.id, "error.plugin.session_stopped");
    send({ type: "failed", sessionId: this.id, message: describe(error) });
    sessions.delete(this.id);
  }

  mount(element) {
    setCurrentForm(this.form);
    this.surface = new Surface({
      onTree: (tree) => send({ type: "render", sessionId: this.id, tree }),
      onError: (error) => this.fail(error),
      assets: this.assets,
      form: this.form,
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
    this.stopped = true;
    endSession(this.context);
    this.surface?.unmount();
    this.surface = null;
  }
}

function runSession(session, callback) {
  return runWithEnvironment(session.environment, () =>
    runInSession(session.context, callback),
  );
}

function startSession(message) {
  const { sessionId, entry, mode } = message;
  // A host message that cannot name a session or an entry is dropped instead of
  // registering a session under `undefined`, which would report a failure
  // without a `sessionId` the host could attribute it to.
  if (typeof sessionId !== "string" || sessionId === "") return;
  if (typeof entry !== "string" || entry === "") return;
  const session = new Session(sessionId, entry, mode, message);
  sessions.set(sessionId, session);
  runSession(session, () => {
    try {
    const input = message.preferences ?? message.context?.preferences;
    const preferences = input && typeof input === "object" && !Array.isArray(input) ? input : {};
    const getPreferenceValues = () => raycastApi.getPreferenceValues(preferences);
    const loader = createModuleLoader(entry, {
      ...shims,
      "@flickdash/api": createFlickdashApi(getPreferenceValues, session.environment),
      "@raycast/api": { ...raycastApi, getPreferenceValues },
    });
    const moduleExports = loader.load(entry);
    const main = moduleExports?.default ?? moduleExports;
    const launchProps = {
      launchType: "userInitiated",
      arguments: {},
      ...(message.context ?? {}),
      preferences: getPreferenceValues(),
    };
    if (mode === "no-view") {
      if (typeof main !== "function") {
        throw new Error("a no-view command must default-export a function");
      }
      Promise.resolve(main(launchProps)).then(
        () => {
          if (session.stopped) return;
          endSession(session.context);
          send({ type: "finished", sessionId });
          if (sessions.get(sessionId) === session) sessions.delete(sessionId);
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
  });
}

function dispatch(message) {
  const session = sessions.get(message.sessionId);
  if (!session?.surface) return;
  // A malformed host message must not kill the session: the handler signature
  // is decided by the runtime, so anything but a list of arguments is ignored.
  if (message.args !== undefined && !Array.isArray(message.args)) return;
  if (typeof message.handlerId !== "string") return;
  setCurrentForm(session.form);
  runSession(session, () => {
    try {
      session.surface.dispatch(message.handlerId, message.args ?? []);
    } catch (error) {
      session.fail(error);
    }
  });
}

function stopSession(message) {
  const session = sessions.get(message.sessionId);
  if (!session) return;
  session.unmount();
  // The values of an ended session are gone with it: a later session of the same
  // plugin starts from its own defaults, and a draft cannot outlive its screen.
  session.form.reset();
  sessions.delete(message.sessionId);
  rejectAll(message.sessionId, "error.plugin.session_stopped");
}

function popNavigation(message) {
  const session = sessions.get(message.sessionId);
  if (!session || session.depth <= 1) return;
  setCurrentForm(session.form);
  runSession(session, () => {
    session.navigation.pop?.();
  });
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
      settle(message.callId, message.ok, message.value, message.error, message.sessionId);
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
  // Stopping a session rejects the calls it left open. A plugin that did not
  // guard its own promise surfaces that as an unhandled rejection, which is the
  // expected end of a stopped session and never the failure of another one.
  if (error instanceof SessionStoppedError) return;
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
