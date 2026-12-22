interface FooterProps {
  mode: string;
  settingsHint: string;
  status: string;
  /** The modifier of the platform, so the subview hints read like its keys. */
  modifier?: string;
}

/** The hints at the bottom of the panel. */
export function Footer({ mode, settingsHint, status, modifier = "⌘" }: FooterProps) {
  // A subview keeps its own rows: Enter does something else there, and the
  // clipboard page has two shortcuts the root list does not.
  if (mode === "clipboard") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> 选择
        </span>
        <span>
          <kbd>↵</kbd> 恢复
        </span>
        <span>
          <kbd>{modifier}P</kbd> 置顶
        </span>
        <span>
          <kbd>{modifier}⌫</kbd> 移除
        </span>
        <span>
          <kbd>esc</kbd> 返回
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "files") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> 选择
        </span>
        <span>
          <kbd>↵</kbd> 查看路径
        </span>
        <span>
          <kbd>esc</kbd> 返回
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "snippets") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> 选择
        </span>
        <span>
          <kbd>↵</kbd> 预览展开
        </span>
        <span>
          <kbd>esc</kbd> 返回
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
  if (mode === "window-layout") {
    return (
      <div className="footer">
        <span>
          <kbd>↑</kbd>
          <kbd>↓</kbd> 选择
        </span>
        <span>
          <kbd>↵</kbd> 模拟预览
        </span>
        <span>
          <kbd>esc</kbd> 返回
        </span>
        {status ? <span className="status">{status}</span> : null}
      </div>
    );
  }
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
