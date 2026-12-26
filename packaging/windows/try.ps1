# Runs the packed Islera on a machine nobody uses and keeps what it did in
# "trial": pictures of the screen and its log. Fails if it ends by itself, if
# a picture can't be drawn, or if Windows' taskbar doesn't come back.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
$dir = (Get-ChildItem dist -Directory | Select-Object -First 1).FullName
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
Write-Host "Windows' taskbar is there: $hadTaskbar"
Picture '0-before'

# The first start of all: the welcome.
Remove-Item "$dir\data" -Recurse -Force -ErrorAction SilentlyContinue
$p = Start-Process $exe -PassThru
foreach ($i in 1..6) { Start-Sleep -Milliseconds 1300; Picture "1-intro-$i" }
[Desk]::Keys(0x0D); foreach ($i in 1..4) { Start-Sleep -Milliseconds 150; Picture "1-leaves-$i" }
Start-Sleep 2; Picture '1-welcome'
Stop-Islera 'welcome' $p

# Everything once, and a minute of rest for the note of what it uses.
$p = Start-Islera (Config 'expressive')
Start-Sleep 8; Picture '2-closed'; Foot 'first start'
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 2; Picture '3-open'
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 2
$s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$middle = [int]($s.Width / 2)
# Where the dock's signs are: this machine and the one before 11 have not the
# same programs pinned.
$ten = [Environment]::OSVersion.Version.Build -lt 22000
$at = if ($ten) { @{ start = -218; quick = 109; clock = 162 } } else { @{ start = -194; quick = 90; clock = 141 } }
# The dock's first button, with the icons this machine has.
[Desk]::Click($middle + $at.start, $s.Height - 29, $false); Start-Sleep 2; Picture '4-start'
[Desk]::Keys($esc); Start-Sleep 1
# The panels over the clock and the signs beside it, with something told.
# Only on this machine: somebody would allow it in Windows' settings.
$may = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\userNotificationListener'
foreach ($k in $may, "$may\NonPackaged", $may.Replace('HKCU:', 'HKLM:')) { New-Item $k -Force -ErrorAction SilentlyContinue | Out-Null; Set-ItemProperty $k Value Allow -ErrorAction SilentlyContinue }
Start-Process powershell -Wait -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', @'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$x = New-Object Windows.Data.Xml.Dom.XmlDocument
$x.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>Deneme bildirimi</text><text>Islera bunu kendi panelinde gosterir.</text></binding></visual></toast>')
$id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $x))
'@
[Desk]::Click($middle + $at.quick, $s.Height - 30, $false); Start-Sleep 5; Picture '4-quick'
[Desk]::Click($middle + $at.clock, $s.Height - 30, $false); Start-Sleep 5; Picture '4-notices'
[Desk]::Keys($esc); Start-Sleep 1
# The island's sections, one after the other.
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 1
foreach ($i in 1..12) { [Desk]::Click($middle - 218 + 36 * $i, 29, $false); Start-Sleep 2; Picture ('tab-{0:00}' -f $i) }
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 1
[Desk]::Click($middle, $s.Height - 40, $true); Start-Sleep 2; Picture '5-menu'
[Desk]::Keys($esc); Start-Sleep 22
Stop-Islera 'everything' $p

# The same once more, untouched: what it uses at rest.
$p = Start-Islera
Start-Sleep 64
Stop-Islera 'rest' $p
if (Test-Path "$dir\data\icons") { Copy-Item "$dir\data\icons" $out -Recurse }

# Liquid glass hides itself from pictures; its log says how it did.
$p = Start-Islera (Config 'liquid-glass')
Start-Sleep 6
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 3
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 20; Picture '6-liquid'
Stop-Islera 'liquid' $p
$p = Start-Islera
Start-Sleep 64
Stop-Islera 'liquid-rest' $p

# How evenly it moves: the island opens and closes, the pointer runs over the
# dock, and Start comes and goes. The log says how many pictures came late.
$p = Start-Islera (Config 'hyper-glass')
Start-Sleep 12
for ($i = 0; $i -lt 16; $i++) { [Desk]::Keys($ctrl, $alt, $h); Start-Sleep -Milliseconds 900 }
for ($i = 0; $i -lt 240; $i++) { [void][Desk]::SetCursorPos($middle - 200 + 400 * [Math]::Abs(($i % 80) - 40) / 40, $s.Height - 30); Start-Sleep -Milliseconds 15 }
Picture '6-under-the-pointer'
[void][Desk]::SetCursorPos($middle, 400)
Start-Sleep 32
Picture '6-after-moving'
Stop-Islera 'motion' $p

# The blur of Windows itself, before a window with much on it.
$p = Start-Islera (Config 'hyper-glass')
Start-Sleep 6; [Desk]::Keys($ctrl, $alt, $h); Start-Sleep 3; Picture '6-blur'
Stop-Islera 'blur' $p

# Something that fills the screen and is called a game: the strip, by itself.
$p = Start-Islera (Config 'dark' @{ strip = @{ on = $true; games = @('powershell') } })
Start-Sleep 6
$game = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-Command', @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.FormBorderStyle = 'None'; $f.Bounds = [Windows.Forms.Screen]::PrimaryScreen.Bounds; $f.StartPosition = 'Manual'; $f.BackColor = 'DarkGreen'
$t = New-Object Windows.Forms.Timer; $t.Interval = 16; $n = 0
$t.Add_Tick({ $script:n++; $f.BackColor = [Drawing.Color]::FromArgb(20, 60 + $script:n % 60, 40); if ($script:n -gt 700) { $f.Close() } })
$f.Add_Shown({ $f.Activate(); $t.Start() })
[Windows.Forms.Application]::Run($f)
'@
Start-Sleep 9; Picture '7-game'
$game.WaitForExit(60000) | Out-Null
Start-Sleep 5; Picture '8-after-the-game'
# A newer version starts and says whose place it takes.
$q = Start-Process $exe '--after', $p.Id -PassThru
if (-not $p.WaitForExit(15000)) { $wrong.Add('take-over: the one before stayed') }
Start-Sleep 5
Foot 'after the take-over'
Stop-Islera 'game' $q

# One after the other takes the place, as when a new version is opened: the
# taskbar comes back and goes again each time.
$p = Start-Islera (Config 'dark')
foreach ($i in 1..6) {
    Start-Sleep -Milliseconds (1500 + 700 * $i)
    $q = Start-Process $exe '--after', $p.Id -PassThru
    if (-not $p.WaitForExit(15000)) { $wrong.Add("place ${i}: the one before stayed") }
    $p = $q
    foreach ($j in 1..5) { Start-Sleep 1; Write-Host "place $i, second ${j}: $([Foot]::Kept())" }
    Start-Sleep 5; Foot "place $i"
}
Picture '8-places'
Stop-Islera 'places' $p

# An island that was put away comes back with its keys.
$p = Start-Islera (Config 'dark' @{ island = @{ enabled = $false } })
Start-Sleep 6; [Desk]::Click($middle - 215, $s.Height - 29, $true); Start-Sleep 2; Picture 'away-1'
[Desk]::Keys($esc); Start-Sleep 1
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 2; Picture 'away-2'
Stop-Islera 'away' $p

$p = Start-Islera (Config 'dark') '--settings'
Start-Sleep 6; Picture '9-settings'
Stop-Islera 'settings' $p

Remove-Item "$dir\data" -Recurse -Force -ErrorAction SilentlyContinue
if ($wrong.Count) { $wrong | ForEach-Object { Write-Host "::error::$_" }; exit 1 }
Write-Host 'All of it went well.'
