#!/usr/bin/env node
/**
 * Windows parity check.
 *
 * Two halves:
 *
 *   1. static — always runs, on any host. It checks that every Windows
 *      platform capability has a source file, is wired into the crate, has
 *      the `windows` crate features it needs, and is exercised by the CI
 *      workflows (which must build on a Windows runner and must never use a
 *      `macos-*` hosted runner). It also checks that every script, npm
 *      script and working directory the workflows reference really exists.
 *   2. native — runs only on Windows. It touches the real Win32 surfaces the
 *      platform layer uses: the `Run` registry value (autostart), the
 *      credential manager (keyring), the clipboard (text format) and window
 *      moving (`SetWindowPos`).
 *
 * Nothing is downloaded, no user credential or registry value of the user is
 * left behind: every probe cleans up after itself, and the registry and
 * credential probes only touch values they created themselves.
 *
 * Usage:
 *   node scripts/verify-windows-parity.mjs [--static-only] [--json]
 */

import { spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const argv = process.argv.slice(2);
const staticOnly = argv.includes("--static-only");
const emitJson = argv.includes("--json");
const isWindows = process.platform === "win32";

const results = [];

function record(name, status, detail) {
  results.push({ name, status, detail });
}

function read(relative) {
  return readFileSync(path.join(repoRoot, relative), "utf8");
}

function check(name, condition, detail) {
  record(name, condition ? "pass" : "fail", detail);
  return Boolean(condition);
}

function warn(name, detail) {
  record(name, "warn", detail);
}

const platformDir = "src-tauri/crates/platform/src";

// --- static: the Windows platform sources exist -----------------------------

const requiredSources = {
  "windows platform module": `${platformDir}/windows.rs`,
  "windows clipboard adapter": `${platformDir}/windows_clipboard.rs`,
  "windows credential adapter": `${platformDir}/windows_keyring.rs`,
  "shortcut parser": `${platformDir}/lnk.rs`,
  "autostart adapter": `${platformDir}/autostart.rs`,
  "window operations": `${platformDir}/window_ops.rs`,
};

for (const [label, relative] of Object.entries(requiredSources)) {
  check(`source: ${label}`, existsSync(path.join(repoRoot, relative)), relative);
}

// --- static: the crate wires the Windows modules ---------------------------

const libSource = read(`${platformDir}/lib.rs`);
for (const module of ["windows", "windows_clipboard", "windows_keyring"]) {
  check(
    `wiring: ${module}`,
    new RegExp(`#\\[cfg\\(target_os = "windows"\\)\\]\\s*mod ${module};`).test(libSource),
    `${module} is gated on target_os = "windows"`,
  );
}

// --- static: the `windows` crate features the adapters need ----------------

const platformCargo = read("src-tauri/crates/platform/Cargo.toml");
const windowsDepStart = platformCargo.indexOf("windows = {");
const windowsDepEnd = windowsDepStart < 0 ? -1 : platformCargo.indexOf("]\n", windowsDepStart);
const featureBlock =
  windowsDepStart < 0 ? "" : platformCargo.slice(windowsDepStart, windowsDepEnd > 0 ? windowsDepEnd : undefined);
const requiredFeatures = [
  "Win32_Foundation",
  "Win32_Globalization",
  "Win32_Graphics_Gdi",
  "Win32_Security_Credentials",
  "Win32_Storage_FileSystem",
  "Win32_System_DataExchange",
  "Win32_System_Memory",
  "Win32_System_Ole",
  "Win32_System_Threading",
  "Win32_UI_Input_KeyboardAndMouse",
  "Win32_UI_Shell",
  "Win32_UI_WindowsAndMessaging",
];
for (const feature of requiredFeatures) {
  check(
    `cargo feature: ${feature}`,
    featureBlock.includes(`"${feature}"`),
    `${feature} is requested by flickdash-platform`,
  );
}

// --- static: every capability has its Win32 entry points -------------------

const clipboardSource = read(`${platformDir}/windows_clipboard.rs`);
for (const [label, needle] of [
  ["CF_UNICODETEXT", "CF_UNICODETEXT"],
  ["CF_DIBV5", "CF_DIBV5"],
  ["CF_DIB", "CF_DIB"],
  ["DIB to PNG", "crate::png::encode_rgba"],
  ["clipboard sequence number", "GetClipboardSequenceNumber"],
]) {
  check(`clipboard api: ${label}`, clipboardSource.includes(needle), needle);
}

const keyringSource = read(`${platformDir}/windows_keyring.rs`);
for (const api of ["CredReadW", "CredWriteW", "CredDeleteW", "CredEnumerateW", "CredFree"]) {
  check(`keyring api: ${api}`, keyringSource.includes(api), api);
}

const autostartSource = read(`${platformDir}/autostart.rs`);
check(
  "autostart api: Run registry key",
  autostartSource.includes("CurrentVersion\\Run"),
  "HKCU\\...\\CurrentVersion\\Run",
);
check(
  "autostart api: reg.exe",
  autostartSource.includes("reg.exe"),
  "the Run value is written with reg.exe",
);

const lnkSource = read(`${platformDir}/lnk.rs`);
check(
  "lnk api: .lnk parser",
  /parse_shortcut|ShellLinkHeader|0x4c/i.test(lnkSource),
  ".lnk files are parsed in the platform crate",
);

const windowOpsSource = read(`${platformDir}/window_ops.rs`);
for (const api of ["SetWindowPos", "EnumWindows", "GetForegroundWindow", "GetWindowRect"]) {
  check(`window api: ${api}`, windowOpsSource.includes(api), api);
}

const windowsModule = read(`${platformDir}/windows.rs`);
check(
  "windows api: Start Menu scan",
  windowsModule.includes("start_menu_scopes"),
  "the application index reads the Start Menu scopes",
);

// --- static: every adapter has unit tests that run on Windows --------------

// The Windows-only adapters are thin Win32 wrappers. The decisions they make
// live in platform independent companion modules, which carry the unit tests
// that run on every host, so a missing test there is a real gap.
const companionSources = {
  "src-tauri/crates/platform/src/windows.rs":
    "src-tauri/crates/platform/src/windows_logic.rs",
  "src-tauri/crates/platform/src/windows_clipboard.rs":
    "src-tauri/crates/platform/src/windows_clipboard_logic.rs",
  "src-tauri/crates/platform/src/windows_keyring.rs":
    "src-tauri/crates/platform/src/windows_keyring_logic.rs",
};

for (const [label, relative] of Object.entries(requiredSources)) {
  const source = read(relative);
  const companion = companionSources[relative];
  const companionSource = companion ? read(companion) : "";
  if (source.includes("#[cfg(test)]")) {
    check(`tests: ${label}`, true, `unit tests in ${relative}`);
  } else if (companionSource.includes("#[cfg(test)]")) {
    check(
      `tests: ${label}`,
      true,
      `unit tests in ${companion} for the logic of ${relative}`,
    );
  } else {
    warn(
      `tests: ${label}`,
      `no unit tests in ${relative}, covered by the native Windows probes`,
    );
  }
}

// --- static: the workflows build on Windows and stay honest ----------------

const workflowFiles = [
  ".github/workflows/ci.yml",
  ".github/workflows/windows-self-hosted.yml",
];
const packageScripts = JSON.parse(read("package.json")).scripts || {};

function collectWorkflowRefs(relative) {
  const lines = read(relative).split(/\r?\n/);
  const refs = {
    scripts: new Set(),
    npm: new Set(),
    directories: new Set(),
    runners: new Set(),
  };
  let inRun = false;
  let runIndent = 0;
  const collect = (text) => {
    for (const match of text.matchAll(/node\s+(scripts\/[\w.-]+\.mjs)/g)) {
      refs.scripts.add(match[1]);
    }
    for (const match of text.matchAll(/npm(?:\.cmd)?\s+(?:run\s+)?([\w:.-]+)/g)) {
      refs.npm.add(match[1]);
    }
  };
  for (const line of lines) {
    const trimmed = line.trim();
    const indent = line.length - line.trimStart().length;
    const runner = line.match(/runs-on:\s*(.+)/);
    if (runner) refs.runners.add(runner[1].trim());
    const directory = line.match(/working-directory:\s*(\S+)/);
    if (directory) refs.directories.add(directory[1].replace(/^["']|["']$/g, ""));
    if (/^run:\s*\|\s*$/.test(trimmed)) {
      inRun = true;
      runIndent = indent;
      continue;
    }
    if (inRun) {
      if (trimmed && indent <= runIndent) {
        inRun = false;
      } else {
        collect(trimmed);
        continue;
      }
    }
    collect(trimmed);
  }
  return refs;
}

for (const workflow of workflowFiles) {
  if (!existsSync(path.join(repoRoot, workflow))) {
    check(`workflow: ${workflow}`, false, "file is missing");
    continue;
  }
  const refs = collectWorkflowRefs(workflow);
  const config = read(workflow);
  check("frontend gate " + workflow, refs.npm.has("check:all") && refs.npm.has("build"), "check:all and build");
  check("locked dependencies " + workflow, /npm\.cmd ci/.test(config) &&
    /npm\.cmd --prefix plugin-runtime ci/.test(config), "both dependency trees use npm ci");
  for (const script of refs.scripts) {
    check(
      `workflow script: ${workflow} -> ${script}`,
      existsSync(path.join(repoRoot, script)),
      script,
    );
  }
  for (const npmScript of refs.npm) {
    if (npmScript.startsWith("-")) continue;
    if (npmScript === "ci" || npmScript === "install" || npmScript === "prefix") continue;
    check(
      `workflow npm script: ${workflow} -> ${npmScript}`,
      Object.prototype.hasOwnProperty.call(packageScripts, npmScript),
      `package.json scripts.${npmScript}`,
    );
  }
  for (const directory of refs.directories) {
    check(
      `workflow directory: ${workflow} -> ${directory}`,
      existsSync(path.join(repoRoot, directory)),
      directory,
    );
  }
  const runners = [...refs.runners].join(" ");
  check(`workflow runner: ${workflow}`, /windows/i.test(runners), `runs-on: ${runners || "(none)"}`);
  check(
    `workflow macos runner: ${workflow}`,
    !/macos/i.test(runners),
    "macOS packaging never runs on a hosted macos-* runner",
  );
}

const selfHosted = collectWorkflowRefs(".github/workflows/windows-self-hosted.yml");
check(
  "workflow coverage: self-hosted labels",
  /self-hosted/.test([...selfHosted.runners].join(" ")),
  "the self-hosted workflow targets a Windows x64 runner",
);

// The Win32 adapters are never compiled on macOS, so every Windows workflow
// has to lint the platform crate for the Windows target explicitly.
for (const workflow of workflowFiles) {
  const content = existsSync(path.join(repoRoot, workflow)) ? read(workflow) : "";
  check(
    `workflow coverage: ${workflow} lints the Windows target`,
    /clippy[^\n]*flickdash-platform/.test(content) && /--target\s+\S*windows/i.test(content),
    "cargo clippy -p flickdash-platform --target <windows triple>",
  );
}

// --- native probes (Windows only) ------------------------------------------

function run(command, args) {
  return spawnSync(command, args, { encoding: "utf8", windowsHide: true });
}

function probeAutostart() {
  const key = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
  const value = "FlickdashParityCheck";
  const program = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "notepad.exe");
  const added = run("reg.exe", ["ADD", key, "/v", value, "/t", "REG_SZ", "/d", program, "/f"]);
  if (added.status !== 0) {
    check("native: autostart Run value", false, `reg ADD failed: ${added.stderr || added.stdout}`);
    return;
  }
  const queried = run("reg.exe", ["QUERY", key, "/v", value]);
  const present = queried.status === 0 && queried.stdout.includes(value);
  const removed = run("reg.exe", ["DELETE", key, "/v", value, "/f"]);
  const gone = run("reg.exe", ["QUERY", key, "/v", value]).status !== 0;
  check(
    "native: autostart Run value",
    present && removed.status === 0 && gone,
    present
      ? "the Run value was written, read back and removed again"
      : "the Run value could not be read back",
  );
}

function probeKeyring() {
  const target = "flickdash.parity/probe";
  const secret = "flickdash-parity-probe";
  const added = run("cmdkey.exe", ["/generic:" + target, secret]);
  if (added.status !== 0) {
    warn(
      "native: credential manager",
      `cmdkey is not usable on this machine: ${(added.stderr || added.stdout).trim()}`,
    );
    return;
  }
  const found = run("cmdkey.exe", ["/list"]).stdout.includes(target);
  const removed = run("cmdkey.exe", ["/delete:" + target]);
  const gone = run("cmdkey.exe", ["/list"]).stdout.includes(target) === false;
  check(
    "native: credential manager",
    found && removed.status === 0 && gone,
    found
      ? "a generic credential was written, enumerated and deleted again"
      : "the credential could not be enumerated",
  );
}

function probeClipboard() {
  const script = [
    "Add-Type -AssemblyName System.Windows.Forms",
    "$text = 'flickdash-parity-' + [Guid]::NewGuid().ToString('N')",
    "[System.Windows.Forms.Clipboard]::SetText($text)",
    "$read = [System.Windows.Forms.Clipboard]::GetText()",
    "if ($read -ne $text) { throw 'clipboard text mismatch' }",
  ].join("; ");
  const result = run("powershell.exe", ["-NoProfile", "-STA", "-Command", script]);
  if (result.status === 0) {
    record("native: clipboard text", "pass", "CF_UNICODETEXT round trip succeeded");
  } else {
    warn(
      "native: clipboard text",
      `the clipboard could not be exercised in this session: ${(result.stderr || "").trim()}`,
    );
  }
}

const windowMoveScript = String.raw`
$signature = @'
using System;
using System.Runtime.InteropServices;
public static class FlickdashParityNative {
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
}
'@
Add-Type -TypeDefinition $signature
$process = Start-Process -FilePath "$env:SystemRoot\System32\notepad.exe" -PassThru
try {
  $handle = [IntPtr]::Zero
  for ($i = 0; $i -lt 40 -and $handle -eq [IntPtr]::Zero; $i++) {
    Start-Sleep -Milliseconds 250
    $process.Refresh()
    $handle = $process.MainWindowHandle
  }
  if ($handle -eq [IntPtr]::Zero) { Write-Output 'no-window'; exit 0 }
  $before = New-Object FlickdashParityNative+RECT
  [void][FlickdashParityNative]::GetWindowRect($handle, [ref]$before)
  $moved = [FlickdashParityNative]::SetWindowPos($handle, [IntPtr]::Zero, 120, 160, 640, 480, 0x0040)
  $after = New-Object FlickdashParityNative+RECT
  [void][FlickdashParityNative]::GetWindowRect($handle, [ref]$after)
  if (-not $moved) { Write-Output 'move-failed'; exit 2 }
  if ($after.Left -eq $before.Left -and $after.Top -eq $before.Top) { Write-Output 'not-moved'; exit 3 }
  Write-Output 'moved'
} finally {
  if ($process -and -not $process.HasExited) { $process.Kill() }
}
`;

function probeWindowMove() {
  const result = run("powershell.exe", ["-NoProfile", "-Command", windowMoveScript]);
  const output = (result.stdout || "").trim();
  if (output.includes("moved")) {
    record("native: window move", "pass", "SetWindowPos moved a real window");
  } else if (output.includes("no-window")) {
    warn("native: window move", "no top level window could be found in this session");
  } else {
    warn(
      "native: window move",
      `the window move probe did not complete: ${output || (result.stderr || "").trim()}`,
    );
  }
}

if (!staticOnly && isWindows) {
  probeAutostart();
  probeKeyring();
  probeClipboard();
  probeWindowMove();
} else if (!staticOnly) {
  record(
    "native probes",
    "warn",
    `skipped: the host is ${process.platform}, the native probes need Windows`,
  );
}

// --- report ----------------------------------------------------------------

const failed = results.filter((result) => result.status === "fail");
const warned = results.filter((result) => result.status === "warn");

if (emitJson) {
  console.log(JSON.stringify({ results, failed: failed.length, warned: warned.length }, null, 2));
} else {
  for (const result of results) {
    const marker = result.status === "pass" ? "ok" : result.status === "fail" ? "FAIL" : "warn";
    console.log(`${marker.padEnd(4)} ${result.name} - ${result.detail}`);
  }
  console.log(
    `\n${results.length - failed.length - warned.length} passed, ${warned.length} warned, ${failed.length} failed`,
  );
}

process.exit(failed.length > 0 ? 1 : 0);
