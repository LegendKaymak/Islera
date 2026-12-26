# Runs the packed Islera on a machine nobody uses and keeps what it did in
# "trial": pictures of the screen and its log. Fails if it ends by itself, if
# a picture can't be drawn, or if Windows' taskbar doesn't come back.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$dir = (Resolve-Path dist/Islera).Path
$exe = "$dir\islera.exe"
$out = (New-Item trial -ItemType Directory -Force).FullName
# The very program that was tried is kept with what it did.
Copy-Item $exe $out
$wrong = [Collections.Generic.List[string]]::new()

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Desk {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, uint data, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string cls, string name);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
    public static void Keys(params byte[] keys) {
        foreach (byte k in keys) keybd_event(k, 0, 0, UIntPtr.Zero);
        for (int i = keys.Length - 1; i >= 0; i--) keybd_event(keys[i], 0, 2, UIntPtr.Zero);
    }
    public static void Click(int x, int y, bool right) {
        SetCursorPos(x, y);
        System.Threading.Thread.Sleep(400);
        mouse_event(right ? 8u : 2u, 0, 0, 0, UIntPtr.Zero);
        mouse_event(right ? 16u : 4u, 0, 0, 0, UIntPtr.Zero);
    }
    public static bool Taskbar() { IntPtr h = FindWindowW("Shell_TrayWnd", null); return h != IntPtr.Zero && IsWindowVisible(h); }
}
'@
[void][Desk]::SetProcessDPIAware()
# This Windows comes with its animations off; most have them on.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Moves {
    [DllImport("user32.dll", EntryPoint = "SystemParametersInfoW")] static extern bool Set(uint what, uint n, IntPtr on, uint f);
    public static bool On() { return Set(0x1043, 0, (IntPtr)1, 2); }
}
'@
Write-Host "Animations on: $([Moves]::On())"
if (Get-Command Set-DisplayResolution -ErrorAction SilentlyContinue) { Set-DisplayResolution 1920 1080 -Force -ErrorAction SilentlyContinue }

function Picture($name) {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = [Drawing.Bitmap]::new($s.Width, $s.Height)
    $g = [Drawing.Graphics]::FromImage($b)
    try { $g.CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size); $b.Save("$out\$name.png") } catch { Write-Host "no picture ${name}: $_" }
    $g.Dispose(); $b.Dispose()
}

# Without settings: a second start, with what the first has kept.
function Start-Islera($config, $with) {
    if (-not $config) { return Start-Process $exe -PassThru }
    Remove-Item "$dir\data" -Recurse -Force -ErrorAction SilentlyContinue
    New-Item "$dir\data" -ItemType Directory | Out-Null
    $config | ConvertTo-Json -Depth 6 | Set-Content "$dir\data\config.json"
    if ($with) { Start-Process $exe $with -PassThru } else { Start-Process $exe -PassThru }
}

function Stop-Islera($name, $p) {
    $p.Refresh()
    if ($p.HasExited) { $wrong.Add("${name}: it ended by itself, code $($p.ExitCode)") } else {
        Write-Host ('{0}: {1:N0} MB in use, {2:N0} MB own, {3:N1} s of processor time' -f $name, ($p.WorkingSet64 / 1MB), ($p.PrivateMemorySize64 / 1MB), $p.TotalProcessorTime.TotalSeconds)
        # The hard way: its watchdog has to give the taskbar back.
        Stop-Process $p
        Start-Sleep 5
    }
    if ($hadTaskbar -and -not [Desk]::Taskbar()) { $wrong.Add("${name}: Windows' taskbar didn't come back") }
    Get-Process islera -ErrorAction SilentlyContinue | Stop-Process
    $log = Get-Content "$dir\data\islera.log" -Raw
    Copy-Item "$dir\data\islera.log" "$out\$name.log"
    Write-Host "---- $name ----`n$log"
    if ($log -notmatch 'ready after') { $wrong.Add("${name}: it never was ready") }
    if ($log -match 'PANIC|drawing failed|be drawn and stays away|graphics, dock') { $wrong.Add("${name}: see its log") }
}

# How much of the screen's foot Windows keeps free; the dock's own strip is 68.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Foot {
    [StructLayout(LayoutKind.Sequential)] struct R { public int l, t, r, b; }
    [DllImport("user32.dll")] static extern bool SystemParametersInfoW(uint what, uint n, ref R r, uint f);
    [DllImport("user32.dll")] static extern int GetSystemMetrics(int i);
    public static int Kept() { R r = new R(); SystemParametersInfoW(0x30, 0, ref r, 0); return GetSystemMetrics(1) - r.b; }
}
'@
function Foot($name) {
    $kept = [Foot]::Kept()
    Write-Host "${name}: $kept pixels kept free at the screen's foot"
    if ($kept -gt 75) { $wrong.Add("${name}: $kept pixels are kept free at the foot") }
}

function Config($theme, $more = @{}) {
    $c = @{ version = 5; general = @{ welcomed = $true; language = 'tr'; updates = 'off' }; appearance = @{ theme = $theme }; dock = @{ enabled = $true; replace_taskbar = $true } }
    foreach ($k in $more.Keys) { $c[$k] = $more[$k] }
    $c
}

$ctrl, $alt, $h, $win, $esc = 0x11, 0x12, 0x48, 0x5B, 0x1B
$hadTaskbar = [Desk]::Taskbar()
$s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$middle = [int]($s.Width / 2)
function Count($name, $secs) { Start-Process "dist\shown.exe" $secs -PassThru -NoNewWindow -RedirectStandardOutput "$out\$name.txt" }
foreach ($which in 'old', 'new', 'timer', 'old', 'new', 'timer') {
    $n++
    $env:ISLERA_TIMER = if ($which -eq 'timer') { '1' } else { $null }
    Copy-Item "dist\$($which -replace 'timer', 'new').exe" $exe -Force
    $p = Start-Islera (Config 'hyper-glass')
    Start-Sleep 9
    $c = Count "$n-$which-island" 18
    for ($i = 0; $i -lt 20; $i++) { [Desk]::Keys($ctrl, $alt, $h); Start-Sleep -Milliseconds 900 }
    $c.WaitForExit()
    $c = Count "$n-$which-dock" 5
    for ($i = 0; $i -lt 300; $i++) { [void][Desk]::SetCursorPos($middle - 200 + 400 * [Math]::Abs(($i % 80) - 40) / 40, $s.Height - 30); Start-Sleep -Milliseconds 15 }
    $c.WaitForExit()
    [void][Desk]::SetCursorPos($middle, 400)
    Start-Sleep 28
    Picture "$n-$which-rest"
    Stop-Islera "$n-$which-motion" $p
}
foreach ($which in 'old', 'new', 'timer') {
    $env:ISLERA_TIMER = if ($which -eq 'timer') { '1' } else { $null }
    Copy-Item "dist\$($which -replace 'timer', 'new').exe" $exe -Force
    Remove-Item "$dir\data" -Recurse -Force -ErrorAction SilentlyContinue
    $p = Start-Islera
    Start-Sleep 1
    $c = Count "i-$which-intro" 9
    $c.WaitForExit(); Picture "i-$which-intro"
    $c = Count "i-$which-over" 3
    [Desk]::Keys(0x0D); $c.WaitForExit(); Picture "i-$which-setup"
    Start-Sleep 48
    Stop-Islera "$which-intro" $p
}
Get-ChildItem $out -Filter *.txt | Sort-Object Name | ForEach-Object { "SHOWN $($_.BaseName): $(Get-Content $_.FullName)" }
$wrong
