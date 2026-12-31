# Opens the real window off-screen, presses its buttons and checks every page.
# -Pictures FOLDER also saves a picture of each page. -Live adds a startup entry for a moment, for throwaway machines only.
# -Only and -Not choose tests by title (regular expressions). The ones from 'watches' to 'unfinished' need each other.
param([switch]$Live, [string]$Pictures, [string]$Only = '', [string]$Not = '')
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$temp = Join-Path ([IO.Path]::GetTempPath()) "residue-app-$PID"
[void](New-Item -ItemType Directory -Path $temp)
. (Join-Path $PSScriptRoot '..\app.ps1') -Folder "$temp\snapshots"

$script:Failures = 0
function Test([string]$title, [scriptblock]$body) {
    if ($title -notmatch $Only -or ($Not -and $title -match $Not)) { return }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    try { & $body; Write-Host "ok    $title ($([int]$clock.Elapsed.TotalSeconds) s)" -ForegroundColor Green }
    catch { $script:Failures++; Write-Host "FAIL  $title`n      $($_.Exception.Message) (line $($_.InvocationInfo.ScriptLineNumber))" -ForegroundColor Red }
}
function Same($actual, $expected) { if ([string]$actual -cne [string]$expected) { throw "expected [$expected] but got [$actual]" } }
function True($value, [string]$message = 'expected something true') { if (-not $value) { throw $message } }
function Wait-Page([string]$page, [int]$seconds = 90) {
    $end = (Get-Date).AddSeconds($seconds)
    do {
        $script:Window.Dispatcher.Invoke([Action] { }, [Windows.Threading.DispatcherPriority]::ApplicationIdle); Start-Sleep -Milliseconds 50
        if ($script:Page -eq 'MessagePage' -and $page -ne 'MessagePage') { throw "message: $($script:Ui.MessageText.Text)" }
    } while ($script:Page -ne $page -and (Get-Date) -lt $end)
    Same $script:Page $page
}
function Press($button) { $button.RaiseEvent((New-Object Windows.RoutedEventArgs ([Windows.Controls.Primitives.ButtonBase]::ClickEvent))) }
function Find-Button([string]$label) {
    foreach ($panel in $script:Ui.SavedList.Children) { foreach ($b in $panel.Child.Children[0].Children) { if ($b.Content -eq $label) { return $b } } }
    throw "no button called $label"
}
function Get-AllText($element) {
    if ($element -is [Windows.Controls.TextBlock] -or $element -is [Windows.Controls.TextBox]) { $element.Text }
    foreach ($child in [Windows.LogicalTreeHelper]::GetChildren($element)) { if ($child -is [Windows.DependencyObject]) { Get-AllText $child } }
}
function Save-Picture([string]$name) {
    if (-not $Pictures) { return }
    $script:Window.UpdateLayout(); $root = $script:Window.Content
    $visual = New-Object Windows.Media.DrawingVisual; $c = $visual.RenderOpen(); $size = New-Object Windows.Rect 0, 0, $root.ActualWidth, $root.ActualHeight
    $c.DrawRectangle($script:Window.Background, $null, $size); $brush = New-Object Windows.Media.VisualBrush $root; $brush.ViewboxUnits = 'Absolute'; $brush.Viewbox = $size; $c.DrawRectangle($brush, $null, $size); $c.Close()
    $bitmap = New-Object Windows.Media.Imaging.RenderTargetBitmap ([int]$root.ActualWidth), ([int]$root.ActualHeight), 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual)
    $encoder = New-Object Windows.Media.Imaging.PngBitmapEncoder; $encoder.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bitmap))
    $stream = [IO.File]::Create((Join-Path $Pictures "$name.png")); $encoder.Save($stream); $stream.Close()
}

try {
    New-Window
    $script:Window.WindowStartupLocation = 'Manual'; $script:Window.Left = -6000; $script:Window.ShowInTaskbar = $false; $script:Window.ShowActivated = $false
    $script:Window.Show()
    $run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

    Test 'app: starts on the home page without saved installs' {
        Wait-Page HomePage; Same $script:Ui.SavedTitle.Visibility 'Collapsed'; Save-Picture '1-home'
    }
    Test 'app: refuses a file it cannot start' {
        Select-Installer "$env:SystemRoot\win.ini"; Wait-Page MessagePage; Press $script:Ui.MessageButton; Wait-Page HomePage
    }
    Test 'app: names the signer, and cancel changes nothing' {
        Select-Installer "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe"; Wait-Page ConfirmPage
        True ($script:Ui.ConfirmSigner.Text -match '^Signed by Microsoft'); Press $script:Ui.CancelButton; Wait-Page HomePage
        True (-not (Test-Path "$temp\snapshots"))
    }
    Test 'app: watches an installer from start to result' {
        $setup = "$temp\it's a setup.cmd"
        $line = $(if ($Live) { 'reg add HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v ResidueApp /d notepad.exe /f' } else { 'rem nothing' })
        [IO.File]::WriteAllText($setup, "@$line`r`n@echo done> `"%~dp0ran.txt`"`r`n")
        Select-Installer $setup; Wait-Page ConfirmPage
        True ($script:Ui.ConfirmSigner.Text -match 'no valid signature'); Save-Picture '2-confirm'
        Press $script:Ui.StartButton; Same $script:Page 'BusyPage'
        $script:Window.Dispatcher.Invoke([Action] { }, [Windows.Threading.DispatcherPriority]::ApplicationIdle); Save-Picture '3-busy'
        Wait-Page WaitPage; Save-Picture '4-wait'
        for ($i = 0; $i -lt 50 -and -not (Test-Path "$temp\ran.txt"); $i++) { Start-Sleep -Milliseconds 200 }
        True (Test-Path "$temp\ran.txt") 'the installer did not run'
        $script:Process = [pscustomobject]@{ HasExited = $false }
        Press $script:Ui.DoneButton; Same $script:Page 'WaitPage'; Same $script:Ui.DoneButton.Content 'Compare anyway'
        Press $script:Ui.DoneButton; Wait-Page ResultPage
        True (Test-Path -LiteralPath $script:Report) 'no report'
        $script:Quiet = $true; Press $script:Ui.ShareButton
        True ($script:Copy -like '*-share.txt' -and $script:Copy -notlike '*report*' -and [IO.File]::ReadAllText($script:Copy) -match 'copy for sharing') 'no copy for sharing'
        if ($Live) { True ((Get-AllText $script:Ui.ResultList) -contains 'ResidueApp') 'change not shown' }
    }
    Test 'app: lists the install and opens it again' {
        Press $script:Ui.BackButton; Wait-Page HomePage; Same $script:Ui.SavedList.Children.Count 1; Save-Picture '5-saved'
        Press (Find-Button 'See changes'); Wait-Page ResultPage
        if ($Live) { True ((Get-AllText $script:Ui.ResultList) -contains 'ResidueApp') }
    }
    Test 'app: shows leftovers' {
        Press $script:Ui.BackButton; Wait-Page HomePage; Press (Find-Button "What's left?"); Wait-Page ResultPage
        True ((Get-AllText $script:Ui.ResultList)[0] -match 'left behind$')
        if ($Live) { True ((Get-AllText $script:Ui.ResultList) -contains 'Starts when you sign in, still there') }
    }
    Test 'app: an unfinished install can be completed later' {
        Remove-Item "$temp\snapshots\*-after.json"; Press $script:Ui.BackButton; Wait-Page HomePage
        Press (Find-Button 'Compare now'); Wait-Page ResultPage
        Same (Get-ChildItem "$temp\snapshots\*-after.json" | Get-Content -Raw | ConvertFrom-Json).installer.file "it's a setup.cmd"
    }
    Test 'app: checks the PC as it is' {
        Show-Home; $before = $script:Ui.SavedList.Children.Count; True ($script:Ui.CheckText.Text -match 'about a minute'); Press $script:Ui.CheckButton; Same $script:Page 'BusyPage'; Wait-Page ResultPage 240
        $text = @(Get-AllText $script:Ui.ResultList); Same $text[0] "What's on this PC"; Save-Picture '9-check'
        $script:Ui.ResultScroll.ScrollToEnd(); Save-Picture '9-check-end'
        $script:Ui.ResultList.Children | Where-Object { $_ -is [Windows.Controls.Border] } | Select-Object -Last 1 | ForEach-Object { $_.Child.Children[0].IsChecked = $true }
        True (@(Get-AllText $script:Ui.ResultList).Count -gt $text.Count) 'opening a list shows nothing'
        Press $script:Ui.BackButton; Wait-Page HomePage; True ($script:Ui.CheckText.Text -match 'Last check'); Same $script:Ui.SavedList.Children.Count $before
    }
    Test 'app: buttons open the right place, and known things move down' {
        $items = @((New-Entry service 'Odd' 'Odd service' @{ command = 'C:\n\odd.exe' }), (New-Entry startup 'x' 'Odd start' @{ command = 'C:\Users\Public\x.exe' }))
        $script:Signers['C:\n\odd.exe'] = [pscustomobject]@{ state = 'none'; name = '' }; $script:Quiet = $true
        $snap = [pscustomobject]@{ format = 'residue-snapshot-1'; taken = '10:00'; admin = $true; areas = @($Areas.Keys); unread = [pscustomobject]@{}; skipped = [pscustomobject]@{}; items = $items } | ConvertTo-Json -Depth 6 | ConvertFrom-Json
        [void][IO.Directory]::CreateDirectory("$temp\snapshots"); Show-Result (New-Check $snap) "$temp\snapshots\buttons.html"
        $press = { param($card, $label)
            $c = @($script:Ui.ResultList.Children | Where-Object { $_ -is [Windows.Controls.Border] -and (@(Get-AllText $_) -contains $card) })[0].Child; $c.Children[0].IsChecked = $true
            $b = @($c.Children[1].Children[-1].Children | Where-Object Content -eq $label); if (-not $b.Count) { throw "no button $label on $card" }; Save-Picture "10-$label"; Press $b[0] }
        & $press 'Odd start' 'Open Startup apps'; Same $script:Opened.file 'ms-settings:startupapps'
        & $press 'Odd service' 'Look it up online'; Same $script:Opened.file 'https://duckduckgo.com/?q=Odd%20service%20odd.exe%20Windows'
        & $press 'Odd start' 'I know this one'
        $text = @(Get-AllText $script:Ui.ResultList); True ($text -contains 'You know these (1)'); True (-not ($text -match '^Look closely')); True ([IO.File]::ReadAllText("$temp\snapshots\buttons.html") -match 'You know these')
        & $press 'Odd start' 'Point it out again'; True (@(Get-AllText $script:Ui.ResultList) -contains 'Look closely (1)'); $script:Quiet = $false
    }
    Test 'app: shows findings with details, and odd names as plain text' {
        $snap = { param($items) [pscustomobject]@{ format = 'residue-snapshot-1'; taken = '10:00'; admin = $true; areas = @($Areas.Keys); unread = [pscustomobject]@{}; skipped = [pscustomobject]@{}; items = @($items); installer = [pscustomobject]@{ file = 'FreeVideoConverter-setup.exe'; product = 'Free Video Converter'; company = ''; signer = '' } } | ConvertTo-Json -Depth 6 | ConvertFrom-Json }
        $items = @((New-Entry task '\VideoConverter\Sync' 'VideoConverter\Sync' @{ command = 'powershell.exe -WindowStyle Hidden -File C:\Users\Public\sync.ps1'; hidden = $true; triggers = 'Logon' }),
            (New-Entry program 'HKLM\fvc' 'Free Video Converter' @{ version = '2.1' }), (New-Entry firewall 'fw' 'Video Converter' @{ command = 'C:\Program Files\Free Video Converter\vc.exe' }),
            (New-Entry service 'BITS' 'BITS' @{ command = 'C:\n\bits.exe' }), (New-Entry startup 'odd' "<b>_odd`n{x}</b>" @{ command = 'C:\odd\odd.exe' }))
        $script:Signers['C:\n\bits.exe'] = [pscustomobject]@{ state = 'valid'; name = 'Microsoft Windows' }
        Show-Result (New-Result (& $snap @()) (& $snap $items)) ''
        Wait-Page ResultPage; Save-Picture '6-result'
        $text = @(Get-AllText $script:Ui.ResultList)
        foreach ($wanted in 'What changed with Free Video Converter', 'Look closely (1)', '<b>_odd {x}</b>') { True ($text -contains $wanted) "missing: $wanted" }
        True (($text -join '|') -match 'The task is marked as hidden') 'risky findings should start open'
        True (($text -join '|') -match 'Downloads updates and other files') 'the explanation of a known name should show without opening the card'
        $before = $text.Count
        $script:Ui.ResultList.Children | Where-Object { $_ -is [Windows.Controls.Border] } | ForEach-Object { $_.Child.Children[0].IsChecked = $true }
        True (@(Get-AllText $script:Ui.ResultList).Count -gt $before) 'opening a card shows nothing'
        Set-Theme light; Save-Picture '7-result-light'; Set-Theme dark; Save-Picture '8-result-dark'
    }
} finally {
    if ($Live) { Remove-ItemProperty $run 'ResidueApp' -ErrorAction SilentlyContinue }
    if (Test-Path variable:script:Window) { $script:Window.Close() }
    if (Test-Path variable:script:Runspace) { $script:Runspace.Dispose() }
    Remove-Item -LiteralPath $temp -Recurse -Force
}
if ($script:Failures) { Write-Host "$script:Failures failed" -ForegroundColor Red; exit 1 }
Write-Host 'All app tests passed' -ForegroundColor Green
