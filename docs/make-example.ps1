# Makes docs/example-report.html from made-up data, so nobody's real PC ends up in the project.
# docs/example-report.png is a screenshot of it. Retake that when the report's look changes.
. (Join-Path $PSScriptRoot '..\residue.ps1')
$snap = { param($items, $time) [pscustomobject]@{ format = 'residue-snapshot-1'; taken = "2026-01-15 at $time"; admin = $true; unread = [pscustomobject]@{}; skipped = [pscustomobject]@{}; items = @($items) } }
$before = & $snap @(
    (New-Entry service 'ContosoUpdate' 'Contoso Mail Updater' @{ command = 'C:\Program Files\Contoso Mail\update.exe'; start = 'on demand' }),
    (New-Entry startup 'old' 'Old Chat App' @{ command = 'C:\Program Files\OldChat\chat.exe' })
) '10:02:11'
$after = & $snap @(
    (New-Entry service 'ContosoUpdate' 'Contoso Mail Updater' @{ command = 'C:\Program Files\Contoso Mail\update.exe'; start = 'automatic' }),
    (New-Entry program 'p' 'Free Video Converter' @{ version = '4.1'; publisher = 'Example Soft' } | Add-Member folder 'C:\Program Files\VideoConverter' -PassThru),
    (New-Entry startup 's' 'VideoConverterTray' @{ command = 'C:\Program Files\VideoConverter\tray.exe'; where = 'HKCU\Software\Microsoft\Windows\CurrentVersion\Run' }),
    (New-Entry task 't' 'VideoConverter\Sync' @{ command = 'powershell.exe -WindowStyle Hidden -File C:\Users\Public\sync.ps1'; triggers = 'Logon'; hidden = $true }),
    (New-Entry defender 'd' 'C:\Users\Public' @{ kind = 'path' }),
    (New-Entry firewall 'f' 'Video Converter' @{ command = 'C:\Program Files\VideoConverter\app.exe'; ports = 'any'; from = 'anywhere' })
) '10:09:47'
$after | Add-Member installer ([pscustomobject]@{ file = 'FreeVideoConverter-setup.exe'; product = 'Free Video Converter'; company = 'Example Soft'; signer = '' })
Save-Text (Join-Path $PSScriptRoot 'example-report.html') (ConvertTo-Report (New-Result $before $after))
Write-Result (New-Result $before $after)
