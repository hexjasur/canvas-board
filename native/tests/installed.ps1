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
[void]$app.CloseMainWindow()
Wait-For 'closing the window hides it' { Said 'tray: hidden' }
$app.Refresh(); $before = $app.TotalProcessorTime.TotalSeconds
Start-Sleep 5
$app.Refresh(); $used = $app.TotalProcessorTime.TotalSeconds - $before
Check "it keeps running in the tray ($([math]::Round($used, 2)) s of CPU in 5 s)" (-not $app.HasExited -and $used -lt 1)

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
