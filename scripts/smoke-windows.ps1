# Window test for Windows: open a picture in the app, move the mouse across the
# window, and check that it is drawn with DirectX 12 and that the picture stays
# on screen all the time.
# Usage: scripts/smoke-windows.ps1 <path-to-veilmask.exe> <picture> <output-directory>
param([string]$Exe, [string]$Picture, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int w, int t, uint flags);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
}
'@

New-Item -ItemType Directory -Force $Out | Out-Null
$log = Join-Path $Out 'veilmask.log'
$env:RUST_LOG = 'veilmask=info,warn'
$app = Start-Process -FilePath (Resolve-Path $Exe) -ArgumentList "`"$(Resolve-Path $Picture)`"" -RedirectStandardError $log -PassThru
try {
    for ($i = 0; $i -lt 60 -and $app.MainWindowHandle -eq 0; $i++) {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited) { throw "the app ended with code $($app.ExitCode): $(Get-Content $log -Raw)" }
    }
    if ($app.MainWindowHandle -eq 0) { throw 'no window' }
    # On top of everything (-1), in the corner of the screen.
    [Win]::SetWindowPos($app.MainWindowHandle, [IntPtr](-1), 0, 0, 1000, 700, 0x40) | Out-Null
    Start-Sleep -Seconds 5

    $screen = New-Object System.Drawing.Bitmap 1000, 700
    $g = [System.Drawing.Graphics]::FromImage($screen)
    # Points inside the picture. Nothing there depends on the mouse.
    $points = foreach ($x in 450, 550, 650, 750) { foreach ($y in 420, 460, 500) { , @($x, $y) } }
    $first = $null
    $changed = 0
    for ($n = 0; $n -lt 120; $n++) {
        [Win]::SetCursorPos(20 + ($n * 37) % 940, 40 + ($n * 23) % 620) | Out-Null
        Start-Sleep -Milliseconds 15
        $g.CopyFromScreen(0, 0, 0, 0, $screen.Size)
        $now = ($points | ForEach-Object { $screen.GetPixel($_[0], $_[1]).ToArgb() }) -join ','
        if ($null -eq $first) {
            $first = $now
            $screen.Save((Join-Path $Out 'window.png'))
        } elseif ($now -ne $first) {
            $changed++
            $screen.Save((Join-Path $Out "changed-$n.png"))
        }
    }
    if ($app.HasExited) { throw "the app ended with code $($app.ExitCode)" }
} finally {
    if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit() }
}
Get-Content $log
if (($first -split ',' | Select-Object -Unique).Count -lt 3) { throw 'the picture is not on screen' }
if ($changed -gt 0) { throw "the picture changed in $changed of 119 looks" }
if (-not (Select-String -Path $log -Pattern 'drawing with .*Dx12' -Quiet)) { throw 'not drawn with DirectX 12' }
Write-Host 'OK: DirectX 12, and the picture stayed on screen'
