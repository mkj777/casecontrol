# Starts CaseControl with sample devices, uses it by the names on screen and saves pictures of the whole panel.
#
#   cargo build -p casecontrol-desktop --features demo
#   pwsh scripts/drive.ps1 -Out <folder> -Do 'click Settings; click "Start with Windows"; shot settings'
#
# Things are found by the name a screen reader says (`tree` lists them), so this also tries the accessibility tree. The
# input is posted to the window, so the real pointer stays where it is. All of it happens on a desktop of its own that
# nobody sees: the panel closes as soon as someone uses another window, and nobody is disturbed.
param(
  # What to do, separated by ";": click|rclick|hover <name>, drag <name> <dx> <dy>, wheel <name> <notches>, type <text>,
  # key <Tab|Enter|1|...>, wait <ms>, shot <name>, tree
  [string]$Do = 'shot start',
  # Folder for the pictures.
  [string]$Out = "$env:TEMP\casecontrol-shots",
  # Folder for settings and profiles; a new one gets the sample ones. Without it they are gone afterwards.
  [string]$Data = "$env:TEMP\casecontrol-drive-$PID",
  [string]$Exe = "$PSScriptRoot\..\target\debug\casecontrol-desktop.exe",
  # On the desktop in use. Then nothing else may be used meanwhile.
  [switch]$Here
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type -Namespace CaseControl -Name Win -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct Rect { public int L, T, R, B; }
[StructLayout(LayoutKind.Sequential)] public struct Point { public int X, Y; }
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string kind, string title);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint process);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Rect r);
[DllImport("user32.dll")] public static extern bool ScreenToClient(IntPtr h, ref Point p);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
[DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr context);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Start { public int Size; public string R1; public string Desktop; public string Title; public int X, Y, W, H, Cols, Rows, Fill, Flags; public short Show, R2; public IntPtr R3, In, Out, Err; }
[StructLayout(LayoutKind.Sequential)] public struct Started { public IntPtr Process, Thread; public int Id, ThreadId; }
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, int flags, uint access, IntPtr security);
[DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr desktop);
[DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] public static extern bool CreateProcess(string app, System.Text.StringBuilder line, IntPtr a, IntPtr b, bool inherit, uint flags, IntPtr environment, string folder, ref Start start, out Started started);
'@
if (-not $Here) {
  $name = "casecontrol-drive-$PID"
  $desktop = [CaseControl.Win]::CreateDesktop($name, 0, 0, 0, 0x10000000, 0)
  if ($desktop -eq 0) { throw 'Windows gave no desktop. With -Here it runs on the one in use.' }
  $env:CASECONTROL_DRIVE = $PSBoundParameters | ConvertTo-Json -Compress
  $run = "[Console]::OutputEncoding = [Text.Encoding]::UTF8; `$all = ConvertFrom-Json `$env:CASECONTROL_DRIVE -AsHashtable; & '$PSCommandPath' -Here @all"
  $line = [Text.StringBuilder]::new("`"$((Get-Process -Id $PID).Path)`" -NoProfile -Command `"$run`"")
  $pipe = [IO.Pipes.AnonymousPipeServerStream]::new('In', 'Inheritable')
  $start = [CaseControl.Win+Start]@{ Desktop = "winsta0\$name"; Flags = 0x100 }
  $start.Size = [Runtime.InteropServices.Marshal]::SizeOf($start)
  $start.Out = $start.Err = $pipe.ClientSafePipeHandle.DangerousGetHandle()
  $started = [CaseControl.Win+Started]::new()
  if (-not [CaseControl.Win]::CreateProcess([NullString]::Value, $line, 0, 0, $true, 0x08000000, 0, [NullString]::Value, [ref]$start, [ref]$started)) {
    throw 'PowerShell did not start on the new desktop'
  }
  $child = Get-Process -Id $started.Id
  [void]$child.Handle
  $pipe.DisposeLocalCopyOfClientHandle()
  $reader = [IO.StreamReader]::new($pipe, [Text.Encoding]::UTF8)
  while ($null -ne ($text = $reader.ReadLine())) { $text }
  $child.WaitForExit()
  [void][CaseControl.Win]::CloseDesktop($desktop)
  exit $child.ExitCode
}
[void][CaseControl.Win]::SetProcessDpiAwarenessContext([IntPtr](-4))
New-Item -ItemType Directory -Force $Out, $Data | Out-Null
$env:CASECONTROL_DEMO = (Resolve-Path $Data).Path
$Exe = (Resolve-Path $Exe).Path
# only a build with the sample devices knows this variable
if (-not [IO.File]::ReadAllText($Exe, [Text.Encoding]::Latin1).Contains('CASECONTROL_DEMO')) {
  throw "$Exe would use your real devices. Build it with --features demo."
}

$app = Start-Process $Exe -PassThru
$window = [IntPtr]::Zero
$latest = [DateTime]::Now.AddSeconds(20)
while ($true) {
  if ($app.HasExited) { throw "CaseControl ended with code $($app.ExitCode). Is another sample one running?" }
  if ([DateTime]::Now -gt $latest) { $app.Kill(); throw 'CaseControl opened no window' }
  $window = [CaseControl.Win]::FindWindowEx(0, $window, [NullString]::Value, 'CaseControl')
  $owner = 0
  [void][CaseControl.Win]::GetWindowThreadProcessId($window, [ref]$owner)
  if ($owner -eq $app.Id -and [CaseControl.Win]::IsWindowVisible($window)) { break }
  if ($window -eq 0) { Start-Sleep -Milliseconds 20 }
}
Start-Sleep -Milliseconds 700
$root = [Windows.Automation.AutomationElement]::FromHandle($window)

function Find($name) {
  $named = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)
  foreach ($try in 1..20) {
    $all = @($root.FindAll('Descendants', $named))
    # what can be clicked wins over a text that says the same
    $best = @($all | Where-Object { $_.GetSupportedPatterns().Count -gt 0 -or $_.Current.IsKeyboardFocusable }) + $all | Select-Object -First 1
    if ($best) { return $best }
    Start-Sleep -Milliseconds 50
  }
  throw "Nothing is called '$name'. Use the step 'tree' to see all names."
}
function Middle($name) {
  $found = Find $name
  $r = $found.Current.BoundingRectangle
  $p = [CaseControl.Win+Point]::new()
  $p.X = $r.X + $r.Width / 2; $p.Y = $r.Y + $r.Height / 2
  [void][CaseControl.Win]::ScreenToClient($window, [ref]$p)
  $p
}
function Send($message, $w, $x, $y) {
  [void][CaseControl.Win]::PostMessage($window, $message, $w, ([int64]$y -shl 16) -bor ([int64]$x -band 0xffff))
}
function Click($name, $down, $button) {
  $p = Middle $name
  Send 0x200 0 $p.X $p.Y; Send $down $button $p.X $p.Y; Send ($down + 1) 0 $p.X $p.Y
}
$keys = @{ Tab = 9; Enter = 13; Escape = 27; Space = 32; PageUp = 33; PageDown = 34; End = 35; Home = 36; Left = 37
  Up = 38; Right = 39; Down = 40; Delete = 46; Backspace = 8; Menu = 93 }
1..9 | ForEach-Object { $keys["$_"] = 48 + $_ }

try {
  foreach ($step in $Do.Split(';')) {
    $what, [string[]]$rest = [regex]::Matches($step, '"([^"]*)"|\S+') | ForEach-Object { $_.Groups[1].Success ? $_.Groups[1].Value : $_.Value }
    # numbers at the end belong to `drag` and `wheel`, everything else is one name
    $numbers = @{ drag = 2; wheel = 1 }[$what] ?? 0
    $name = ($rest | Select-Object -SkipLast $numbers) -join ' '
    switch ($what) {
      'click' { Click $name 0x201 1 }
      'rclick' { Click $name 0x204 2 }
      'hover' { $p = Middle $name; Send 0x200 0 $p.X $p.Y }
      'drag' {
        $p = Middle $name
        $k = [CaseControl.Win]::GetDpiForWindow($window) / 96
        $x = $p.X + [int]$rest[-2] * $k; $y = $p.Y + [int]$rest[-1] * $k
        Send 0x200 0 $p.X $p.Y; Send 0x201 1 $p.X $p.Y; Send 0x200 1 $x $y; Send 0x202 0 $x $y
      }
      'type' { $name.ToCharArray() | ForEach-Object { [void][CaseControl.Win]::PostMessage($window, 0x102, [int]$_, 1) } }
      'key' {
        if (-not $keys[$name]) { throw "Unknown key '$name'. Known are $($keys.Keys -join ', ')." }
        # the high bits say that the key was down and goes up; without them Windows types a second character
        [void][CaseControl.Win]::PostMessage($window, 0x100, $keys[$name], 1)
        [void][CaseControl.Win]::PostMessage($window, 0x101, $keys[$name], [int64]0xC0000001)
      }
      'wheel' {
        # unlike the other mouse messages this one says where it is on the screen
        $r = (Find $name).Current.BoundingRectangle
        $at = ([int64]($r.Y + $r.Height / 2) -shl 16) -bor ([int64]($r.X + $r.Width / 2) -band 0xffff)
        [void][CaseControl.Win]::PostMessage($window, 0x20A, [int64](120 * [int]$rest[-1]) -shl 16, $at)
      }
      'wait' { Start-Sleep -Milliseconds ([int]$name) }
      'tree' {
        $walker = [Windows.Automation.TreeWalker]::ControlViewWalker
        $show = {
          param($e, $depth)
          "$('  ' * $depth)$($e.Current.ControlType.ProgrammaticName -replace '^ControlType\.') `"$($e.Current.Name)`""
          for ($c = $walker.GetFirstChild($e); $c; $c = $walker.GetNextSibling($c)) { & $show $c ($depth + 1) }
        }
        & $show $root 0
      }
      'shot' {
        $r = [CaseControl.Win+Rect]::new()
        [void][CaseControl.Win]::GetWindowRect($window, [ref]$r)
        $picture = [Drawing.Bitmap]::new($r.R - $r.L, $r.B - $r.T, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
        $canvas = [Drawing.Graphics]::FromImage($picture)
        $dc = $canvas.GetHdc()
        [void][CaseControl.Win]::PrintWindow($window, $dc, 2)
        $canvas.ReleaseHdc($dc)
        # only what is inside its border
        $seen = [CaseControl.Win+Rect]::new(); $corner = [CaseControl.Win+Point]::new()
        $corner.X = $r.L; $corner.Y = $r.T
        [void][CaseControl.Win]::GetClientRect($window, [ref]$seen)
        [void][CaseControl.Win]::ScreenToClient($window, [ref]$corner)
        $picture = $picture.Clone([Drawing.Rectangle]::new(-$corner.X, -$corner.Y, $seen.R, $seen.B), $picture.PixelFormat)
        $picture.Save("$Out\$name.png")
        "$Out\$name.png"
      }
      default { throw "Unknown step '$what'" }
    }
    Start-Sleep -Milliseconds 120
  }
} finally {
  if (-not $app.HasExited) {
    & $Exe --quit | Out-Null
    if (-not $app.WaitForExit(5000)) { $app.Kill(); throw 'CaseControl did not quit by itself' }
  }
  if (-not $PSBoundParameters.ContainsKey('Data')) { Remove-Item $Data -Recurse -ErrorAction Ignore }
}
