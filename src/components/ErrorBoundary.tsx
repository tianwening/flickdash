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
  children: ReactNode;
}

interface ErrorBoundaryState {
  hasError: boolean;
}

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { hasError: false };

  static getDerivedStateFromError(): ErrorBoundaryState {
    return { hasError: true };
  }

  componentDidCatch(_error: Error, _info: ErrorInfo) {
    // Intentionally omit raw error payloads so user content never reaches logs.
  }

  componentDidUpdate(prevProps: ErrorBoundaryProps) {
    if (
      this.state.hasError &&
      this.props.resetKey !== undefined &&
      this.props.resetKey !== prevProps.resetKey
    ) {
      this.setState({ hasError: false });
    }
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
      <div className="empty" role="alert">
        <div className="empty-title">{t(titleKey)}</div>
        <div className="empty-hint">{t(hintKey)}</div>
        <Button type="button" variant="secondary" size="sm" onClick={this.handleReset}>
          {t(actionKey)}
        </Button>
      </div>
    );
  }
}
