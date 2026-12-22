# `@raycast/utils` 逐项能力对照

对照依据为 `plugin-runtime/src/utils.js` 与 `plugin-runtime/test/utils-compat.test.mjs`。均为本仓库自写轻量契约，未引入外部 `@raycast/utils` 包。

| `@raycast/utils` API | Flickdash 状态 | 说明 |
| --- | --- | --- |
| `Cache` / `CacheStore` | 已支持 | 进程内存缓存，支持 TTL 过期、键/全局订阅与退订、键长度与值大小上限校验 |
| `useCachedState` | 已支持 | 基于 React 19 `useSyncExternalStore` 与 `Cache` 订阅同步 |
| `useCachedPromise` | 已支持 | 支持缓存命中去重、TTL 失效、`AbortSignal` 取消，卸载时自动中止且不缓存过期结果 |
| `useFetch` | 部分 | 不允许插件自行联网；仅在宿主注入 `fetcher` 时执行并支持 `AbortSignal` 取消，否则以可读错误拒绝 |
| `useForm` / `createFormController` | 已支持 | 维护初始值、设值、校验、错误映射、`isDirty` 脏状态与 `reset` 重置 |
| `useExec` | 部分 | 只接受命令 ID（不拼接 Shell 字符串），通过宿主 `System.runCommand` 分派并支持取消 |
| `showFailureToast` | 已支持 | 仅传递错误 `title` / `message`（不透传堆栈），通过可注入 `setToastSink` 输出 |
| `useAI` / `AI.useAI` | 拒绝 | 返回可读错误并拒绝 `revalidate`，不联网、不伪造模型输出 |
| `AbortError` / `InvalidCacheKeyError` | 已支持 | 取消与非法键的显式错误类型 |
