# macOS 文件搜索三项改造性能验证

> 后续的增量索引重建与自建正文索引验证见 [CONTENT_INDEX_AND_INCREMENTAL_VERIFY.md](CONTENT_INDEX_AND_INCREMENTAL_VERIFY.md)；名称查询与冷唤醒验证见 [FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md](FILE_SEARCH_QUERY_COLD_WAKE_VERIFY.md)。

- 验证日期：2026-12-30
- 范围：macOS 文件搜索的三项改动——`getattrlistbulk` 目录枚举、FSEvents 增量监听、`NSMetadataQuery` 正文搜索
- 结论摘要：**目录枚举 2.1×、整条扫描/建索引 1.34–1.36×、监听延迟约 10.5×且空闲 CPU 接近 0；正文搜索在本次测试环境中端到端耗时与 `mdfind` 基本持平，但去掉了子进程启动成本并修复了原查询表达式返回结果错误的问题。**

## 1. 测试环境与方法

| 项目 | 配置 |
| --- | --- |
| 机器 | Apple M1 Pro（8 核 / 16 GB），APFS |
| 系统 | macOS 27.3 |
| 构建 | `cargo ... --release`（workspace release 配置：`opt-level = "z"`、LTO、`codegen-units = 1`） |
| 数据 | 临时合成目录；30,000 个短名 `.txt` + 165 个目录（15 组 × 10 叶 × 200 文件，深度 3）用于扫描；4,112 个目录（截断到 4,096 个）用于监听轮询 |
| 口径 | 两轮独立运行；枚举/全量扫描各 3 轮取中位数，增量刷新 5 轮取中位数，监听轮询快照 7 轮取中位数，监听事件延迟 5 轮取中位数；全文搜索结果数为实际返回路径数 |
| 基准入口 | `src-tauri/crates/platform/examples/search_improvement_bench.rs`（本轮新增，可复现三块前后对照） |

复现命令（仓库根目录）：

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example search_improvement_bench --offline
```

原有两个单项基准仍保留：

```sh
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-core \
  --example macos_file_index_bench --offline
cargo run --manifest-path src-tauri/Cargo.toml --release -p flickdash-platform \
  --example watch_poll_bench --offline
```

## 2. 目录枚举与全量扫描/建索引

- **改造前**：`StdDirLister`，`std::fs::read_dir` 逐项 `std::fs::symlink_metadata`。
- **改造后**：`file_contents` 不再参与名称搜索；`fs_scan::list_dir_fast` 在 macOS 使用 `getattrlistbulk` 批量读取名称、类型、mtime、大小，单次 64 KiB 缓冲；异常自动回退旧路径。

| 指标 | 改造前（两轮） | 改造后（两轮） | 提升 |
| --- | --- | --- | --- |
| 目录枚举 30,165 项 | 71.4 / 72.2 ms | 33.8 / 34.1 ms | **2.11–2.12×** |
| 全量扫描 + `FileIndex` 构建 | 156.9 / 159.8 ms | 117.1 / 117.3 ms | **1.34–1.36×** |
| 单叶目录增量刷新（含全量索引重建） | 72.6 / 73.6 ms | 71.2 / 72.9 ms | **约 1.02×，基本持平** |
| 两种枚举器的 `FileIndex` 逐项一致性 | — | `same_entries = true`（两轮） | 无行为差异 |

**结论**：批量枚举本身收益明确（约 **2×**），整条扫描/建索引提升约 **1/3**。单叶增量刷新耗时几乎不变，原因是当前增量路径仍会重建共享的 `FileIndex`（约 70 ms 主体），目录枚举只占很小一部分；这部分不是本次三项改造的优化目标，后续若要继续降低增量刷新延迟，应针对内存索引重建而不是继续优化目录 syscall。

## 3. 文件变更监听（mtime 轮询 vs FSEvents）

- **改造前**：每 2 秒递归遍历最多 4,096 个目录，逐目录读取 mtime 做快照。
- **改造后**：每个授权根一条 FSEvents 流（目录粒度，0.2 s latency，dispatch queue）；流不可用时才回退 mtime 轮询。

| 指标（4,096 目录） | 改造前（两轮） | 改造后（两轮） | 提升 |
| --- | --- | --- | --- |
| 单次全量 mtime 快照 | 81.3 / 81.6 ms | —（事件驱动，不做周期遍历） | — |
| 6 秒观察窗口内本进程 CPU 时间 | 348.7 / 358.0 ms（3 次轮询，窗口 6.37–6.39 s） | 0.1 / 0.1 ms（空闲 6.00–6.01 s） | **约 3,500×** |
| 文件变更到监听方可见（最坏相位） | 2,102 / 2,117 ms（2 s 轮询间隔 + 快照） | 199.2 / 200.6 ms（中位数） | **10.5–10.6×** |

说明：改造前的 6 秒窗口模拟旧 watcher 的 `每 2 秒快照一次` 逻辑（窗口内 3 次快照）；改造后的空闲窗口运行真实 `FsWatcher`（FSEvents 流保持打开、无文件变更）。延迟都以单次文件写入到监听方 `take_snapshot()` 可见的时间计算。

**结论**：FSEvents 把周期性的目录遍历成本从“约每 2 秒 5–6% 单核”降到接近零（本进程 CPU 0.1 ms / 6 s），并把变更感知延迟从最坏约 2.1 秒降到约 **0.2 秒**（与配置的 0.2 s latency 一致），是三项改造中**用户感受和常驻开销收益最大的一项**。

## 4. 正文搜索（`mdfind` 子进程 vs `NSMetadataQuery`）

- **改造前**：每个授权根启动 `/usr/bin/mdfind -0 -onlyin <root> <expression>`。
- **改造后**：进程内 `NSMetadataQuery`（独立 `NSOperationQueue`、`CONTAINS[cd] %@` 参数化谓词、监听 `DidFinishGathering`、12 s 超时/取消/24 MB 输出上限），仅在构造或启动失败时回退 `/usr/bin/mdfind`。

### 4.1 实际 Spotlight 索引查询（workspace 范围）

查询词：`flickdash`；范围：`/Users/jerry/Project/flickdash`。

| 指标 | 改造前 `mdfind` | 改造后 `NSMetadataQuery` | 对比 |
| --- | --- | --- | --- |
| 两轮中位耗时 | 1,539.7 / 1,515.2 ms（2229 条） | 1,532.5 / 1,566.5 ms（2292 条） | 基本持平（±3%） |
| 单次返回条数 | 2229 条 | 2292 条 | 新路径多命中；旧路径不支持完整 `[cd]` 语义 |

### 4.2 快速返回场景（临时空目录，隔离进程启动成本）

| 指标 | 改造前 `mdfind` | 改造后 `NSMetadataQuery` | 提升 |
| --- | --- | --- | --- |
| 空结果查询耗时（5 轮中位数，两轮） | 50.5 / 50.6 ms | 0.6 / 0.7 ms | **约 70–79×**（绝对节省约 50 ms） |

### 4.3 重要的正确性发现

改造前生成的原表达式 `kMDItemTextContent ==[cd] "*flickdash*"` 在本机 macOS 27.3 上语义异常：`mdfind` 只返回 3 条（且与本轮新路径的 2,292 条不一致），在 `mdfind` 与新 `NSMetadataQuery` 字符串解析器下都不可作为正确查询使用；新实现改为 `NSPredicate` 参数化 `CONTAINS[cd] %@`，实测可正确返回大小写/重音不敏感的子串匹配结果。因此在正文搜索上，**本轮收益主要是正确性修复 + 去掉 ~50 ms 子进程启动成本**。

**正文搜索结论**：
- 在本机当前 Spotlight/mds 状态下，`kMDItemTextContent` 查询本体存在约 1.4–1.5 s 的服务端固定延迟（即使空结果或极小目录），因此 workspace 端到端对比中 `NSMetadataQuery` **没有测出比 `mdfind` 更快**（两轮均约 1.5 s，差异在波动范围内）。
- 在查询本身快速返回时，去掉 `/usr/bin/mdfind` 子进程可将约 50 ms 固定开销降到 1 ms 以内。
- 若目标是达到 Windows 原生 COM helper 约 25 ms 量级，需要绕开 Spotlight 服务端，不做系统索引查询、而改为应用自有正文倒排/FTS 索引（需额外磁盘、增量维护与授权目录正文读取，属于后续独立方案，不在本次三项改造内）。

## 5. 总结论

1. **目录枚举**：`getattrlistbulk` 明确有效，30k 合成树枚举 **2.1×**、整条扫描/建索引 **1.34–1.36×**，输出逐项一致。
2. **变更监听**：FSEvents 明确有效，4,096 目录树空闲 6 秒本进程 CPU **0.35 s → 0.1 ms**，变更延迟最坏 **约 2.1 s → 约 0.2 s（约 10.5×）**。
3. **正文搜索**：本机没有测到 Spotlight 端到端延迟提升（服务端约 1.5 s 主导），但消除了子进程启动成本（空查询 **50 ms → 0.7 ms**）并修复了原表达式返回错误结果的问题；真正的数量级提升需后续自建正文索引。
4. **单叶增量刷新**：整体约 72 ms 基本持平，瓶颈是共享内存索引重建而非目录枚举，需与本次三项分开评估。
5. **未验证/边界**：未做真实 10 万+ 用户目录、外置/网络/压缩卷、TCC 拒绝与 Full Disk Access、Spotlight 关闭场景和真实 UI 端到端计时；Windows 侧对比数据来自同日 Windows 主机报告，硬件与文件系统不同，不直接等同跨平台严格倍率。

## 6. 两轮原始输出（Release）

```json
{"enumeration":{"entries":30165,"old_enum_ms":72.2,"new_enum_ms":34.1,"enum_speedup":2.12,"old_scan_ms":159.8,"new_scan_ms":117.3,"scan_speedup":1.36,"same_entries":true,"old_incremental_ms":72.6,"new_incremental_ms":71.2},"watch":{"directories":4096,"old_snapshot_ms":81.6,"old_cpu_ms":348.7,"old_window_ms":6373.5,"new_cpu_ms":0.1,"new_window_ms":6004.6,"old_worst_latency_ms":2117.0,"new_latency_ms":199.2,"latency_speedup":10.6},"content":{"workspace_native_ms":1532.5,"workspace_native_count":2292,"workspace_mdfind_ms":1539.7,"workspace_mdfind_count":2229,"old_expression_mdfind_ms":191.3,"old_expression_mdfind_count":3,"empty_native_ms":0.6,"empty_mdfind_ms":50.5,"empty_speedup":79.40},"total_ms":36415.8}
{"enumeration":{"entries":30165,"old_enum_ms":71.4,"new_enum_ms":33.8,"enum_speedup":2.11,"old_scan_ms":156.9,"new_scan_ms":117.1,"scan_speedup":1.34,"same_entries":true,"old_incremental_ms":73.6,"new_incremental_ms":72.9},"watch":{"directories":4096,"old_snapshot_ms":81.3,"old_cpu_ms":358.0,"old_window_ms":6390.2,"new_cpu_ms":0.1,"new_window_ms":6010.0,"old_worst_latency_ms":2102.0,"new_latency_ms":200.6,"latency_speedup":10.5},"content":{"workspace_native_ms":1566.5,"workspace_native_count":2292,"workspace_mdfind_ms":1515.2,"workspace_mdfind_count":2229,"old_expression_mdfind_ms":87.4,"old_expression_mdfind_count":3,"empty_native_ms":0.7,"empty_mdfind_ms":50.6,"empty_speedup":70.27},"total_ms":35786.2}
```
