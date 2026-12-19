import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

import type { Activation, Diagnostics, SearchResult } from "./types";

export const search = (query: string): Promise<SearchResult[]> =>
  invoke<SearchResult[]>("search", { query });

export const activate = (commandId: string): Promise<Activation> =>
  invoke<Activation>("activate", { commandId });

export const hideWindow = (): Promise<void> => invoke<void>("hide");

export const rescan = (): Promise<number> => invoke<number>("rescan");

export const diagnostics = (): Promise<Diagnostics> => invoke<Diagnostics>("diagnostics");

export const pluginDispatch = (
  sessionId: string,
  handlerId: string,
  args: unknown[],
): Promise<void> => invoke<void>("plugin_dispatch", { sessionId, handlerId, args });

export const pluginPop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_pop", { sessionId });

export const pluginStop = (sessionId: string): Promise<void> =>
  invoke<void>("plugin_stop", { sessionId });

export const onEvent = <T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> =>
  listen<T>(name, (event) => handler(event.payload));
