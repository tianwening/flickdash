# 文件名称查询路径与冷唤醒性能验证

- 验证日期：2026-12-30
- 范围：① 名称模糊查询路径（候选预筛、无分配计分、top-k、最近请求取消）；② 启动/休眠冷唤醒（`FileIndex` 二进制快照 + generation 校验 + SQLite 回退）；③ 本轮收口验证
- 测试环境：Apple M1 Pro（8 核 / 16 GB）、macOS 27.3、APFS、Release（`opt-level = "z"`、LTO、`codegen-units = 1`）
- 数据规模：100,000 条合成文件条目；查询基准路径形如 `/Users/test/project/{group}/module{sub:02}/{word}-{index:06}.rs`，冷唤醒路径形如 `/Users/test/workspace/project-xx/module-xxx/file-xxxxxx.txt`
- 相关文档：[增量索引与正文索引验证](CONTENT_INDEX_AND_INCREMENTAL_VERIFY.md)、[macOS 三项平台改造验证](MACOS_FILE_SEARCH_PERF_VERIFICATION.md)、[分页设计与实施前评估](design/FILE_SEARCH_PAGINATION.md)

## 1. 改动

| 层 | 改动 | 位置 |
| --- | --- | --- |
| 候选预筛 | `CompactEntry` 新增 `char_filter: u64`（路径 + 名称的折叠字符各置 2 个 Bloom bit）；查询预处理后生成同样过滤位，扫描前先做子集判断。碰撞只会增加候选，不会漏召回 | `src-tauri/crates/core/src/files.rs` |
| 模糊计分 | 新增 `fuzzy::matches_prepared_score`：与完整 `matches_prepared` 保持相同分数 / exact / 敏感度阈值，但不再为每个候选分配 `Vec<char>` 与 DP 表；使用线程局部复用缓冲、ASCII 栈上 DP，以及单字符边界最优先快路径。`Hit` 不再携带 `positions`，只对最终 top-N 结果回算高亮位置 | `src-tauri/crates/core/src/fuzzy.rs`、`files.rs` |
| top-k 与最近列表 | 预览结果用 `select_nth_unstable_by` 选前 `limit` 再排序；最近列表按 `(modified, index)` 预收集主排序键并按“小结果集 select、接近全量直接排序”选择路径，结果物化前 `Vec::with_capacity` | `files.rs` |
| trigram 构建 | 初始 `build_trigram_index_range` 复用每线程 gram 缓冲，去掉逐文件临时 gram `Vec` 分配；trigram / 字符过滤语义保持不变 | `files.rs` |
| 最新请求取消 | `Tools.file_search_generation` 为每次 `file_search` 分配单调代次；阻塞线程内 `search_cancellable` / `recent_matching_cancellable` 每 1,024 个候选检查一次，被更新请求覆盖后停止扫描并返回空结果，由前端既有 sequence / requestId 丢弃 | `src-tauri/src/tools.rs`、`files.rs` |
| 二进制快照 | `FileIndex` 新增 `FDIX` 快照 v1：固定头含 magic / version / generation / payload 长度 / FNV-1a 校验，payload 保存 `CompactEntry`、路径/名称 arena、折叠名称、trigram ranges/postings、delta trigrams、live/truncated；解码逐项校验偏移与字符边界，损坏或版本不符返回 `None` | `files.rs` |
| 快照持久化 | SQLite 设置键 `file.index_generation` 在文件索引全量/差分事务内递增；快照头带同一 generation。完整扫描、启动回填和 SQLite 回退重建后同步写快照；运行期增量 diff 只提交 SQLite/内存，再由单后台线程 250 ms 合并异步写，避免把 20 MB 写入塞进增量刷新延迟 | `src-tauri/crates/core/src/store.rs`、`tools.rs` |
| 启动与休眠唤醒 | `bootstrap_files`、`wake_file_index` 与 worker 休眠恢复统一走 `load_cached_file_index`：generation 匹配时直接反序列化；缺失、损坏、旧版本或 generation 不匹配时回退 `load_file_index + FileIndex::new` 并重写快照。快照写采用同目录临时文件 + rename | `tools.rs`、`store.rs`、`files.rs` |

语义保护：

- `score_only_matches_full_scoring_across_samples` 对多组文本、查询、三档敏感度逐项比对 `matches_prepared` 与 `matches_prepared_score` 的 `(score, exact)`；单字符测试覆盖“首次出现为词中、后续出现为词首”时仍应选择更高分位置。
- `file_index_snapshot_round_trips_state_and_rejects_damage` 覆盖墓碑/增量层、Unicode、截断标记、搜索等价、字节损坏、截断文件与 generation 不匹配。
- `file_index_snapshot_cache_is_generation_checked` 与 `background_snapshot_writer_persists_the_current_generation` 覆盖 SQLite generation 推进、过期快照拒绝与后台写入。
- `search_and_recent_cancellation_stops_without_results` 覆盖滚动扫描取消。

## 2. 名称查询基准

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example query_path_bench --offline
```

两轮均为同一 Release 二进制顺序单跑；`limit = 8` 为首页/主页预览，`limit = 100,000` 为文件子页当前完整召回路径。100k 索引 `estimated_memory_bytes = 18,603,686`（约 17.7 MiB），`FileIndex::new` 本轮构建 135.4–143.1 ms。

| 场景 | 查询 | 命中数 | 上一轮基线 P50 / P95 | 本轮第 1 轮 P50 / P95 | 本轮第 2 轮 P50 / P95 |
| --- | --- | ---: | --- | --- | --- |
| 预览短查询单字符 | `a` | 8 | 69.04 / 69.66 ms | 11.52 / 11.89 ms | 11.50 / 11.66 ms |
| 预览短查询无命中 | `fn` | 0 | 21.02 / 21.31 ms | 1.27 / 1.42 ms | 1.26 / 1.40 ms |
| 预览常见子串 | `report` | 8 | 6.13 / 6.36 ms | 5.21 / 5.62 ms | 5.17 / 5.51 ms |
| 预览高命中子串 | `doc` | 8 | 36.51 / 36.81 ms | 17.05 / 17.80 ms | 17.09 / 17.25 ms |
| 预览代码标识符 | `search-worker` | 0 | 0.08 / 0.10 ms | 0.10 / 0.12 ms | 0.10 / 0.14 ms |
| 完整召回短单字符 | `a` | 58,750 | 79.73 / 80.44 ms | 44.25 / 45.92 ms | 44.46 / 45.18 ms |
| 完整召回无命中 | `fn` | 0 | 20.89 / 20.97 ms | 1.27 / 1.45 ms | 1.30 / 1.47 ms |
| 完整召回子串 | `report` | 6,250 | 32.47 / 32.66 ms | 30.98 / 31.32 ms | 31.00 / 31.25 ms |
| 完整召回高命中子串 | `doc` | 20,000 | 58.77 / 59.42 ms | 43.15 / 44.34 ms | 43.43 / 44.22 ms |
| 完整召回代码标识符 | `search-worker` | 0 | 21.78 / 21.86 ms | 0.13 / 0.13 ms | 0.12 / 0.15 ms |
| 最近文件预览 | 空查询，8 条 | 8 | 9.57 / 12.95 ms | 3.32 / 3.41 ms | 3.33 / 3.45 ms |
| 最近文件完整列表 | 空查询，全量 | 100,000 | 23.31 / 25.23 ms* | 35.62 / 35.82 ms* | 33.92 / 35.17 ms* |

\* `recent_file_page` 两次测量口径与上一轮相同，都是全量物化 100,000 条 `FileEntry`；本轮机器构建耗时为 135–143 ms（上一轮同基准记录 98.6 ms），且该项没有因查询路径优化而减少输出规模，因此不将本轮绝对值下降视作代码收益，也不将其作为对外性能结论。该路径正是下一步分页需要移出 IPC/UI 同步链路的部分。

### 结论

- 所有预览查询 P95 为 **0.12–17.80 ms**，均低于 20 ms 目标；短查询 `a` 的 P50 从 69.04 ms 降到约 11.5 ms（约 6×），高命中 `doc` 从 36.5 ms 降到约 17.1 ms（约 2.1×），无命中 `fn` / `search-worker` 降到 0.12–1.4 ms。
- “完整召回”仍有 30–46 ms 的宽查询开销，并会一次物化数千到数万条 `FileEntry`（`a` 命中 58,750 条）。这不影响主页 8 条预览，但说明文件子页和主页“查看全部”仍有必要做分页/聚合传输。
- 查询打分语义不变：候选 Bloom 只用于安全淘汰，完整召回仍走全量扫描；预览 ≥3 字符的 trigram 路径仍仅用于有界预览。

## 3. 启动与冷唤醒

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example cold_wake_bench --offline
```

100,000 条合成索引的 SQLite 快照约 19.8 MiB 二进制快照（`19,823,970 B`），生成快照约 39 ms（后台异步写入，不占增量刷新延迟）。

| 路径 | 第 1 轮 P50 / P95 | 第 2 轮 P50 / P95 |
| --- | --- | --- |
| SQLite 行读取（仅 load） | 100.2 / 101.0 ms | 98.5 / 101.9 ms |
| `FileIndex::new` 重建（仅 build） | 151.0 / 156.4 ms | 149.4 / 151.8 ms |
| SQLite 回退总冷唤醒（open + load + build） | 250.5 / 258.0 ms | 249.2 / 254.0 ms |
| 二进制快照读取（仅 load） | 32.4 / 32.8 ms | 32.5 / 33.5 ms |
| 快照快路径总冷唤醒（open + load） | **32.7 / 33.2 ms** | **32.9 / 33.9 ms** |

- 与同轮 SQLite 回退相比，快照路径 P50 约快 **7.6×**、P95 约快 **7.5×**。
- 与上一轮记录的改造前总冷唤醒 207.6 / 212.5 ms 相比，P50/P95 约快 **6.3×**。
- 快照路径不重建 trigram，不读取 100k SQLite 行；启动时仍在后台线程完成，主线程/窗口事件不被阻塞。
- SQLite 回退仍保留，因此旧版本首次升级（还没有快照）、快照损坏、版本变更、generation 不匹配、以及增量写入后 250 ms 合并窗口内立即退出时都能正常工作；`Store` 层生成快照失败不会改变文件索引发布结果。

### 启动/休眠链路

1. 应用启动：`bootstrap_files` 计算授权根/忽略规则并安装后台 watcher；若索引版本有效且根有权限，先尝试 `load_cached_file_index`，命中即直接发布 `Arc<FileIndex>`，随后沿用已有 USN / FSEvents 游标做后台追更。
2. 空闲休眠：现有 `FileIndexMemory::doze` 仍释放常驻索引；下一次 `file_search` / 授权检查在 `spawn_blocking` worker 中 `ensure_file_index_awake`，走快照恢复。
3. 增量刷新：worker 完成 SQLite diff 与内存 `apply_diff` 后异步投递快照请求；单后台线程 250 ms 防抖合并连续变化，串行写入，增量刷新本身保持 1 ms 级。
4. 回退：`load_file_index_for_wake` 先尝试快照，失败后读取 SQLite 并重建 `FileIndex`，随后用当前 generation 重写快照，下一次唤醒恢复快路径。

### 增量/正文回归

两轮顺序 Release 复测：

- `incremental_refresh_bench`：30,165 项单叶刷新 **1.16 / 1.03 ms**（worker 原地路径），包装路径 1.76 / 1.98 ms；100k 单条更新 0.019 ms。
- `content_index_bench`：2,000 篇 / 7.14 MB 构建 462.9 / 460.0 ms，索引库 16,338,944 B，FTS 查询仍为 0.06–0.86 ms P50（ASCII 1–2 字符回退 6.61 / 6.64 ms）。

## 4. 收口验证

- Rust 工作区单测（`cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1`）：`flickdash` 191 通过 + 1 ignored、`flickdash-browser-bridge` 19、`flickdash-core` 511（另有集成 `fuzz_and_chaos` 7、`oauth_offline_fixture` 5、`store_interop` 3）、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 256；全部通过。
- Clippy（`cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`）：通过。
- `node scripts/check-native-safety.mjs`：通过（主进程无新增 `unsafe`）。
- `npm run check:all`：通过（554 前端、162 IPC、CSS 330/350、i18n 1912 键、threads、native-safety、contrast、SDK 10/10、CLI 10/10）；`npm run build`：通过。
- 本轮没有改前端协议或 i18n 键；后端只新增内部取消代次与快照文件，不引入用户可见文案。

## 5. 待验项

1. 真实桌面上把应用从冷启动到首个可操作结果、以及休眠后首次文件搜索的端到端延迟；本轮基准测的是核心 `FileIndex` + SQLite/快照路径，不等于 WKWebView / Tauri IPC 端到端测量。
2. 真实 10 万级目录的首次建索引、快照磁盘占用、后台 20 MB 写入对磁盘/CPU 的长期影响；Windows 上原子 rename、杀毒/索引器并发读写与重建回归。
3. 真实快速键入下取消路径的 UI 表现（旧请求已停止但返回空结果由前端丢弃）与高并发搜索/刷新竞争。
4. 应用在增量 diff 写入后 <250 ms 内被强杀时只能回退 SQLite（预期行为，待真机确认首屏恢复时间仍可接受）。
5. 跨版本快照升级、磁盘满/只读数据目录、损坏截断快照的实机恢复；目前有单测覆盖，但未在 Windows 真机运行。
6. 分页落地后的首屏 / 后续页 / IPC 字节与 10 万以上规模的内存/冷唤醒复测（见分页设计档实施前评估）。

## 6. 复现命令

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example query_path_bench --offline
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example cold_wake_bench --offline
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example incremental_refresh_bench --offline
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example content_index_bench --offline
```
