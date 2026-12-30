# 文件搜索分页与索引扩容设计

状态：已实现（2026-12-30）。2026-12-30 制定，同日查询路径与冷唤醒收口后完成实施前复评，随后完成核心槽位排名、租约游标、文件子页与主页「查看全部文件」接入及自动化/合成性能验证。适用于文件子页与主页「查看全部文件」的完整结果分页；主页 8 条文件预览、正文搜索（Spotlight / Windows Search）与截图搜索不在本文范围。`DEFAULT_MAX_ENTRIES = 100_000` 在分页落地后仍保持不变，待第 7 节扩容数据后再单独决定。

## 实施结果（2026-12-30）

### 落地内容

- **核心只排名不物化（`src-tauri/crates/core/src/files.rs`）**：
  - 公开 `FileIndex::entry_at_slot`，供单页物化使用；现有 `search` / `recent_matching` 保留给预览与其它调用。
  - 新增 `FileIndex::search_slots_cancellable`：对完整过滤结果按现有评分/排序规则排名后只返回 `Vec<u32>` 槽位，保留非连续模糊命中，不走 `limit < total` 的 trigram 有限预览路径；每 1,024 个候选检查取消。
  - 新增 `FileIndex::recent_slots_cancellable`：返回完整最近排序（修改时间倒序、深度升序、路径稳定序）的槽位；新增与旧完整搜索/最近排序逐项一致的等价测试、非连续模糊命中与取消测试。
- **分页租约与游标（新增 `src-tauri/src/file_paging.rs`）**：
  - 常量：`DEFAULT_PAGE_LIMIT = 100`、`MAX_PAGE_LIMIT = 200`、`MAX_ACTIVE_LEASES = 2`、`LEASE_TTL = 30s`；游标格式 `v1.<lease_id>.<offset>`，不透明且进程内有效。
  - 租约固定 `Arc<FileIndex>`、revision、`PageSpec { query, sensitivity, scope, filter_key }` 与完整排序槽位 `Vec<u32>`；LRU 淘汰、TTL 过期、游标格式错误或条件不匹配统一返回 `PageLookup::Stale`。
  - 首屏一次排名后最多创建一页数据量之外的租约（结果不足一页不建租约）；后续页仅校验、按 offset 切片并物化当前页；租约释放时释放对应旧快照引用。
- **IPC 协议（`src-tauri/src/tools.rs`、`src/ipc.ts`）**：
  - `file_search` 返回 `FileSearchPage { rows, total, nextCursor, revision, stale }`；新增 `cursor`、`limit` 参数，`limit` 默认 100 并钳制 1–200。
  - `home=preview` 保持 8 条、`total = null`、无游标且不建租约；`home` 存在且查询为空返回空页；文件子页与 `home=all` 走分页。
  - `RecentFileFilter` 在空查询与查询词两条路径都先于排名生效，`total` 为完整过滤后数量；分页路径全量扫描沿用 `file_search_generation` 取消、`begin_use` / `cancel_doze` 协作。
  - 直路径保持原有 `resolve_direct_path` 语义（文件/前缀命中及目录子项列举，主页预览最多 8 条），返回解析结果、`total = rows.len()`、`nextCursor = null`、不建租约；不按设计稿早先假设收敛为单行，避免改变既有直路径行为。
- **前端分页（`src/lib/filePaging.ts`、`src/hooks/useLauncher.ts`、`src/components/FileSearch.tsx`、`src/components/ResultList.tsx`、`src/App.tsx`）**：
  - 常量：`FILE_PAGE_SIZE = 100`、`FILE_PREFETCH_ROWS = 40`、`FILE_PREFETCH_PX = 480`；工具函数负责显示安全/去重追加、stale 判定、底部距离与预取条件。
  - 文件子页改为累积分页状态（`fileNextCursor` / `fileTotal` / `fileLoadingMore` / `fileLoadMoreError`）；查询、筛选或视图切换废弃旧会话并清空累积页；`stale` 自动从第一页重试一次，续页失败保留已加载行并支持同游标重试。
  - 文件类型筛选统一传后端并移除分页列表的前端二次模糊匹配；分页行只做 `partitionRows` / `isDisplayable` / 安全路径与去重检查；正文搜索与非分页调用继续走既有 `visibleRows`。
  - 文件子页与主页「查看全部文件」共用同一分页协议；接近末尾（剩余 ≤ 40 行或距底 ≤ 480 px）触发预取；追加页不重置滚动；主页首次展开显示加载提示，失败保留已有行并提供重试。
  - 新增双语文案 `files.page.loading`、`files.page.retry` 与 `files.page.count`（页尾显示「已加载 {loaded} / {total} 条」/ “Loaded {loaded} of {total}”）；列表加载状态不计入可选择行，`aria-setsize` 在分页模式使用 `total`。
- **极宽短查询首屏并行排名（同日优化，`src-tauri/crates/core/src/files.rs`、`src-tauri/src/tools.rs`）**：
  - `Hit` 改为 `Copy` 并缓存 `depth: u32`；`search_slots_cancellable` 与 `paged_file_slots` 的 `cancelled` / `matches` 增加 `+ Sync`。
  - 候选数 `>= 16_384` 时按 `std::thread::scope`（最多 8 线程）分片扫描 + 局部排序 + `merge_sorted_hit_chunks` 归并，支持 `AtomicBool` 协作取消；扫描内先判 64 位字符 Bloom `char_filter` 再判 `is_live`，每 1,024 槽位检查取消（`is_multiple_of(1024)`）。
  - 新增单测 `parallel_slot_ranking_matches_single_pass_search`（18,000 条目，`"a"` 与取消一致）。

### 合成性能实测（2026-12-30，Apple M1 Pro / macOS 27.3 / Release）

口径：100,000 条合成索引，`cargo run -p flickdash-core --example file_paging_bench --release --offline` 三轮；包含完整过滤排名 + 首屏 100 行物化与近似 `FileSearchPage` JSON 序列化，**不含 Tauri IPC、WebView 渲染与真实文件系统**。复现命令与数据见 `src-tauri/crates/core/examples/file_paging_bench.rs`。

| 指标 | 并行前（三轮） | 并行后无干扰（R3 / R4） |
| --- | --- | --- |
| 索引估算 / 100k 槽位 | `18,603,686 B` / `400,000 B`（`Vec<u32>`） | 同左 |
| 单页 100 行序列化载荷 | `19,440–19,762 B`（约 19 KB，远低于 256 KB 目标） | 同左 |
| 空查询最近首屏 P50 / P95 | `13.46/14.48`、`11.82/12.38`、`11.88/12.66 ms` | `12.78/13.24`、`12.83/12.98 ms` |
| 查询 `report`（6,250 命中）首屏 P50 / P95 | `32.30/38.55`、`34.27/43.45`、`27.12/29.05 ms` | **`7.66/9.43`、`8.23/9.18 ms`** |
| 查询 `worker`（6,250 命中）首屏 P50 / P95 | `8.32/12.27`、`8.28/11.05`、`7.32/7.53 ms` | **`2.44/2.70`、`2.25/3.01 ms`** |
| 查询 `a`（58,750 命中）首屏 P50 / P95 | `38.87/42.43`、`47.21/90.25`、`31.46/39.44 ms` | **`12.55/14.30`、`16.06/43.41 ms`** |
| 续页（4 个 offset 切片 + 100 行物化 + 序列化）P50 / P95 | `0.03/0.03`、`0.04/0.04`、`0.03/0.03 ms` | `0.03/0.04`、`0.03/0.03 ms` |
| 连续翻 20 页（2,000 行）总耗时 / 单页 P50 / P95 | `0.58`、`0.63`、`0.58 ms` / 均为 `0.03 ms` | `0.61`、`0.62 ms` / 均为 `0.03 ms` |

结论：分页把后续页稳定到 **0.03–0.04 ms** 量级，单页载荷固定约 19 KB；接入并行槽位排名后，100k 下 `report`、`worker`、`a` 首屏约提速 **2.5–4×**，无干扰两轮 P95 均低于 50 ms（`a` 14.30 / 43.41 ms，并发编译负载下 R1/R2 为 31.03 / 49.93 ms）。以上不含 IPC 与 WebView，也不能替代真实目录与 Windows 实测。

### 扩容基准（100k / 200k / 300k，2026-12-30）

口径：`file_paging_bench <N>` 与 `cold_wake_bench <N>`（新增可选条数参数，默认 100,000）配合 `/usr/bin/time -l` 依次在 Release 下单次运行。

| 规模 | 索引估算 / 槽位 | 分页基准峰值 RSS | 冷唤醒基准峰值 RSS* | 快照体积 / 写入 | 冷唤醒（快照 vs SQLite P50/P95） | 空查询首屏 P50/P95 | `report` P50/P95 | `worker` P50/P95 | `a` P50/P95 | 续页 P50/P95 | 20 页总计 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 100k | 18.60 / 0.40 MB | 89.4 MiB | 218.6 MiB | 19.82 MB / 41.4 ms | 35.3/61.1 vs 324.3/407.3 ms | 13.09 / 14.77 ms | 7.90 / 11.13 ms | 2.22 / 3.17 ms | 11.06 / 12.98 ms | 0.03 / 0.04 ms | 0.86 ms |
| 200k | 37.17 / 0.80 MB | 190.0 MiB | 400.7 MiB | 39.73 MB / 97.0 ms | 73.6/87.2 vs 673.4/821.3 ms | 43.90 / 60.33 ms | 15.36 / 18.26 ms | 4.36 / 5.89 ms | 41.21 / 198.34 ms | 0.04 / 0.06 ms | 0.87 ms |
| 300k | 55.74 / 1.20 MB | 324.6 MiB | 523.0 MiB | 59.65 MB / 142.1 ms | 159.5/365.7 vs 1489.1/1743.6 ms | 72.97 / 85.53 ms | 19.96 / 26.21 ms | 9.31 / 9.95 ms | 62.25 / 87.03 ms | 0.05 / 0.05 ms | 0.59 ms |

\*注：`cold_wake_bench` 在同一进程中同时持有原始 `FileEntry`、保存用索引、SQLite 加载向量、重建索引与快照索引，RSS 显著高于应用稳态（应用稳态为 1 份活跃 `Arc<FileIndex>` + 最多 2 个租约固定旧快照）。

扩容决策：**维持 `DEFAULT_MAX_ENTRIES = 100_000` 不变**。100k 下所有查询首屏均 ≤ 15 ms P95，但 200k 起空查询最近排序（60.33 ms P95）与极宽单字符 `a`（198.34 ms P95）已突破 50 ms 目标，300k 下冷唤醒 P50 升至 159.5 ms、快照达 59.6 MB、`file_paging_bench` RSS 达 324.6 MiB。续页（0.03–0.05 ms）与单页载荷（~19.5 KB）在 100k→300k 完全平坦；后续如确需扩容至 200k+，前提是先优化 `recent_slots_cancellable`（并行或维护时间序）并验证真实应用 RSS。

### 自动化与待验

- **已通过（macOS 本机，2026-12-30）**：
  - `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1`：`flickdash` 200 通过 + 1 ignored、`browser-bridge` 19、`core` 517 + 集成 7/5/3、`geom` 10、`packages` 10、`platform` 256；首轮 `oauth_host` 一次偶发失败，单独与全量复跑均通过。
  - `cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`、`cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`、`node scripts/check-native-safety.mjs`。
  - `npm run check:all && npm run build`：前端 560 通过、IPC 162/162、i18n 1915 键对齐（2 locale）、CSS 330/350、lint / typecheck / contrast / SDK / CLI 全通过，生产构建通过。
  - 新增回归覆盖：槽位排名与旧完整搜索/最近排序逐项一致、并行槽位排名一致性与取消、非连续模糊命中、完整筛选分页等价、租约遍历/过期/LRU/快照释放/非法与条件不匹配游标、分页行显示安全与去重、预取触发、加载/失败重试 UI、文件和主页入口 mock。
- **待验 / 边界**：
  - 真实 WKWebView / Windows WebView2 UI 端到端（滚动跨 20 页、键盘跨页、快速键入取消、stale 重放、后台增量期间旧列表不跳行）。
  - Windows 主机构建与实测（本轮仅在 macOS 本机；Windows 平台代码未改，但共享 core/UI 需要复跑）。
  - 真实 10 万目录、外置卷 / 网络卷 / iCloud、长期内存与租约固定旧索引的真实应用 RSS 影响。
  - `DEFAULT_MAX_ENTRIES` 依据扩容基准维持 100,000；IPC/WebView 端到端开销需在真机验收确认。

相关约束：[长列表与搜索规范](LARGE_LISTS.md)、[交互系统](INTERACTION_SYSTEM.md)、[筛选菜单规范](FILTER_MENUS.md)。

## 实施前评估（2026-12-30 查询路径与冷唤醒收口后，历史记录）

**结论：仍然值得做，建议作为下一批文件搜索优先项；但它解决的是“完整列表传输、全量物化与前端状态规模”，不是冷唤醒，也不应顺带上调 10 万上限。**

依据（详见 [FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md](../FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md)）：

- 主页 8 条预览已不是瓶颈：100k 合成索引的预览查询 P95 为 0.12–17.80 ms，全部低于 20 ms 目标；因此分页不应改动预览链路或召回语义。
- 文件子页的完整召回仍明显重：100k 下完整查询 P50 为 30.98–45.92 ms，并一次物化 6,250–58,750 条 `FileEntry`；空查询完整列表需物化 100,000 条（33.92–35.62 ms P50）。当前 `file_search` 仍一次返回 `Vec<FileRow>`，10 万条约 19 MB IPC 载荷，前端还需累积全部行。
- 冷唤醒已从 SQLite 回退的 249–251 ms 降到二进制快照的 32.7–33.9 ms，不再是分页的首要收益点；100k 索引常驻估算 18,603,686 B（约 17.7 MiB），磁盘快照为 19,823,970 B（约 18.9 MiB）。
- 因此分页的直接收益是：单次 IPC 固定为单页（建议默认 100 行、上限 200 行），避免前端一次性持有/序列化 10 万行；后端只保存排序下标 `Vec<u32>`（100k 约 0.4 MB），后续页只切片物化；同时保留同轮浏览的一致快照语义。

实施时需要按本轮完成情况调整方案：

1. **核心先补“只排名、不物化”入口。** 现有 `FileIndex::search` / `recent_matching` 最终仍把命中全部转成 `FileEntry`/`RankedFile`。分页的第一次请求应直接在 `files.rs` 输出排序后的槽位下标（复用 `matches_prepared_score`、`compare_hits` 和 `recent_matching_cancellable` 的排序规则），避免为 58,750 条命中先构造全部对象；只有返回的一页才调用 `entry_at_slot` 与 `FileRow` 转换。这样首屏目标仍有希望保持 P95 ≤ 50 ms，后续页才能稳定低于 20 ms。
2. **取消语义沿用现有代次。** `Tools.file_search_generation` 已能让旧请求在候选扫描中退出；分页首屏计算应继续接受同一取消检查，游标续页不重新做全量扫描，只做租约校验与切片。
3. **租约保留 `Arc<FileIndex>`，不与快照文件混用。** 快照文件只负责冷唤醒；浏览租约固定的是内存索引 `Arc`。按本轮 100k 实测估算，每份额外快照约 17.7 MiB，租约上限 2 个的浏览期最坏多保留约 2 份旧索引（约 35 MiB），而不是旧的 27 MB 估算；仍需实现后看真实 RSS。
4. **筛选必须先于排名与分页。** 空查询 `RecentFileFilter` 与查询词路径都先在核心过滤，再产出租约下标；前端不再二次模糊匹配。实现顺序仍建议先文件子页，再主页“查看全部文件”，协议一次统一。
5. **维持 10 万上限。** 分页本身不能证明可安全扩容：按线性外推，300k 约 55.8 MiB 内存索引与 59.5 MiB 磁盘快照，且首屏全量排名仍为 O(n)。只有在分页落地后分别测 10 万 / 20 万 / 30 万的真实内存、冷唤醒、首屏和翻页，再单独决定是否上调。

建议优先级：先完成本轮真实 UI/真实大目录与 Windows 回归确认，再实施分页后端排名槽位 + 租约 + 文件子页/主页展开接入；分页完成后才抽取 10 万以上扩容数据。

## 1. 目标与非目标

目标：

1. 把文件搜索从「一次 IPC 返回完整结果」改为「带快照的游标分页」，使空查询、宽查询和单目录大列表都能用滚动与键盘完整遍历，单次 IPC 不再随索引总量线性膨胀（10 万条空查询目前约 19 MB）。
2. 保持现有排序与召回语义：文件子页仍要求模糊匹配完整召回（不能用预览的有限 trigram 快速路径替代）；空查询仍按修改时间倒序。
3. 同一轮浏览的每一页来自同一份不可变索引快照与同一组查询条件；后台增量更新不打断当前列表，新查询才使用最新索引。
4. 过滤、匹配、排序与分页由后端统一决定，前端只做显示安全检查、去重与渲染；显示与执行共用同一逻辑序列。
5. 为后续评估上调 10 万条上限建立可测条件：分页先把单次传输与单页耗时定住，再按实测决定内存、冷唤醒与上限；不因分页而默认提高上限。

非目标：

- 不改模糊匹配评分、排序规则、忽略规则、授权范围或敏感度语义。
- 不改主页 8 条预览预算、`resolve_direct_path` 直路径、正文搜索与截图搜索。
- 不引入独立索引 helper 进程；现有 10 万上限、空闲 5 分钟休眠与快照优先 / SQLite 回退冷唤醒继续沿用，等真实长期内存数据再评估。
- 不在分页同一批改动里上调 `DEFAULT_MAX_ENTRIES`。

## 2. 现状核对

| 层 | 现状 | 位置 |
| --- | --- | --- |
| IPC 命令 | `file_search` 返回整份 `Vec<FileRow>`；`home=preview` 限 8 条，`home=all` 与文件子页（无 `home`）为 `usize::MAX` | `src-tauri/src/tools.rs` |
| 空查询排序 | `recent_matching`：修改时间倒序、深度升序、路径升序；类型筛选已支持后端谓词 | `src-tauri/crates/core/src/files.rs`、`tools.rs` |
| 查询词排序 | `FileIndex::search`：精确命中优先，再按分数、深度、折叠名、路径；`limit < len` 且查询 ≥3 字符时走 trigram 有限快速路径，完整召回需 `limit == len` 走全量扫描 | `src-tauri/crates/core/src/files.rs` |
| 索引版本 | `file_index_revision` 在扫描发布、增量合并、改权时递增，但尚未进入文件搜索 IPC 响应 | `src-tauri/src/tools.rs` |
| 前端取数 | `fileSearch(...)` 一次拿 `FileRow[]`；文件子页直接 `setFileEntries(rows)` | `src/ipc.ts`、`src/hooks/useLauncher.ts` |
| 渲染 | 左侧列表已虚拟滚动，但数据是一次性全量，不是数据分页 | `src/components/FileSearch.tsx` |
| 过滤与匹配 | 空查询把类型筛选交给后端；非空查询由前端 `filteredFileEntries` 过滤，再由 `visibleRows` 二次做模糊匹配、安全校验与去重 | `src/hooks/useLauncher.ts`、`src/lib/fileSearchLogic.ts` |
| 截断提示 | 索引截断时已有 `files.notice.truncated` 文案与 `tools_status.truncated` | `src/locales/*.json`、`tools.rs` |

关键约束：`FileIndex::search` 的有限 `limit` 是**预览**语义，3 万条以上索引中可能只返回 trigram 候选；文件子页当前传 `limit = len` 才得到完整模糊召回。分页不能直接改成每页传 `limit = 100`，否则会静默漏掉非连续模糊命中。

## 3. 核心设计

数据流：

```text
(query, scope, 类型筛选)
   → 绑定一个索引快照租约（Arc<FileIndex> + revision）
   → 首次请求对完整过滤结果排名一次（不截断）
   → 只保留排序后的条目下标 Vec<u32>（total = 其长度）
   → 第 N 页按 cursor 中的 offset 切片并物化 FileRow[]（默认 100 条）
```

必须同时满足的不变量：

1. **快照一致**：一页响应携带该租约的索引版本；同一游标的后续页始终读取同一快照、同一查询词、同一敏感度和同一筛选条件，不因后台 FSEvents / USN 追更而换页或跳行。新查询或改权后才用最新快照。
2. **一次排名、逐页切片**：文件子页首次请求执行当前同等的完整过滤排名（等价于旧 `limit = len` 的召回与排序），按排序结果记录 `Vec<u32>`；后续页只做偏移切片与 `FileRow` 物化，不重复全量打分。空查询同理先得到完整筛选后的最近排序下标。10 万条下标约 400 KB，每个活跃租约还要保留一份被固定的 `Arc<FileIndex>`。
3. **筛选先于分页**：`RecentFileFilter`（目录 / 扩展名集合 / 排除集合）在排名前作用于空查询与查询词两条路径，分页序列即最终显示序列；不再先取全量再在前端过滤，否则页大小和 `total` 都会失真。
4. **失效即重来，不拼接**：游标失效（租约过期、被淘汰、与当前 query / 筛选 / 范围不匹配或格式非法）时返回 `stale: true`，不报错、不返回半页；前端丢弃已累积页并从第一页重来一次。禁止把不同快照的页拼在一起。
5. **预览与直路径保持原语义**：`home=preview` 继续走 8 条有限快速路径，单次返回且 `nextCursor = null`；直路径命中继续优先，返回单行且不建租约。两者都不做完整排名，不计算全量 `total`。
6. **单一匹配源**：分页模式的行已由后端按最终语义匹配与排序，前端不再对它二次模糊匹配（只保留 `isDisplayable`、安全路径/名称与去重校验）。既有 `visibleRows` 的二次匹配逻辑保留给正文搜索、注入列表与非分页调用，避免同时改多个调用方。

快照固定带来的代价与边界：

- 索引发布改为替换 `Arc<FileIndex>`；活跃租约持有旧 `Arc`，因此后台刷新期间最多同时驻留「当前索引 + 1 个被固定旧索引」。10 万条估算约 27.15 MB / 份，即浏览期间最坏约多占一份索引；分页查询本身另有约 0.4 MB 下标。
- 用租约上限（初始 2 个活跃租约，LRU 淘汰）与空闲 TTL（初始 30 秒）限制占用；过期或被淘汰后旧快照引用释放。窗口隐藏 5 分钟休眠与租约互不替代：休眠释放当前索引，租约仍按 TTL 释放旧快照；每次翻页都取消/推迟当前索引休眠。
- 背景更新不打断旧列表；用户改查询、改筛选或重新进入视图时自动使用新快照。

## 4. IPC 协议

继续使用单一命令 `file_search`，不再新增平行命令；所有调用方（主页预览、主页展开全部、文件子页）同步迁移到分页响应。

参数：

```ts
file_search({
  query: string;
  home?: "preview" | "all";
  // 文件类型筛选；分页模式下空查询与查询词都生效，语义沿用现有 RecentFileFilter
  recentFilter?: RecentFileFilter;
  cursor?: string; // 省略 = 第一页；不透明，前端不得解析或构造
  limit?: number;  // 默认 100，钳制到 1–200；home=preview 固定 8 并忽略
}): Promise<FileSearchPage>;
```

响应：

```ts
interface FileSearchPage {
  rows: FileRow[];
  /** 完整过滤结果总数；分页路径必有；preview 为 null（未计算全量）；直路径为解析结果行数 */
  total: number | null;
  /** null = 已是末页；preview 与直路径恒为 null */
  nextCursor: string | null;
  /** 该页读取的索引发布版本 */
  revision: number;
  /** true = 游标失效，前端应丢弃已累积页并从第一页重试一次 */
  stale: boolean;
}
```

行为：

- 无 `cursor`：按范围建租约并返回第一页；文件子页与非空查询的 `home=all` 建快照租约，`home=preview`、直路径与「`home` 存在但查询为空」的规则外情况不建。
- 带 `cursor`：校验游标版本、租约是否仍活跃、请求的 query / 筛选 / 范围 / 敏感度是否与租约绑定一致；通过后按 offset 切片并续期 `last_used`。offset 到达 `total` 时返回空尾页且 `nextCursor = null`（正常实现不应出现，仅防御）。
- 失效：租约不存在、已过期或被淘汰、游标语法错误或请求与租约不匹配时，返回 `rows: []`、`total: 0`、`nextCursor: null`、`revision = 当前版本`、`stale: true`。不新增用户可见错误码。
- 现有错误语义不变：读索引/授权失败仍返回 `error.files.*`（如 `error.files.index_unavailable`、`error.files.access_changed`）；若实现确需新错误码或文案，必须同步 `zh-CN.json` 与 `en-US.json`。
- 保留既有边界：`home` 存在且 `query.trim()` 为空时返回空页（主页不枚举整目录）；文件子页空查询返回最近文件分页。直路径沿用 `resolve_direct_path` 的既有结果（文件、前缀或目录子项，主页预览最多 8 条），返回 `total = rows.len()`、`nextCursor = null`、不建租约。
- 游标为进程内存在的租约 + offset 的版本化不透明串（建议 `v1.` 前缀），不落盘、不暴露给插件；后续可换内部编码而不改前端协议。

## 5. 后端实现

### 5.1 核心排序拆分

在 `flickdash_core::files` 中把「过滤 + 排名」与「截断 / 物化」拆开（已实现）：

- 查询词路径提供完整排名入口 `search_slots_cancellable`（接收名称/路径/是否目录的过滤谓词），返回按现有 `sort_ranked` 规则排序的条目下标 `Vec<u32>`；空查询提供 `recent_slots_cancellable` 返回同等语义的完整 `recent_matching` 排序下标。
- 现有 `FileIndex::search(query, sensitivity, limit)` 保留给预览快速路径与其它调用；新增入口的结果必须与「同快照下旧完整搜索（`limit = len`）+ 过滤」逐项一致，用回归测试锁住。
- 排序完成后租约只需保存 `Vec<u32>` 与 `total`；不保存 `Hit` / `positions` / `String`，`FileRow` 仅在响应一页时物化。

### 5.2 快照与租约

- `Tools` 中当前索引改为可廉价克隆的 `Arc<FileIndex>`；扫描或增量合并发布新 `Arc` 并递增 `file_index_revision`（现有版本号可直接用作 `revision`）。
- 新增内部租约注册表（已实现为独立私有模块 `src-tauri/src/file_paging.rs`，可脱离 Tauri 单测）：
  - 租约字段：`Arc<FileIndex>`、`revision`、`query`、敏感度、`recentFilter`、范围（文件子页 / 主页展开）、排序下标 `Vec<u32>`、`created_at` / `last_used`。
  - 上限 2 个活跃租约，LRU 淘汰；TTL 30 秒；常量集中定义，便于实测后调整。
  - 建租约与每次翻页都调用现有 `begin_use()` / `cancel_doze()`，与隐藏 5 分钟休眠协同；空闲 TTL 到期后即使窗口仍隐藏也会释放旧快照。
  - 查找与切片在锁外读取 `Arc` 快照，避免长时间持锁阻塞索引发布或其它搜索。
- 主页预览与直路径不创建租约；正文搜索、截图搜索继续使用现有路径与 `file_index_revision` 逻辑。

### 5.3 模块边界

- `flickdash_core::files`：纯排序与筛选，不依赖 Tauri，可单独测试。
- `src-tauri/src/file_paging.rs`（或 `tools.rs` 内私有模块）：租约、游标编解码、淘汰/过期与分页切片，只依赖快照与核心类型，可单测。
- `src-tauri/src/tools.rs`：`file_search` 命令、授权/直路径前置校验、取当前快照、调用注册表、维护 `Arc<FileIndex>` 与版本号。

## 6. 前端实现

- `src/ipc.ts`：更新 `file_search` 参数与 `FileSearchPage` 类型；三个调用点（预览、展开全部、文件子页）按同一响应结构处理。
- `src/lib/filePaging.ts`（新增）：集中 `FILE_PAGE_SIZE = 100`、`FILE_PREFETCH_ROWS = 40`、`FILE_PREFETCH_PX = 480`，以及安全/去重追加、stale 判定、底部距离与预取条件。
- `src/hooks/useLauncher.ts`：
  - 文件子页状态从单一 `fileEntries` 改为累积页：`fileEntries`、`fileNextCursor`、`fileTotal`、`fileRevision`、`filePrimaryLoading`、`fileLoadingMore`；
  - 同一会话只允许一个在途翻页请求；继续使用现有 `subviewSearchId` / `subviewRequest` 序号守卫，并增加会话标识，使晚到响应、旧查询响应、切出页面后的响应全部丢弃；
  - 接近已加载末尾（剩余 ≤ 40 行或虚拟窗口触底）时预取下一页；键盘移动到最后一条已加载行时立即触发预取，但按键本身不阻塞，下一批到达前不越过已加载序列；
  - 收到 `stale: true`（或 `revision` 变化说明会话已失配）时清空累积页、保留搜索词与焦点，自动从第一页重试一次；同一会话再次 stale 才进入现有错误展示，杜绝死循环；
  - 首屏失败沿用现有错误态；后续页失败保留已加载行并允许重试同一游标，不把已显示列表清空；
  - 查询词、筛选、范围或视图切换时废弃旧会话、旧页、旧 `total`、在途请求与待执行动作；筛选切换按长列表规范保留搜索词、回到首项，零结果清空选择；同条件刷新后若当前稳定路径仍在列表则按路径保持选择，否则钳制到合法项。
- 筛选统一移到后端：文件子页始终传 `recentFileFilter(fileKindFilter)`（去掉 `recentFileKind` 的空查询特例），并移除分页列表的 `filteredFileEntries` 前端过滤。
- 匹配单一来源：`FileSearch` 对后端分页结果跳过 `visibleRows` 的二次模糊匹配，只做安全路径/名称、`isDisplayable` 与去重；由 `useLauncher` 保证累积页无重复路径。`file_content_search` 与注入列表继续走原 `visibleRows`。
- 交互与可访问性：
  - 逻辑序列 = 已累积的可显示行；选中项、动作面板、回车与底栏只针对已加载行，加载占位不可选、不计入索引；
  - 翻页只在末尾追加，已有行下标与路径不变，选中项在追加后保持同一路径；
  - 追加页不重置滚动位置；仅查询/筛选变化时重置滚动与分组；
  - `total` 可用于无障碍 `aria-setsize` 等逻辑计数；若新增「加载中 / 已显示全部」等可见文案，先在 `zh-CN.json` 与 `en-US.json` 同步键，再接入 UI。
- 主页预览保持 8 条单次请求与既有排序合并；主页「查看全部文件」复用同一分页接口与预取规则（本批已与文件子页同批接入，首次展开显示加载提示，续页失败保留已有行并可重试）。

## 7. 索引扩容路线

分页落地只解决传输与渲染瓶颈，**不自动上调上限**。完成后再按数据决定：

1. 合成目录分别测 10 万、20 万、30 万条：建索引与扫描、内存估算与整进程 RSS、SQLite 快照大小、冷唤醒、首屏、后续页、FSEvents / USN 追更、长时间滚动稳定性。
2. 单页耗时与单次 IPC 字节必须基本不随总量增长；增长只剩首次排名的 `O(n)` 与内存 / 冷唤醒成本。当前 10 万条约 27.15 MB 索引估算（约 271 B/条），30 万条线性估算约 81 MB，需要按实测与启动器常驻内存一起判断是否可接受；休眠与租约 TTL 只释放闲置 / 旧快照，不降低活跃期峰值。
3. 达到验收门槛后才单独改动 `DEFAULT_MAX_ENTRIES`（保持单一常量与双端一致），并同步核对 `truncated` 状态与 `files.notice.truncated` 提示，禁止静默截断。若内存代价过高，备选是维持 10 万上限或继续做索引紧凑化 / 可见范围配置，而不是直接放宽。

## 8. 测试与验收

> 实施结果与已跑通的自动化/合成实测见文首「实施结果（2026-12-30）」；下列清单保留验收口径，未标注通过的项仍为待验。

后端单测（合成条目，不触碰真实用户目录）：

- 分页遍历（沿 `nextCursor` 取完）得到与旧完整结果完全相同的路径序列：空查询、查询词、大小写/重音敏感度、连续与非连续模糊命中、各类型筛选、零结果、直路径、预览 8 条。
- 过滤先于分页：每行都满足筛选，`total` 等于各页行数之和，末页 `nextCursor = null`，跨页无重复无遗漏。
- 快照：建租约后替换当前 `FileIndex`，旧租约后续页仍取旧快照结果且 `revision` 不变；新查询得到新 `revision`；租约过期、超限淘汰、游标格式错误、query / 筛选 / 范围不匹配均返回 `stale: true`。
- 资源：租约达上限后旧快照引用被释放；TTL 生效；翻页取消索引休眠；`home=preview` 与直路径不创建租约。

前端回归（`src/__tests__`，复用现有 Node 测试风格）：

- 追加页内容稳定、无重复；末页后不再发请求；加载占位不可选；
- 键盘跨页：方向键到已加载末尾触发取下一页，到达后选中项保持同一路径并可继续向下；对选中行执行动作只作用该路径；
- 切查询 / 筛选 / 范围 / 模式时丢弃晚到响应与旧页，筛选切换保留查询词并回到首项；
- `stale` 只自动重试一次；后续页失败保留已加载行；首屏错误沿用现有错误映射；
- 主页预览 8 条与正文搜索行为不变。

真机与性能（双端分别记录，不把合成数据写成真机通过）：

- 首屏与后续页目标（先测旧版基线再定稿）：100k 合成索引下首屏 P95 ≤ 50 ms、后续页 P95 ≤ 20 ms（Rust + IPC，不含 WebView 渲染）；典型路径下单页 IPC 载荷 ≤ 256 KB；
- 空查询与宽匹配各滚动跨 20 页，检查无空白、无重复、无失败重试风暴；验证挂载行数与内存不随已加载总量线性增长（虚拟列表只挂载可视区）；
- 关闭窗口触发 5 分钟休眠后租约按 TTL 释放旧快照；后台持续制造文件变更时旧列表不跳行，新查询使用新版本；
- 真实大目录（>10 万）、中文/长路径/非 UTF-8、外置卷与 TCC 场景按 `docs/STATUS.md` 既有待验项一并记录。

门禁：Rust 改动跑 `cargo test` 与 `cargo clippy -- -D warnings`；前端改动按仓库规则跑 `npm run check:all && npm run build`；结果与双端待验项更新到 `docs/STATUS.md`。

## 9. 实施顺序

1. ✅ 拆分核心的完整过滤排名与截断预览路径，补齐等价性与筛选单测（`search_slots_cancellable` / `recent_slots_cancellable` / `entry_at_slot`）。
2. ✅ 索引发布改为 `Arc` 快照，新增租约 / 游标注册表与 `file_search` 分页协议；迁移全部调用方，保持预览、直路径与正文搜索行为不变。
3. ✅ 文件子页接入累积分页、后端筛选、单一匹配源、跨页键盘与滚动、stale 重试；完成前端回归与完整门禁。
4. ✅ 主页「查看全部文件」接入同一分页；并行槽位排名、页尾计数与 macOS 本机 100k 合成性能实测已记录。**仍待**：双端真机 UI 端到端与 Windows 实测。
5. ✅ 已完成 100k / 200k / 300k 合成扩容基准评估，结论为**维持 `DEFAULT_MAX_ENTRIES = 100_000`**（200k 起空查询与极宽单字符首屏已超 50 ms，300k 冷唤醒与内存明显上涨）。

## 10. 待确认项

- 初始参数已按设计落地：分页大小 100（上限 200）、预取阈值 40 行 / 480 px、租约 TTL 30 秒、最多 2 个活跃租约；后续如调整须按实测记录。
- 主页「查看全部文件」与文件子页已同批交付，协议一致。
- 页尾已通过 `files.page.count` 在 `Footer` 展示「已加载 {loaded} / {total} 条」/ “Loaded {loaded} of {total}”（无障碍 `aria-setsize` 使用 `total`）。
- 直路径保留既有解析语义（非单行收敛），已同步到第 4 节与本批实现。
- 并行槽位排名已将 100k 极宽单字符 `a` 首屏收敛至 14.30 / 43.41 ms P95（无干扰两轮）；按扩容基准结论维持 10 万上限。
