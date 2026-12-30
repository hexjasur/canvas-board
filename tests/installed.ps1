# Installs the freshly built setup, checks that the app lives in the tray and that a
# second start wakes the first one, that it updates itself, then uninstalls.
# Run from the root of the repository.
$ErrorActionPreference = 'Stop'
function Check($what, $ok) { if (-not $ok) { throw "FAILED: $what" }; "ok: $what" }
function Wait-For($what, $test) {
    foreach ($i in 1..100) { if (& $test) { return "ok: $what" }; Start-Sleep -Milliseconds 200 }
    Get-Content out.txt, err.txt -ErrorAction SilentlyContinue
    throw "FAILED: $what"
}
function Said($text) { (Get-Content out.txt -Raw -ErrorAction SilentlyContinue) -like "*$text*" }

# The GPU is emulated here, so the first seconds are busy; after that nothing should be.
function Wait-Idle($what) {
    $seen = foreach ($i in 1..12) {
        $app.Refresh(); $before = $app.TotalProcessorTime.TotalSeconds
        Start-Sleep 3
        $app.Refresh(); $used = [math]::Round($app.TotalProcessorTime.TotalSeconds - $before, 2)
        $used
        if ($used -lt 0.2) { break }
    }
    "CPU seconds in each 3 s, ${what}: $($seen -join ', ')"
    if ($app.HasExited -or $seen[-1] -ge 0.2) {
        Get-Content out.txt, err.txt
        $app.Threads | Sort-Object { $_.TotalProcessorTime } -Descending | Select-Object -First 8 Id, TotalProcessorTime, ThreadState, WaitReason | Format-Table | Out-String
        throw "FAILED: idle while $what"
    }
}

$setup = (Get-Item dist\*-setup.exe).FullName
$dir = "$env:LOCALAPPDATA\Programs\Canvas Board"
$exe = "$dir\Canvas Board.exe"
$verb = 'HKCU:\Software\Classes\Directory\shell\CanvasBoardNative\command'

Check 'setup ends without an error' ((Start-Process $setup /S -Wait -PassThru).ExitCode -eq 0)
Check 'files and shortcuts' ((Test-Path $exe) -and (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Canvas Board.lnk"))
Check 'folder menu entry' ((Get-ItemProperty -LiteralPath $verb).'(default)' -eq "`"$exe`" `"%1`"")

$pictures = (Resolve-Path docs).Path
$app = Start-Process $exe -ArgumentList "`"$pictures`"", '--stats' -PassThru -RedirectStandardOutput out.txt -RedirectStandardError err.txt
Wait-For 'thumbnails are made' { Said 'all thumbnails' }
Wait-For 'the window is there' { $app.Refresh(); $app.MainWindowHandle -ne 0 }
Add-Type -AssemblyName System.Windows.Forms
Add-Type 'using System; using System.Runtime.InteropServices; public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct Box { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out Box b); }'
$b = New-Object Win+Box
[void][Win]::GetWindowRect($app.MainWindowHandle, [ref]$b)
$w = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea
"window $($b.L),$($b.T) to $($b.R),$($b.B) on $w"
Check 'it opens in the middle' ([math]::Abs($b.L + $b.R - $w.Left - $w.Right) -le 4 -and [math]::Abs($b.T + $b.B - $w.Top - $w.Bottom) -le 4)
Check 'and clear of the taskbar' ($b.T -ge $w.Top -and $b.B -le $w.Bottom)
Wait-Idle 'on screen'
[void]$app.CloseMainWindow()
Wait-For 'closing the window hides it' { Said 'tray: hidden' }
Wait-Idle 'in the tray'

$second = Start-Process $exe -ArgumentList "`"$((Resolve-Path tests).Path)`"" -PassThru
Check 'a second start ends at once' $second.WaitForExit(10000)
Wait-For 'and wakes the first one' { Said 'tray: Show' }
Wait-For 'which opens the new folder' { (Select-String -Path out.txt -Pattern 'scan: 3 files' -Quiet) }
$app.Refresh()
Check 'still one copy running' (@(Get-Process 'Canvas Board').Count -eq 1)
Get-Content out.txt, err.txt

Check 'setup replaces a running copy' ((Start-Process $setup /S -Wait -PassThru).ExitCode -eq 0)

# Update: this script plays GitHub and offers the same setup as version 99.
$web = [System.Net.HttpListener]::new()
$web.Prefixes.Add('http://127.0.0.1:8765/')
$web.Start()
$answer = @{ tag_name = 'v99.0.0'; html_url = 'http://127.0.0.1:8765/page'; assets = @(@{
    name = 'canvas-board_99.0.0_x64-setup.exe'; size = (Get-Item $setup).Length
    browser_download_url = 'http://127.0.0.1:8765/setup.exe'
    digest = 'sha256:' + (Get-FileHash $setup -Algorithm SHA256).Hash.ToLower() }) } | ConvertTo-Json -Depth 4
Remove-Item "$env:USERPROFILE\Desktop\Canvas Board.lnk"
$env:CANVAS_BOARD_TEST_UPDATE = 'http://127.0.0.1:8765/latest'
$app = Start-Process $exe -ArgumentList "`"$pictures`"", '--stats' -PassThru -RedirectStandardOutput out.txt -RedirectStandardError err.txt
Remove-Item Env:CANVAS_BOARD_TEST_UPDATE
foreach ($part in 'latest', 'setup.exe') {
    $next = $web.GetContextAsync()
    if (-not $next.Wait(30000)) { Get-Content out.txt, err.txt; throw "FAILED: the app asks for $part" }
    $c = $next.Result
    Check "the app asks for $part" ($c.Request.Url.AbsolutePath -eq "/$part")
    $bytes = if ($part -eq 'latest') { [Text.Encoding]::UTF8.GetBytes($answer) } else { [IO.File]::ReadAllBytes($setup) }
    $c.Response.ContentLength64 = $bytes.Length
    $c.Response.OutputStream.Write($bytes, 0, $bytes.Length)
    $c.Response.Close()
}
Check 'the old copy closes by itself' $app.WaitForExit(20000)
Get-Content out.txt, err.txt
Wait-For 'the new copy starts' { @(Get-Process 'Canvas Board' -ErrorAction SilentlyContinue | Where-Object Id -ne $app.Id).Count -eq 1 }
Wait-For 'and shows its window' { (Get-Process 'Canvas Board').MainWindowHandle -ne 0 }
Check 'a removed shortcut stays away' (-not (Test-Path "$env:USERPROFILE\Desktop\Canvas Board.lnk"))
$web.Stop()

Start-Process "$dir\uninstall.exe" /S -Wait
Wait-For 'uninstalled' { -not (Test-Path $exe) -and -not (Test-Path $verb) }
