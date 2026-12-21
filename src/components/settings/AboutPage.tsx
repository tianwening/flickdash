import { formatShortcut } from "../../settings";
import type { Diagnostics } from "../../types";

interface Props {
  platform: string;
  diagnosticsInfo: Diagnostics | null;
  defaultHotkey: string;
}

export function AboutPage({
  platform,
  diagnosticsInfo,
  defaultHotkey,
}: Props) {
  return (
    <section className="settings-section">
      <h2>Flickdash</h2>
      <dl className="about-grid">
        <dt>版本</dt>
        <dd>{diagnosticsInfo?.version ?? "0.1.0"}</dd>
        <dt>平台</dt>
        <dd>{diagnosticsInfo?.platform ?? platform}</dd>
        <dt>已索引命令</dt>
        <dd>{diagnosticsInfo?.indexSize ?? "—"}</dd>
        <dt>插件目录</dt>
        <dd className="about-path">{diagnosticsInfo?.pluginDir ?? "—"}</dd>
        <dt>插件运行时</dt>
        <dd>{diagnosticsInfo?.runtimeExists ? "已就绪" : "未找到"}</dd>
        <dt>最近呼出延迟</dt>
        <dd>
          {diagnosticsInfo?.lastReadyMs != null
            ? `${diagnosticsInfo.lastReadyMs.toFixed(1)} ms`
            : "尚无样本"}
          {diagnosticsInfo?.readyFailures ? `（失败 ${diagnosticsInfo.readyFailures} 次）` : ""}
        </dd>
      </dl>
      <p className="settings-note">
        默认快捷键 {formatShortcut(defaultHotkey, platform)}。数据保存在本机，插件按需启动。
      </p>
    </section>
  );
}
