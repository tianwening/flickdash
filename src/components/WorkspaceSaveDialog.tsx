import * as Dialog from "@radix-ui/react-dialog";
import { useEffect, useRef, useState } from "react";
import { errorMessage, useI18n } from "../i18n/i18n";
import { isShortcutComposing } from "../interaction/contract";
import { workspaceSave, type WorkspaceView } from "../ipc";
import { Button } from "./ui/button";

interface WorkspaceSaveDialogProps {
  onSaved: (workspace: WorkspaceView) => void;
  onClose: () => void;
}

export function WorkspaceSaveDialog({ onSaved, onClose }: WorkspaceSaveDialogProps) {
  const { t } = useI18n();
  const [name, setName] = useState("");
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const inFlight = useRef(false);
  const composing = useRef(false);

  const submit = () => {
    if (!name.trim() || inFlight.current || composing.current) return;
    inFlight.current = true;
    setSaving(true);
    setError("");
    void workspaceSave(name.trim()).then(onSaved).catch((failure: unknown) => {
      setError(errorMessage(failure));
    }).finally(() => {
      inFlight.current = false;
      setSaving(false);
    });
  };

  // The launcher shortcut layer is disabled while this dialog is open, but the
  // browser does not run implicit form submission for ⌘/Ctrl+Enter. Handle it
  // here so the save hotkey matches the quicklink editor.
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.isComposing || composing.current) return;
      if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) {
        event.preventDefault();
        event.stopPropagation();
        submit();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  });

  return (
    <Dialog.Root open onOpenChange={(open) => { if (!open && !inFlight.current) onClose(); }}>
      <Dialog.Portal>
        <Dialog.Overlay className="fixed inset-0 z-50 bg-black/40 backdrop-blur-xs" />
        <Dialog.Content
          aria-describedby={undefined}
          className="fixed top-1/2 left-1/2 z-50 w-[min(400px,calc(100%-32px))] -translate-x-1/2 -translate-y-1/2 rounded-[14px] border border-border-strong bg-background p-5 shadow-2xl"
          onEscapeKeyDown={(event) => {
            if (composing.current || isShortcutComposing(event) || event.repeat || inFlight.current) event.preventDefault();
          }}
        >
          <Dialog.Title className="m-0 text-[15px] font-semibold">
            {t("desktop.workspaces.save")}
          </Dialog.Title>
          <form
            className="mt-4"
            onSubmit={(event) => {
              event.preventDefault();
              submit();
            }}
          >
            <label className="block text-[12px] text-muted-foreground">
              {t("desktop.workspaces.name")}
              <input
                className="mt-1.5 block w-full rounded-md border border-border bg-background px-2.5 py-2 text-[13px] text-foreground focus-visible:ring-2 focus-visible:ring-primary/40 focus-visible:outline-none"
                value={name}
                onChange={(event) => setName(event.target.value)}
                onCompositionStart={() => { composing.current = true; }}
                onCompositionEnd={() => { composing.current = false; }}
                onKeyDown={(event) => {
                  if (event.key === "Enter" && (composing.current || isShortcutComposing(event.nativeEvent) || event.repeat)) {
                    event.preventDefault();
                  }
                }}
                disabled={saving}
              />
            </label>
            {error ? <p role="alert" className="mt-2 text-[12px] text-destructive">{error}</p> : null}
            <div className="mt-4 flex justify-end gap-2">
              <Button type="button" variant="outline" onClick={onClose} disabled={saving}>
                {t("common.cancel")}
              </Button>
              <Button type="submit" disabled={saving || !name.trim()}>
                {t("common.save")}
              </Button>
            </div>
          </form>
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
  );
}
