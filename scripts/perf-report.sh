#!/bin/bash
# Collects the numbers that go into docs/STATUS.md and docs/ACCEPTANCE.md.
#
# The script never shows a window and never takes the focus: it only reads the
# existing bundle output, runs the release performance unit tests and the
# latency counter self test. Pass --skip-build to reuse whatever is already
# built, or --build to run `npm run app:build` first (takes several minutes).
#
# Usage: scripts/perf-report.sh [--build|--skip-build] [--skip-perf] [--out FILE]
set -euo pipefail
cd "$(dirname "$0")/.."

build=skip
perf=yes
out=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --build) build=yes ;;
        --skip-build) build=skip ;;
        --skip-perf) perf=skip ;;
        --out) out=${2:?--out needs a path}; shift ;;
        *) echo "unknown option: $1" >&2; exit 2 ;;
    esac
    shift
done

work=$(mktemp -d "$PWD/src-tauri/target/perf-report.XXXXXXXX")
report="$work/report.md"

size_of() {
    # macOS ships BSD stat, CI runs the same script on macOS runners.
    stat -f%z "$1" 2>/dev/null || stat -c%s "$1" 2>/dev/null || echo 0
}

dir_size() {
    # Kilobytes from du, reported as bytes so the MiB column keeps precision.
    echo $(( $(du -sk "$1" | cut -f1) * 1024 ))
}

bytes_to_mib() {
    awk -v bytes="$1" 'BEGIN { printf "%.2f", bytes / 1048576 }'
}

{
    echo "# 性能与体积报告"
    echo
    echo "- 生成时间：$(date '+%Y-%m-%d %H:%M:%S %Z')"
    echo "- 主机：$(uname -mrs)"
    echo "- 说明：本报告全部为机器可测项，不含真实物理热键与 Windows 实机数据。"
} >"$report"

if [[ $build == yes ]]; then
    echo "==> npm run app:build" >&2
    npm run app:build >"$work/build.log" 2>&1 || {
        echo "app:build failed; see $work/build.log" >&2
        tail -30 "$work/build.log" >&2
        exit 1
    }
fi

{
    echo
    echo "## 体积"
    echo
    echo "| 产物 | 大小 |"
    echo "| --- | --- |"
} >>"$report"

bundle_dir="src-tauri/target/release/bundle"
found_bundle=0
if [[ -d $bundle_dir ]]; then
    while IFS= read -r -d '' path; do
        found_bundle=1
        if [[ -d $path ]]; then
            bytes=$(dir_size "$path")
            echo "| \`$path\` | $(bytes_to_mib "$bytes") MiB（$((bytes / 1024)) KiB） |" >>"$report"
        else
            bytes=$(size_of "$path")
            echo "| \`$path\` | $(bytes_to_mib "$bytes") MiB（$bytes 字节） |" >>"$report"
        fi
    done < <(find "$bundle_dir" -maxdepth 3 \( -name '*.dmg' -o -name '*.app' \) -print0 | sort -z)
    # bundle/macos/Flickdash.app/Contents/Resources/plugin-runtime/runtime.cjs
    while IFS= read -r -d '' path; do
        bytes=$(size_of "$path")
        echo "| \`$path\`（插件运行时） | $(bytes_to_mib "$bytes") MiB（$bytes 字节） |" >>"$report"
    done < <(find "$bundle_dir" -maxdepth 7 -name 'runtime.cjs' -print0 | sort -z)
fi

exe="src-tauri/target/release/flickdash"
if [[ -f $exe ]]; then
    found_bundle=1
    bytes=$(size_of "$exe")
    echo "| \`$exe\`（可执行文件） | $(bytes_to_mib "$bytes") MiB（$bytes 字节） |" >>"$report"
fi

if [[ $found_bundle -eq 0 ]]; then
    echo "| — | 尚无 Release 产物：先跑 \`npm run app:build\` 或带 \`--build\` 重跑本脚本 |" >>"$report"
fi

dmg=$(find "$bundle_dir/dmg" -name '*.dmg' -print -quit 2>/dev/null || true)
budget=$((15 * 1024 * 1024))
{
    echo
    if [[ -n $dmg ]]; then
        dmg_bytes=$(size_of "$dmg")
        if [[ $dmg_bytes -le $budget ]]; then
            echo "主安装包预算（≤15 MB）：**达标**，\`$(basename "$dmg")\` 为 $dmg_bytes 字节。"
        else
            echo "主安装包预算（≤15 MB）：**超标**，\`$(basename "$dmg")\` 为 $dmg_bytes 字节。"
        fi
    else
        echo "主安装包预算（≤15 MB）：**待验**，未找到 DMG。"
    fi
} >>"$report"

{
    echo
    echo "## 本地匹配性能（Release 单测口径）"
    echo
} >>"$report"

run_perf_test() {
    local name=$1 label=$2
    local log="$work/$name.log"
    echo "==> cargo test --release $name" >&2
    if (cd src-tauri && cargo test --release --offline -p flickdash-core "$name" -- --nocapture) >"$log" 2>&1; then
        local lines
        lines=$(grep -E '10k entries' "$log" || true)
        if [[ -n $lines ]]; then
            while IFS= read -r line; do
                echo "- ${label}：\`$line\`（退出码 0）" >>"$report"
            done <<<"$lines"
        else
            echo "- ${label}：用例通过但未打印统计行，日志 \`$log\`（退出码 0）" >>"$report"
        fi
    else
        echo "- ${label}：**失败**，见 \`$log\`" >>"$report"
        tail -20 "$log" >&2
    fi
}

if [[ $perf == yes ]]; then
    run_perf_test search_latency_over_ten_thousand_entries "1 万条本地匹配（预算 Release P95 ≤20 ms）"
    run_perf_test empty_query_latency_over_ten_thousand_entries "1 万条空查询"
else
    echo "- 本轮用 \`--skip-perf\` 跳过了 Release 性能单测。" >>"$report"
fi

{
    echo
    echo "## 延迟脚本计数自检（不显示任何窗口）"
    echo
} >>"$report"

if [[ $perf == skip ]]; then
    echo "- 本轮用 \`--skip-perf\` 跳过了计数自检。" >>"$report"
elif [[ -x scripts/latency-run.sh ]]; then
    echo "==> scripts/latency-run.sh --self-test" >&2
    if bash scripts/latency-run.sh --self-test >"$work/latency-selftest.log" 2>&1; then
        echo "- \`scripts/latency-run.sh --self-test\`：通过（退出码 0）。" >>"$report"
    else
        echo "- \`scripts/latency-run.sh --self-test\`：**失败**，见 \`$work/latency-selftest.log\`。" >>"$report"
    fi
else
    echo "- \`scripts/latency-run.sh\` 不存在，跳过。" >>"$report"
fi

{
    echo
    echo "## 未覆盖项（需人工或实机）"
    echo
    echo "- 真实物理热键按压与真实口径 P95：合成按键无法触发系统全局热键。"
    echo "- 面板显示到可输入 P95：需要内建屏处于活动 Space 且未休眠，见 docs/BUILTIN_PREVIEW.md。"
    echo "- Windows NSIS/MSI 安装包体积与实机交互：本机无 Windows 环境。"
    echo "- 面板可见时 RSS、连续搜索、插件运行→退出一分钟的进程树：需向 WebView 注入真实输入。"
} >>"$report"

if [[ -n $out ]]; then
    cp "$report" "$out"
    echo "report written to $out" >&2
else
    cat "$report"
    echo >&2
    echo "work dir: $work" >&2
fi
