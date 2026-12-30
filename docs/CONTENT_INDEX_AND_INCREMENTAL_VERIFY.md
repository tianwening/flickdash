# 增量索引重建与自建正文索引性能验证

- 验证日期：2026-12-30
- 范围：① `FileIndex` 增量更新（墓碑槽位 + 增量 trigram + 懒构建路径序 + `Arc<FileIndex>` 原地提交）与 `refresh_authorized_dirs` 差分规划；② macOS 自建正文索引（独立 SQLite FTS5 库 + 后台提取/差分更新 + 本地查询接入）
- 测试环境：Apple M1 Pro（8 核 / 16 GB）、macOS 27.3、APFS、`--release`（`opt-level = "z"`、LTO、`codegen-units = 1`）；正文索引基准为 2,000 个合成 `.txt`（40 行/篇，约 7.14 MB 文本，含 ASCII / 中文 / 代码标识符样本）；增量刷新基准为 30,165 项合成目录树（30,000 文件 + 165 目录）与 100,000 项纯内存合成索引
- 相关文档：上一轮三项平台改造见 [MACOS_FILE_SEARCH_PERF_VERIFICATION.md](MACOS_FILE_SEARCH_PERF_VERIFICATION.md)；本轮后续名称查询与冷唤醒见 [FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md](FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md)；分页与 10 万上限见 [design/FILE_SEARCH_PAGINATION.md](design/FILE_SEARCH_PAGINATION.md)

## 1. 增量索引重建

### 改动

| 层 | 改动 | 位置 |
| --- | --- | --- |
| `FileIndex` 存储 | 槽位不再重建：删除/替换只打墓碑，新条目追加到槽位尾部（`text` / `folded_names` 只增不减）；新槽位的 trigram 写入 `delta_trigrams` 层，查询时与压缩基线 postings 合并；路径序 `order` 懒构建，供 `find` / 目录子项 / 子树 O(log n) 定位 | `src-tauri/crates/core/src/files.rs` |
| 压缩（compaction） | 墓碑数 ≥ 2,048 且 ≥ 总槽位 25% 时整体重建一次，期间保持路径序；否则不触发 | 同上 `maybe_compact` / `compact` |
| 增量刷新 | 不再把所有条目克隆进 `HashMap<PathBuf, FileEntry>` 重建整库：新增 `RefreshView` 叠加层（临时 removed / upserts），目录子项与子树从 `FileIndex` 路径序范围读取；输出保持 `RefreshOutcome` 契约 | 同上 `plan_authorized_dirs_refresh` / `refresh_authorized_dirs_in_place` / `refresh_authorized_dirs_with` |
| 后台 worker | `FileIndexMemory` 改存 `Arc<FileIndex>`；worker 用 `snapshot_arc` 零拷贝读取，规划完成后释放快照，提交阶段用 `Arc::make_mut`（无并发读者时原地）调用 `apply_incremental`，不再整库克隆 | `src-tauri/src/tools.rs` |
| 回归保障 | 保留旧实现作为测试参考 `refresh_authorized_dirs_reference`，新增差分测试混合执行修改/新增/删除/子目录增删/`.flickignore` 出现/FRN 替换并与参考实现逐项比对；另有 3,000 项→删除 2,100 + 新增 10 的 compaction 语义测试 | `files::security_tests` |

### 实测（两轮独立 Release）

`incremental_refresh_bench`：

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example incremental_refresh_bench --offline
```

| 指标 | 改造前（上一轮实测，`MACOS_FILE_SEARCH_PERF_VERIFICATION.md`） | 改造后（本轮两轮） | 提升 |
| --- | --- | --- | --- |
| 30,165 项：单叶目录新增 1 文件后的增量刷新 | 71.2 / 72.9 ms（旧：整库克隆 + 全量排序 + 全量 trigram 重建） | **1.03 / 1.03 ms**（worker 原地路径：`snapshot_arc` + 规划 + `Arc::make_mut` 原地应用） | 约 **69×** |
| 30,165 项：`refresh_authorized_dirs_with` 克隆包装（非 worker 调用方） | — | 1.66 / 1.94 ms | — |
| 100,000 项：从空构建 `FileIndex`（含 trigram） | 上一轮 159.8 ms（`macos_file_index_bench`） | 92.9 / 98.6 ms（本轮同机 sample，仅作量级参考） | — |
| 100,000 项：单条修改/新增 `apply_incremental` | 旧路径每次整库重建（与 3 万项同阶，>70 ms） | **0.019–0.020 ms**（20 轮中位数，含 `list` 插入/墓碑） | 约 **3,000×+**（相对整库重建，仅该步） |

说明：

- “改造前 71.2 / 72.9 ms”取自上一轮同机同规模基准的 `new_incremental_ms`，当时实现为整库克隆重建；本轮 30,165 项目录树构建方式、文件数与上一轮一致。
- 100,000 项单条更新在 20 轮内不会触发 compaction；compaction（约每 ≥ 1/3 live 数目的累计更新触发一次）成本已由语义测试覆盖，未纳入单次稳态数字。
- 差值归因：旧实现每次刷新会克隆全部条目的路径与名称、对所有条目重排、重建整份 trigram；新实现只对发生变化的目录做目录枚举，随后 `HashMap` 只保存变化的 upsert，提交时仅追加槽位并向 `delta_trigrams` 追加少量 posting。

## 2. 自建正文索引（macOS）

### 架构

- **存储**：独立 SQLite 文件 `<data_dir>/content_index.sqlite3`（WAL、`synchronous=NORMAL`、`busy_timeout=5000`），由 `flickdash-core::content_index::ContentStore` 管理：
  - `content_docs(id, path UNIQUE, mtime, size, body_bytes)`：路径、文件索引元数据与单篇规范化正文字节数（用于 `total_body_bytes()` 预算统计）；
  - `content_fts(body)`：FTS5 `trigram` 分词器，负责 ≥3 字符的任意子串（ASCII、CJK、代码标识符、跨词短语）；
  - `content_short(tokens)`：FTS5 默认分词器，由 `ShortTokenScratch` 将每篇所有唯一 1–2 字符非空子串编码为 `s<hex>` / `p<hex>g<hex>` 字母数字 token，统一承接 ASCII 与 CJK 1–2 字符短词倒排查询（取代旧 `content_bigram` 与 ASCII 1–2 字符 `LIKE` 扫描）；仅含空格的极短查询保留 `LIKE`；
  - `content_state(schema / signature / complete)`：`SCHEMA_VERSION = "3"`（升级时自动 `DROP TABLE IF EXISTS content_bigram` 并重建 `content_docs` / `content_short`），`signature` 为授权搜索范围指纹，`complete` 表示当前范围已完成全量同步。
- **文本规范化**：索引与查询共用 `normalize_body`（空白折叠为单空格 + Unicode 小写 + 按字符边界截断到 256 KiB），与现有纯文本复核规则一致。正文只存小写规范化文本，不保留原始内容用于展示。
- **格式覆盖**（v3）：
  - 纯文本/代码/配置：`txt / md / markdown / rst / log / csv / tsv / rs / js / jsx / mjs / cjs / ts / tsx / py / swift / go / c / h / cc / cpp / hpp / java / kt / sh / bash / zsh / ps1 / json / toml / yaml / yml / xml / html / htm / css / scss / less / sql / ini / cfg / conf / tex / vue / svelte`；源文件上限 1 MiB，支持 UTF-8、UTF-16 LE/BE BOM，含 NUL 视为二进制跳过；
  - Office Open XML / ODT / EPUB：`docx`（word/document.xml、headers/footers、footnotes/endnotes/comments）、`xlsx`（sharedStrings + worksheets 的 `<t>` 文本，不索引共享字符串索引数字）、`pptx`（slides + notes）、`odt`（content.xml）、`epub`（非 `meta-inf/` 的 `.xhtml` / `.html` / `.htm`）；自实现最小 ZIP 解析（仅 stored / deflate，不支持 ZIP64 的文档跳过），源文件上限 32 MiB；
  - RTF：`rtf`（校验 `{\rtf` 头，`parse_rtf_text` 支持 cp1252 `\'xx` 与 `\uN` / `\uc` 回退跳过，过滤 `fonttbl` / `colortbl` / `stylesheet` / `generator` 等元信息组），源文件上限 32 MiB；
  - PDF：macOS 平台层 `flickdash_platform::file_text::extract_pdf_text` 运行时按需加载 `PDFKit.framework`（`NSBundle.load` + `PDFDocument` 运行时消息），不新增 crate、不静态链接框架；其他平台返回 `None`。
- **后台构建与增量**：`src-tauri/src/file_content_index.rs` 的 `ContentIndexer`（单工作线程 `flickdash-content-index`，队列合并 full/delta）：
  - 策略与开关（`ContentIndexPolicy`）：默认开启、总规范化正文上限 `256 MiB`、基础批间休眠 `5 ms`（单批耗时 `>30 ms` 加倍、`>100 ms` 拉到 `50 ms`）；支持 `FLICKDASH_CONTENT_INDEX=0/false/off/no` 关闭及 `FLICKDASH_CONTENT_INDEX_MAX_MB` 配置预算（`0` 等同关闭）；
  - 启动完成文件索引发布后 `schedule_full`：通过 `full_generation: AtomicU64` 取消旧的在途全量构建；读取已提交的 `file_index` 表与已有 `content_docs` 元数据，按 `modified` 倒序优先索引最新文件，只对新增或 `mtime/size` 变化的文件重新提取；删除已不在文件索引中的旧行；按 64 文件或 8 MiB 源文件分批事务写入并在达预算前停止（先检查后写入，因此跨阈值那篇会写入，后续停止）；
  - 文件监听增量刷新成功后 `schedule_delta`：只提取变更目录内被 upsert 的文件并删除被移除路径；若此时正处于未完成全量或范围指纹不匹配，则丢弃 delta 交给后续全量任务；`run_delta` 同样受 `max_total_indexed_bytes` 约束；
  - 授权根新增/移除后会重新全量同步并把旧范围从索引中剔除。
- **查询路径**（`src-tauri/src/file_contents.rs:file_content_search`）：
  - 仅当 `content_index_enabled()` 为真、`content_index.sqlite3` 存在、`state.complete = true` 且范围指纹（`search_scopes` 排序拼接）与当前授权一致时走本地：`ContentStore::query` → `authorized_document_hits`（授权/忽略规则/去重）→ 元数据一致性校验（`FileEntry.modified/size` 与索引行相等，否则判定为变更尚未重建并跳过该条）→ `FileRow`；
  - 未完成、不可用或查询出错时回退原有 Spotlight / `mdfind` 路径，行为不变；命中后不再逐个回读 1 MiB 文件做二次内容校验（由索引时的提取 + 元数据守卫替代）。

### 实测（SCHEMA v3 `content_short`，无并发干扰 Release R3 / R4）

`content_index_bench`：

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example content_index_bench --offline
```

| 指标（2,000 篇，7.14 MB 源文本） | R3（v3） | R4（v3） | 旧 v1（`content_bigram` + LIKE） |
| --- | --- | --- | --- |
| 全量提取 + 规范化 + FTS 写入（含磁盘读） | 508.4 ms（3,934 篇/s） | 610.7 ms（3,275 篇/s） | 464.1–484.8 ms |
| 索引库磁盘大小 | 19.21 MB（约源文本 2.69×） | 19.21 MB | 16.34 MB（约 2.29×） |
| 全量元数据差集扫描（仅判断哪些需重建） | 0.93 ms | 1.49 ms | 0.96–1.01 ms |
| 重新打开库 + 查询 `revenue`（P50 / P95） | 0.49 / 0.77 ms | 0.52 / 3.15 ms | 0.48–0.59 / 0.68–0.80 ms |

单次查询延迟（同一连接，25 次迭代 P50 / P95）：

| 查询类型 | 样例 | 命中数 | R3（v3）P50 / P95 | R4（v3）P50 / P95 | 旧 v1 P50 / P95 |
| --- | --- | --- | --- | --- | --- |
| ASCII 子串（trigram） | `revenue` | 40 | 0.279 / 0.355 ms | 0.282 / 0.520 ms | 0.258–0.268 / 0.293–0.306 ms |
| 中文 3 字（trigram） | `季度报` | 20 | 0.071 / 0.074 ms | 0.072 / 0.183 ms | 0.072 / 0.092–0.126 ms |
| 中文 2 字（`content_short`） | `报告` | 20 | 0.044 / 0.106 ms | 0.042 / 0.085 ms | 0.062–0.063 / 0.066–0.108 ms |
| ASCII 1–2 字符（`content_short`） | `fn` | 26 | **0.045 / 0.050 ms** | **0.043 / 0.046 ms** | 6.518–7.209 / 7.228–27.432 ms |
| 代码标识符（trigram） | `search_files` | 26 | 0.732 / 0.942 ms | 0.732 / 0.994 ms | 0.764–0.792 / 0.865–0.954 ms |
| 跨词短语（trigram） | `document 1999` | 1 | 0.915 / 1.182 ms | 0.992 / 1.222 ms | 0.876–0.894 / 1.068–1.081 ms |

说明：并发编译期间另跑了两轮（R1/R2），`fn` 仍稳定在 P50 `0.045 ms` / P95 `0.076–0.087 ms`，`db_bytes` 均为 `19,206,144 B`（19.21 MB）。

### 与现有方案对比

- 改造前 macOS 正文搜索端到端依赖 Spotlight：上一轮实测同一 workspace 查询 `flickdash` 为 **1,515–1,566 ms**（`mdfind` 与 `NSMetadataQuery` 均约 1.5 s，`mds` 固定延迟主导）；本机查询本体的延迟来自 `mds` 服务端而非进程启动，因此常驻化也无法跨过这个固定成本。
- 本轮自建索引 v3 在 2,000 篇合成语料上的 FTS 查询本体全部收敛到 **0.04–0.99 ms P50**（ASCII 1–2 字符 `fn` 从旧 `LIKE` 回退的 6.5–7.2 ms P50 / 7.2–27.4 ms P95 降到 **0.043–0.045 ms P50 / 0.046–0.050 ms P95**，约 **150×** 提速且不再随语料线性扫描），相比 Spotlight 1.5 s 量级为数量级差异；加上授权校验与 `stat` 的端到端 IPC 延迟尚未在 UI 中测量（见待验）。
- 代价与边界：
  - 首次全量构建是一次后台 IO 任务（按 2,000 篇 7.14 MB 约 0.51–0.61 s 外推，语料大小线性增长；已加入最新文件优先、256 MiB 预算上限、自适应 5–50 ms 批间休眠、新全量取消旧全量及环境变量开关；期间正文搜索继续走 Spotlight 回退，不阻塞主线程）；
  - 索引库约为源文本 **2.69×**（trigram + `content_short` 全字符短词倒排派生文本，较 v1 的 2.29× 增约 17.5%），语料规模大时占用磁盘线性增长，受默认 256 MiB 正文预算约束；
  - **覆盖范围**：v3 已覆盖上述纯文本/代码、Office Open XML / ODT / **EPUB**、**RTF** 与 macOS PDF。仍未覆盖旧版 `.doc`、`.pages/.numbers/.key`、图片 Live Text、扫描版 PDF（无文本层）及文件索引之外的路径；当本地索引 complete 后查询不再调用 Spotlight，因此这些格式会失去正文命中能力（仅当索引不完整/不可用/显式关闭时回退 Spotlight）。这是上线前需要产品确认或补齐提取器的取舍，已在待验项列出；
  - 源文件上限（文本 1 MiB、富文档 32 MiB）与正文截断（256 KiB）之外的内容不被索引；被忽略/隐藏文件不进文件索引，因此不会出现在正文结果；
  - 仅 macOS 接入本地正文查询（`#[cfg(target_os = "macos")]`）；Windows 继续使用现有 Windows Search COM helper（24.9 ms）。

## 3. 自动化验证

- `cargo test --manifest-path src-tauri/Cargo.toml --workspace --offline -- --test-threads=1`：退出码 0（2026-12-30 v3 复跑：`flickdash` 200 通过 + 1 ignored、`flickdash-browser-bridge` 19、`flickdash-core` 517 + 集成 7/5/3、`flickdash-geom` 10、`flickdash-packages` 10、`flickdash-platform` 256）。
- `cargo fmt --manifest-path src-tauri/Cargo.toml --all -- --check`、`cargo clippy --manifest-path src-tauri/Cargo.toml --workspace --all-targets --offline -- -D warnings`：通过。
- `node scripts/check-native-safety.mjs`：通过（主进程 `src-tauri/src/**` 无新增 `unsafe`；PDFKit 运行时消息位于 `platform` crate）。
- `npm run check:all` 与 `npm run build`：通过（560/560 前端、162/162 IPC、1915 键国际化、330/350 CSS）。
- 新增测试：
  - `files::security_tests::incremental_refresh_matches_full_rebuild_reference`（新旧刷新差分）
  - `files::security_tests::incremental_updates_compact_once_tombstones_accumulate`（墓碑/压缩后语义）
  - `content_index::tests::*`（规范化、UTF-16、二进制/超限跳过、docx/xlsx/epub ZIP 提取、rtf 提取与非法头拒绝、FTS trigram / `content_short` 短词 `fn`/`FN`/`()`/`q`/`z`/`/*`、标点转义、`total_body_bytes` 增删统计、upsert 替换与删除、状态往返）
  - `file_content_index::tests::full_and_delta_passes_keep_the_content_index_in_sync`、`delta_without_a_complete_base_is_ignored`、`full_pass_respects_budget_prefers_newest_and_honors_cancel`
  - `file_contents::tests::local_content_index_serves_fresh_hits_and_falls_back_when_incomplete`（命中、过期元数据跳过、未完成回退）
  - `file_text::tests::extracts_text_from_a_pdf_document`（合成 PDF 经 PDFKit 提取文本）

## 4. 待验项

1. 真实桌面 / 真实授权目录下的端到端 UI 延迟：首次全量构建期间输入是否持续走 Spotlight 回退、构建完成后键入到结果首帧的 P50/P95（本文件数据仅覆盖 FTS 查询本体与后台构建吞吐）。
2. 真实语料（含大量中文、长路径、PDF/Office）下的提取正确性、跳过率、索引库磁盘占用与长时间后台 CPU/IO；PDFKit 对加密 PDF、扫描件、非 UTF-16 字体映射的文本提取表现。
3. Spotlight 关闭 / 未索引 / 权限受限目录下，本地索引 complete 后不依赖 Spotlight 的完整闭环；以及索引损坏、WAL 未 checkpoint、并发查询与写入的恢复。
4. 授权根移除/新增、iCloud 占位文件变为已下载、离线外置卷重新挂载时 `mtime/size` 不变但内容变化（例如同秒内同尺寸改写）的过期窗口。
5. 产品取舍确认：EPUB 与 RTF 已补齐提取器；其余未覆盖格式（旧 `.doc`、`.pages/.numbers/.key`、扫描版 PDF、Live Text）是否补提取器，或在完整本地索引之外保留“仅覆盖未索引格式”的 Spotlight 补充路径。
6. 10 万级真实文件树的第一次全量正文提取总耗时与对文件监视追更的抢占影响（已加入开关、256 MiB 预算、最新文件优先、批间自适应 5–50 ms 休眠与取消机制，仍需真实大目录验证）。
7. Windows 真机编译与回归（本轮本地查询与 worker 调度均按 `cfg(target_os = "macos")` 隔离，Windows 维持现有 Windows Search 路径；平台 `file_text` stub 与 core 模块需在 Windows runner 编译确认）。

## 5. 复现命令

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example incremental_refresh_bench --offline
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example content_index_bench --offline
```
