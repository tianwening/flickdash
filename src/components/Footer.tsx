interface FooterProps {
  mode: "root" | "plugin" | "settings";
  settingsHint: string;
  status: string;
}

/** The hints at the bottom of the panel. */
export function Footer({ mode, settingsHint, status }: FooterProps) {
  return (
    <div className="footer">
      <span>
        <kbd>↑</kbd>
        <kbd>↓</kbd> 选择
      </span>
      <span>
        <kbd>↵</kbd> {mode === "plugin" ? "执行" : "打开"}
      </span>
      <span>
        <kbd>esc</kbd> {mode === "plugin" ? "返回" : "收起"}
      </span>
      <span>
        <kbd>{settingsHint}</kbd> 设置
      </span>
      {status ? <span className="status">{status}</span> : null}
    </div>
  );
}
