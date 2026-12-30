# Installs the freshly built setup, checks that the app lives in the tray and that a
# second start wakes the first one, then uninstalls. Run from native/.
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
$exe = "$dir\canvas-board-native.exe"
$verb = 'HKCU:\Software\Classes\Directory\shell\CanvasBoardNative\command'

Check 'setup ends without an error' ((Start-Process $setup /S -Wait -PassThru).ExitCode -eq 0)
Check 'files and shortcuts' ((Test-Path $exe) -and (Test-Path "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Canvas Board.lnk"))
Check 'folder menu entry' ((Get-ItemProperty -LiteralPath $verb).'(default)' -eq "`"$exe`" `"%1`"")

$pictures = (Resolve-Path ..\docs).Path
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

$second = Start-Process $exe -ArgumentList "`"$((Resolve-Path ..\native\tests).Path)`"" -PassThru
Check 'a second start ends at once' $second.WaitForExit(10000)
Wait-For 'and wakes the first one' { Said 'tray: Show' }
Wait-For 'which opens the new folder' { (Select-String -Path out.txt -Pattern 'scan: 3 files' -Quiet) }
$app.Refresh()
Check 'still one copy running' (@(Get-Process canvas-board-native).Count -eq 1)
Get-Content out.txt, err.txt

Check 'setup replaces a running copy' ((Start-Process $setup /S -Wait -PassThru).ExitCode -eq 0)
Start-Process "$dir\uninstall.exe" /S -Wait
Wait-For 'uninstalled' { -not (Test-Path $exe) -and -not (Test-Path $verb) }
