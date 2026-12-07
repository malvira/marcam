# win-full-speed.ps1 -RootPid <pid> [-Priority AboveNormal]
# (Windows, nobody at the PC: background processes get EcoQoS, parked on the E-cores and clocked
# down; a full run took 3x as long at 50% CPU.) While <pid> lives, every test process (node, headless Chrome, the engine's tests) is taken
# out of power throttling (PROCESS_POWER_THROTTLING_EXECUTION_SPEED off, timer resolution kept) and
# raised to the given priority, every 3 s, new ones included. No affinity: the whole CPU is used.
param([Parameter(Mandatory = $true)][int]$RootPid, [string]$Priority = "AboveNormal", [string]$Log = "")

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class FullSpeed {
  [StructLayout(LayoutKind.Sequential)]
  public struct PPT { public uint Version; public uint ControlMask; public uint StateMask; }
  [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenProcess(uint access, bool inherit, int pid);
  [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetProcessInformation(IntPtr h, int cls, ref PPT info, uint size);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
  // ProcessPowerThrottling = 4; EXECUTION_SPEED = 1, IGNORE_TIMER_RESOLUTION = 4: controlled, state off
  public static bool Unthrottle(int pid) {
    IntPtr h = OpenProcess(0x0200 /* PROCESS_SET_INFORMATION */, false, pid);
    if (h == IntPtr.Zero) return false;
    PPT p = new PPT { Version = 1, ControlMask = 1 | 4, StateMask = 0 };
    bool ok = SetProcessInformation(h, 4, ref p, (uint)Marshal.SizeOf(typeof(PPT)));
    CloseHandle(h);
    return ok;
  }
}
"@

$last = 0
# (the tree alone is not enough: msys bash starts its programs without Windows' parent link, so the
# test processes are found by what they are: node, headless Chrome, the engine's tests and servers)
$isTest = { param($p) $c = "$($p.CommandLine)"; $e = "$($p.ExecutablePath)"
  ($p.Name -eq "node.exe") -or ($p.Name -eq "chrome.exe" -and $c -match "--headless") -or ($e -match '\\target\\(debug|release)\\') -or
  ($p.Name -match "^(cargo|rustc|marcam|wasm-pack|wasm-bindgen|python)\.exe$" -and $c -match "marcam|cargo|rustc|serve\.py") }
while (Get-Process -Id $RootPid -ErrorAction SilentlyContinue) {
  $n = 0
  $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CommandLine, ExecutablePath)
  # (a headless Chrome's renderers, GPU and utility processes do not say --headless: they are its
  # children, and the renderers are the ones Chrome itself drops to idle priority)
  $headless = @{}
  foreach ($p in $all) { if ($p.Name -eq "chrome.exe" -and "$($p.CommandLine)" -match "--headless") { $headless[[int]$p.ProcessId] = 1 } }
  foreach ($p in $all) {
    if (-not ((& $isTest $p) -or ($p.Name -eq "chrome.exe" -and $headless.ContainsKey([int]$p.ParentProcessId)))) { continue }
    $id = [int]$p.ProcessId; $n++
    # (Chrome may ask for EcoQoS or a lower priority again on its own: set again every pass)
    [void][FullSpeed]::Unthrottle($id)
    try { $q = Get-Process -Id $id -ErrorAction Stop; if ("$($q.PriorityClass)" -ne $Priority) { $q.PriorityClass = $Priority } } catch {}
  }
  $now = [int](Get-Date -UFormat %s)
  if ($Log -and $now - $last -ge 60) { $last = $now; "$((Get-Date).ToUniversalTime().ToString('HH:mm:ss')) $n test processes at full speed" | Out-File -Append -Encoding utf8 $Log }
  Start-Sleep -Seconds 3
}
