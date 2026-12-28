import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, t } from "../i18n/i18n";
import { clipPrivacyGet, clipPrivacySet, fileRootsAdd, fileRootsList, fileRootsRemove, toolsStatus } from "../ipc";
import type { ToastStyle } from "../launcher/toasts";
import { configFromSnapshot, policyFromConfig, privacyWriteQueue, type PrivacyPolicyConfig } from "../settings/privacyPolicy";
import type { ClipboardPolicy } from "../types";

export function usePrivacySettings(section: string, notify: (message: string, style?: ToastStyle) => void) {
  const [privacy, setPrivacy] = useState<PrivacyPolicyConfig | null>(null);
  const [privacyError, setPrivacyError] = useState("");
  const [filesTruncated, setFilesTruncated] = useState(false);
  const base = useRef<ClipboardPolicy | null>(null);
  const revision = useRef(0);
  const enqueue = useRef(privacyWriteQueue()).current;

  const loadPrivacy = useCallback(async () => {
    const current = ++revision.current;
    try {
      const [snapshot, roots, status] = await enqueue(() => Promise.all([
        clipPrivacyGet(), fileRootsList(), toolsStatus().catch(() => null),
      ]));
      if (current !== revision.current) return;
      base.current = snapshot.policy;
      setPrivacy(configFromSnapshot(snapshot, roots));
      setFilesTruncated(Boolean(status?.truncated));
      setPrivacyError("");
    } catch (failure) {
      if (current === revision.current) setPrivacyError(errorMessage(failure));
    }
  }, [enqueue]);

  useEffect(() => {
    if (section === "clipboard" || section === "files") void loadPrivacy();
  }, [loadPrivacy, section]);

  const updateClipboardPrivacy = useCallback(async (next: PrivacyPolicyConfig) => {
    if (!base.current) return;
    const current = ++revision.current;
    setPrivacy(next);
    setPrivacyError("");
    try {
      const snapshot = await enqueue(() => clipPrivacySet(policyFromConfig(next, base.current), next.paused));
      if (current !== revision.current) return;
      base.current = snapshot.policy;
      setPrivacy((old) => configFromSnapshot(snapshot, old?.authorizedRoots));
    } catch (failure) {
      if (current !== revision.current) return;
      await loadPrivacy();
      setPrivacyError(errorMessage(failure));
    }
  }, [enqueue, loadPrivacy]);

  const changeRoot = useCallback(async (root: string, add: boolean) => {
    try {
      const roots = await enqueue(() => (add ? fileRootsAdd(root) : fileRootsRemove(root)));
      setPrivacy((old) => old ? { ...old, authorizedRoots: roots } : old);
      setPrivacyError("");
      if (add) notify(t("settings.toast.rootAuthorized"), "success");
      const status = await toolsStatus().catch(() => null);
      if (status) setFilesTruncated(Boolean(status.truncated));
    } catch (failure) {
      setPrivacyError(errorMessage(failure));
    }
  }, [enqueue, notify]);

  return {
    privacy, privacyError, filesTruncated, updateClipboardPrivacy,
    authorizeRoot: (root: string) => changeRoot(root, true),
    revokeRoot: (root: string) => changeRoot(root, false),
  };
}
