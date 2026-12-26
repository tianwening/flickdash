import { Component, type ErrorInfo, type ReactNode } from "react";

import { t } from "../i18n/i18n";
import { Button } from "./ui/button";

export type ErrorBoundaryScope = "root" | "view" | "settings";

interface ErrorBoundaryProps {
  scope: ErrorBoundaryScope;
  /** When this key changes, a caught error is cleared automatically. */
  resetKey?: string | number;
  /** Optional custom handler invoked when the user clicks retry. */
  onReset?: () => void;
  /** Optional custom fallback (e.g. `null` for non-essential overlays so SearchBar stays intact). */
  fallback?: ReactNode;
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
  prevResetKey: string | number | undefined;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  constructor(props: ErrorBoundaryProps) {
    super(props);
    this.state = { hasError: false, prevResetKey: props.resetKey };
  }

  static getDerivedStateFromError(): Partial<ErrorBoundaryState> {
    return { hasError: true };
  }

  static getDerivedStateFromProps(
    props: ErrorBoundaryProps,
    state: ErrorBoundaryState,
  ): Partial<ErrorBoundaryState> | null {
    if (props.resetKey !== state.prevResetKey) {
      return {
        hasError: props.resetKey !== undefined ? false : state.hasError,
        prevResetKey: props.resetKey,
      };
    }
    return null;
  }

  componentDidCatch(_error: Error, _info: ErrorInfo) {
    // Intentionally omit raw error payloads so user content never reaches logs.
  }

  private handleReset = () => {
    if (this.props.onReset) {
      this.props.onReset();
    }
    if (this.props.scope === "root") {
      window.location.reload();
      return;
    }
    this.setState({ hasError: false });
  };

  render() {
    if (!this.state.hasError) {
      return this.props.children;
    }
    if (this.props.fallback !== undefined) {
      return this.props.fallback;
    }

    const isRoot = this.props.scope === "root";
    const titleKey = isRoot
      ? "errorBoundary.root.title"
      : this.props.scope === "settings"
        ? "errorBoundary.settings.title"
        : "errorBoundary.view.title";
    const hintKey = isRoot
      ? "errorBoundary.root.hint"
      : "errorBoundary.view.hint";
    const actionKey = isRoot ? "errorBoundary.reload" : "errorBoundary.retry";

    return (
      <div
        className={
          isRoot
            ? "empty h-full rounded-[28px] border border-border bg-background"
            : "empty"
        }
        role="alert"
      >
        <div className="empty-title">{t(titleKey)}</div>
        <div className="empty-hint">{t(hintKey)}</div>
        <Button type="button" variant="secondary" size="sm" onClick={this.handleReset}>
          {t(actionKey)}
        </Button>
      </div>
    );
  }
}
