# Runs the packed Islera on a machine nobody uses and keeps what it did in
# "trial": pictures of the screen and its log. Fails if it ends by itself, if
# a picture can't be drawn, or if Windows' taskbar doesn't come back.
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')
if ([Environment]::OSVersion.Platform -ne [PlatformID]::Win32NT -or ![Environment]::UserInteractive) {
    throw 'try.ps1 requires an interactive Windows desktop.'
}
if (Get-Process islera -ErrorAction SilentlyContinue) { throw 'Use an idle test desktop with no running Islera.' }
$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$packed = "dist/Islera-$version"
if (!(Test-Path "$packed/portable.txt")) { $packed = 'dist/Islera' }
if (!(Test-Path "$packed/portable.txt")) { throw 'The portable build is required.' }
# Use a fresh, isolated portable profile. Keep all existing data untouched.
$dir = (New-Item -ItemType Directory -Path ("dist/trial-" + [Guid]::NewGuid())).FullName
Copy-Item "$packed/islera.exe", "$packed/portable.txt" $dir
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
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
    // Windows' own Start, search and panels come from these.
    public static string FrontProgram() {
        uint pid;
        GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        try { return System.Diagnostics.Process.GetProcessById((int)pid).ProcessName; } catch { return ""; }
    }
    public static bool Front(string cls) { return GetForegroundWindow() == FindWindowW(cls, null); }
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
    [StructLayout(LayoutKind.Sequential)] struct R { public int l, t, r, b; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out R bounds);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr h);
    public static double Scale() {
        return Math.Max(1.0, GetDpiForWindow(FindWindowW("Islera.DockPointer", null)) / 96.0);
    }
    public static void Dock(int inset, bool right) {
        IntPtr h = FindWindowW("Islera.DockPointer", null);
        R r;
        if (!IsWindowVisible(h) || !GetWindowRect(h, out r)) throw new Exception("Dock is closed");
        double k = GetDpiForWindow(h) / 96.0;
        // The test profile uses 36-unit buttons and a bottom dock.
        Click((inset < 0 ? r.r : r.l) + (int)Math.Round(k * inset), r.b - (int)Math.Round(k * 23), right);
    }
    // The dock as it is felt: left, top, right, bottom.
    public static int[] DockAt() {
        R r;
        GetWindowRect(FindWindowW("Islera.DockPointer", null), out r);
        return new int[] { r.l, r.t, r.r, r.b };
    }
    public static int[] IslandAt() {
        R r;
        GetWindowRect(FindWindowW("Islera.Pointer", null), out r);
        return new int[] { r.l, r.t, r.r, r.b };
    }
    public static void Tab(int index, bool battery) {
        IntPtr h = FindWindowW("Islera.Pointer", null);
        R r;
        if (!IsWindowVisible(h) || !GetWindowRect(h, out r)) throw new Exception("Island is closed");
        double k = GetDpiForWindow(h) / 96.0;
        double width = (r.r - r.l) / k;
        double left = battery ? 68 : 16;
        double step = Math.Min(36, (width - 50 - left + 4) / 13);
        double tw = Math.Min(32, step - 2);
        double all = 12 * step + tw;
        double x = Math.Max(left, Math.Min((width - all) / 2, width - 50 - all));
        Click(r.l + (int)Math.Round(k * (x + index * step + tw / 2)), r.t + (int)(21 * k), false);
    }
    // Asked from here: PowerShell hands over an empty name for $null.
    public static bool Shown(string cls) { IntPtr h = FindWindowW(cls, null); return h != IntPtr.Zero && IsWindowVisible(h); }
    public static bool Taskbar() { IntPtr h = FindWindowW("Shell_TrayWnd", null); return h != IntPtr.Zero && IsWindowVisible(h); }
}
'@
[void][Desk]::SetProcessDPIAware()
function Picture($name) {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $b = [Drawing.Bitmap]::new($s.Width, $s.Height)
    $g = [Drawing.Graphics]::FromImage($b)
    try { $g.CopyFromScreen($s.Location, [Drawing.Point]::Empty, $s.Size); $b.Save("$out\$name.png") } catch { $wrong.Add("no picture ${name}: $_") }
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
    # Never terminate the watchdog or unrelated instances.
    if ($hadTaskbar -and -not [Desk]::Taskbar()) {
        Start-Process $exe '--restore-taskbar' -Wait
        throw "Taskbar recovery requested after $name"
    }
    $log = Get-Content "$dir\data\islera.log" -Raw
    Copy-Item "$dir\data\islera.log" "$out\$name.log"
    Write-Host "---- $name ----`n$log"
    if ($log -notmatch 'ready after') { $wrong.Add("${name}: it never was ready") }
    if ($log -match 'PANIC|drawing failed|be drawn and stays away|graphics, dock') { $wrong.Add("${name}: see its log") }
}

# How much of the screen's foot Windows keeps free: nothing, the dock lies on the
# windows.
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
    if ($kept -gt 1) { $wrong.Add("${name}: $kept pixels are kept free at the foot") }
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
# The relative positions follow the dock even if the number of pins changes.
[Desk]::Dock(26, $false); Start-Sleep 2; Picture '4-start'
if (![Desk]::Shown("Islera.Start")) { $wrong.Add("Start did not appear") }
[Desk]::Keys($esc); Start-Sleep 1
# The panels over the clock and the signs beside it, with something told.
# Keep existing notification permissions. A denied state is part of the test.
Start-Process powershell -Wait -WindowStyle Hidden -ArgumentList '-NoProfile', '-Command', @'
$null = [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime]
$null = [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime]
$x = New-Object Windows.Data.Xml.Dom.XmlDocument
$x.LoadXml('<toast><visual><binding template=\"ToastGeneric\"><text>Deneme bildirimi</text><text>Islera bunu kendi panelinde gosterir.</text></binding></visual></toast>')
$id = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($id).Show((New-Object Windows.UI.Notifications.ToastNotification $x))
'@
[Desk]::Dock(-132, $false); Start-Sleep 5; Picture '4-quick'
if (![Desk]::Shown("Islera.Panel")) { $wrong.Add("Quick settings did not appear") }
[Desk]::Dock(-76, $false); Start-Sleep 5; Picture '4-notices'
if (![Desk]::Shown("Islera.Panel")) { $wrong.Add("Notifications did not appear") }
[Desk]::Keys($esc); Start-Sleep 1
# The keys that open what the dock has: Islera's comes, Windows' own doesn't.
function Windows-Quiet($what) {
    $f = [Desk]::FrontProgram()
    if ($f -match 'StartMenu|SearchHost|SearchApp|SearchUI|ShellExperience|ShellHost') { $wrong.Add("$what opened Windows' own: $f"); [Desk]::Keys($esc); Start-Sleep 1 }
}
[Desk]::Keys($win); Start-Sleep 3; Picture 'key-start'
if (![Desk]::Shown("Islera.Start")) { $wrong.Add("The Windows key did not open Islera's Start") }
elseif (![Desk]::Front("Islera.StartPointer")) { $wrong.Add("Islera's Start has not got the keyboard") }
[Desk]::Keys($win); Start-Sleep 2; Picture 'key-start-again'
if ([Desk]::Shown("Islera.Start")) { $wrong.Add("The Windows key did not close Islera's Start") }
Windows-Quiet 'The Windows key, the second time,'
foreach ($k in @{ n = 'A'; c = 0x41 }, @{ n = 'N'; c = 0x4E }) {
    [Desk]::Keys($win, $k.c); Start-Sleep 3; Picture "key-$($k.n)"
    if (![Desk]::Shown("Islera.Panel")) { $wrong.Add("Win+$($k.n) did not open Islera's panel") }
    Windows-Quiet "Win+$($k.n)"
    [Desk]::Keys($esc); Start-Sleep 1
}
[Desk]::Keys($win, 0x53); Start-Sleep 2; Picture 'key-S'; [Desk]::Keys($esc); Start-Sleep 1
# The island's sections, one after the other.
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 1
# Use the pointer window to account for the current scale and position.
foreach ($i in 0..12) {
    [Desk]::Tab($i, ([Windows.Forms.SystemInformation]::PowerStatus.BatteryChargeStatus -ne [Windows.Forms.BatteryChargeStatus]::NoSystemBattery))
    Start-Sleep 2
    Picture ('tab-{0:00}' -f ($i+1))
}
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 1
[Desk]::Click($middle, $s.Height - 40, $true); Start-Sleep 2; Picture '5-menu'
[Desk]::Keys($esc); Start-Sleep 22
Stop-Islera 'everything' $p

# The same once more, untouched: what it uses at rest.
$p = Start-Islera
Start-Sleep 64
Stop-Islera 'rest' $p
if (Test-Path "$dir\data\icons") { Copy-Item "$dir\data\icons" $out -Recurse }

# After an update the island says so, once somebody is there, and a click on it
# says what is new.
$c = Config 'expressive'; $c.general.version = '2.13.1'
$p = Start-Islera $c
Start-Sleep 5; [Desk]::Keys($ctrl); Start-Sleep 4; Picture 'news-1'
$small = [Desk]::IslandAt()
[Desk]::Click($middle, $small[1] + 20, $false); Start-Sleep 3; Picture 'news-2'
$large = [Desk]::IslandAt()
Write-Host "news: the island is at $small, then at $large"
if (($small[2] - $small[0]) -lt 300 -or ($small[3] - $small[1]) -gt 160) { $wrong.Add('news: the update was not told') }
if (($large[3] - $large[1]) -lt 200) { $wrong.Add('news: a click did not say what is new') }
[void][Desk]::SetCursorPos($middle, 700); Start-Sleep 3
$kept = (Get-Content "$dir\data\config.json" -Raw | ConvertFrom-Json).general.version
if ($kept -ne $version) { $wrong.Add("news: they would be told again, $kept was kept") }
Stop-Islera 'news' $p

# Liquid glass hides itself from pictures; its log says how it did.
$p = Start-Islera (Config 'liquid-glass')
Start-Sleep 6
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 3
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 20; Picture '6-liquid'
$liquidLog = Get-Content "$dir/data/islera.log" -Raw
if ($liquidLog -match 'Liquid Glass: capture exclusion verified') {
    # Two distinct test colours behind the visible island. CopyFromScreen
    # must return both unchanged instead of the island or a black rectangle.
    $back = [Windows.Forms.Form]::new()
    $back.FormBorderStyle = 'None'
    $back.StartPosition = 'Manual'
    $back.SetBounds($middle - 60, 0, 120, 120)
    $back.ShowInTaskbar = $false
    $pixel = [Drawing.Bitmap]::new(1, 1)
    $reader = [Drawing.Graphics]::FromImage($pixel)
    try {
        $back.Show()
        foreach ($color in [Drawing.Color]::OrangeRed, [Drawing.Color]::RoyalBlue) {
            $back.BackColor = $color
            $back.Refresh()
            [Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 700
            if (![Desk]::Shown("Islera.Island")) { $wrong.Add("No island for capture test") }
            $reader.CopyFromScreen($middle, 32, 0, 0, $pixel.Size)
            $seen = $pixel.GetPixel(0,0)
            if ([Math]::Abs([int]$seen.R - $color.R) + [Math]::Abs([int]$seen.B - $color.B) -gt 12) { $wrong.Add("Capture exclusion failed for $color") }
        }
    } finally { $reader.Dispose(); $pixel.Dispose(); $back.Dispose() }
} else { Write-Warning "Liquid Glass is inactive. Inspect liquid.log and the fallback." }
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
Start-Sleep 6; [Desk]::Keys($ctrl, $alt, $h); Start-Sleep 3
[Desk]::Tab(12, ([Windows.Forms.SystemInformation]::PowerStatus.BatteryChargeStatus -ne [Windows.Forms.BatteryChargeStatus]::NoSystemBattery))
Start-Sleep 1; Picture '6-blur'
Stop-Islera 'blur' $p

# A maximised window goes down to the screen's foot, and the dock lies on it in
# the shape it has. Its last button puts it down, and the tab brings it back.
foreach ($theme in 'expressive', 'liquid-glass') {
    $p = Start-Islera (Config $theme)
    Start-Sleep 7; $was = [Desk]::DockAt()
    $big = Start-Process powershell -PassThru -ArgumentList '-NoProfile', '-Command', @'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$f = New-Object Windows.Forms.Form
$f.Text = 'Big'; $f.BackColor = 'SteelBlue'; $f.WindowState = 'Maximized'
$t = New-Object Windows.Forms.Timer; $t.Interval = 60000; $t.Add_Tick({ $f.Close() })
$f.Add_Shown({ $f.Activate(); $t.Start() })
[Windows.Forms.Application]::Run($f)
'@
    Start-Sleep 8; Picture "wide-1-$theme"
    $at = [Desk]::DockAt(); $kept = [Foot]::Kept()
    Write-Host "wide, ${theme}: the dock is at $at, $kept pixels kept free"
    if ($kept -gt 1) { $wrong.Add("wide, ${theme}: $kept pixels are left under the window") }
    if (($at[3] - $at[1]) -ne ($was[3] - $was[1]) -or $at[3] -ne $was[3] -or $at[0] -lt 20) { $wrong.Add("wide, ${theme}: the dock changed its shape") }
    [Desk]::Dock(-26, $false); Start-Sleep -Milliseconds 150; Picture "wide-2-$theme"
    Start-Sleep 2; Picture "wide-3-$theme"
    $at = [Desk]::DockAt(); $kept = [Foot]::Kept()
    Write-Host "down, ${theme}: the tab is at $at, $kept pixels kept free"
    if ($kept -gt 1) { $wrong.Add("down, ${theme}: $kept pixels are still kept free") }
    if (($at[2] - $at[0]) -gt 120) { $wrong.Add("down, ${theme}: more than the tab is left") }
    [Desk]::Click(($at[0] + $at[2]) / 2, ($at[1] + $at[3]) / 2, $false); Start-Sleep 2; Picture "wide-4-$theme"
    $at = [Desk]::DockAt()
    if (($at[2] - $at[0]) -lt 200) { $wrong.Add("back, ${theme}: the tab didn't bring the dock back") }
    Stop-Process $big -ErrorAction SilentlyContinue
    Start-Sleep 3; Picture "wide-5-$theme"
    Foot "wide, $theme"
    Stop-Islera "wide-$theme" $p
}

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
Start-Sleep 6; [Desk]::Dock(26, $true); Start-Sleep 2; Picture 'away-1'
[Desk]::Keys($esc); Start-Sleep 1
[Desk]::Keys($ctrl, $alt, $h); Start-Sleep 2; Picture 'away-2'
Stop-Islera 'away' $p

$p = Start-Islera (Config 'dark') '--settings'
Start-Sleep 6; Picture '9-settings'
Stop-Islera 'settings' $p

Remove-Item "$dir\data" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item $dir -Recurse -Force
if ($wrong.Count) { $wrong | ForEach-Object { Write-Host "::error::$_" }; exit 1 }
Write-Host 'All of it went well.'
