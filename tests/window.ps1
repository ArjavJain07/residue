# Installs a real program through the Residue window, clicking through the installer's own pages, then uninstalls it.
# Only for throwaway machines. -App is the folder that holds app.ps1, so a packaged copy can be tested.
param([Parameter(Mandatory)][string]$Url, [Parameter(Mandatory)][string]$File, [Parameter(Mandatory)][string]$App)
$ErrorActionPreference = 'Stop'; $ProgressPreference = 'SilentlyContinue'
$dir = Join-Path $env:RUNNER_TEMP 'dl'; [void](New-Item -ItemType Directory $dir -Force)
$setup = Join-Path $dir $File
Invoke-WebRequest -UseBasicParsing -Uri $Url -OutFile $setup
"Windows: $((Get-CimInstance Win32_OperatingSystem).Caption) $env:PROCESSOR_ARCHITECTURE"

'=== LAUNCHER'
# Marked as downloaded, as after a real download. An installer is dropped on the launcher.
Get-ChildItem -LiteralPath $App -File | ForEach-Object { Set-Content -LiteralPath $_.FullName -Stream Zone.Identifier -Value "[ZoneTransfer]`r`nZoneId=3" }
cmd /c "`"$App\Residue App.cmd`" `"$setup`""
$window = $null
for ($i = 0; $i -lt 100 -and -not $window; $i++) { Start-Sleep -Milliseconds 300; $window = Get-Process powershell | Where-Object { $_.MainWindowTitle -eq 'Residue' } | Select-Object -First 1 }
if (-not $window) { throw 'the launcher opened no window' }
Start-Sleep 3
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$root = [Windows.Automation.AutomationElement]::FromHandle($window.MainWindowHandle)
$names = @($root.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name })
"opened with: $($names -join ' | ')"
if ($names -notcontains $File) { throw 'the dropped installer is not shown' }
[void]$window.CloseMainWindow(); if (-not $window.WaitForExit(10000)) { throw 'the window did not close' }

. (Join-Path $App 'app.ps1') -Folder (Join-Path $env:RUNNER_TEMP 'window')
Add-Type -Namespace Native -Name Win -MemberDefinition '[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);'
function Step { $script:Window.Dispatcher.Invoke([Action] { }, [Windows.Threading.DispatcherPriority]::ApplicationIdle); Start-Sleep -Milliseconds 50 }
function Wait-Page([string]$page) {
    $end = (Get-Date).AddSeconds(150)
    do { Step; if ($script:Page -eq 'MessagePage') { throw "message: $($script:Ui.MessageText.Text)" } } while ($script:Page -ne $page -and (Get-Date) -lt $end)
    if ($script:Page -ne $page) { throw "stuck on $($script:Page) instead of $page" }
}
function Press($button) { $button.RaiseEvent((New-Object Windows.RoutedEventArgs ([Windows.Controls.Primitives.ButtonBase]::ClickEvent))) }
function Show-Text($element) {
    if ($element -is [Windows.Controls.TextBlock]) { "  $($element.Text)" }
    foreach ($child in [Windows.LogicalTreeHelper]::GetChildren($element)) { if ($child -is [Windows.DependencyObject]) { Show-Text $child } }
}
New-Window; $script:Window.Show()
Select-Installer $setup; Wait-Page ConfirmPage
"confirm: $($script:Ui.ConfirmSigner.Text)"
$clock = [Diagnostics.Stopwatch]::StartNew()
Press $script:Ui.StartButton; Wait-Page WaitPage
"installer open after $([int]$clock.Elapsed.TotalSeconds) s"

# These installers give their Next, Install and Finish buttons number 1.
$titles = @(); $end = (Get-Date).AddSeconds(150); $early = $false
while ((Test-Running $script:Process) -and (Get-Date) -lt $end) {
    if (-not $early -and $titles.Count) {
        # Coming back too early must give a warning, not a result.
        $early = $true; Press $script:Ui.DoneButton; Step
        "too early: $($script:Page), $($script:Ui.WaitNote.Text)"
        if ($script:Page -ne 'WaitPage') { throw 'no warning while the installer was open' }
    }
    $script:Process.Refresh()
    if ($script:Process.MainWindowHandle -ne 0) { $titles += $script:Process.MainWindowTitle; [void][Native.Win]::PostMessage($script:Process.MainWindowHandle, 0x111, [IntPtr]1, [IntPtr]::Zero) }
    1..30 | ForEach-Object { Step }
}
"clicked $($titles.Count) times: $(($titles | Select-Object -Unique) -join ' | ')"
if (Test-Running $script:Process) { throw 'the installer did not finish' }
Start-Sleep 3
Press $script:Ui.DoneButton; Wait-Page ResultPage
'=== RESULT'; Show-Text $script:Ui.ResultList
$programs = @((Get-ChildItem "$Folder\*-before.json" | ForEach-Object { New-Result (Import-Snapshot $_.FullName) (Import-Snapshot ($_.FullName -replace 'before\.json$', 'after.json')) }).findings | Where-Object { $_.area -eq 'program' } | ForEach-Object name)
if (-not $programs.Count) { throw 'the installed program is not in the result' }

'=== UNINSTALL'
$keys = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*', 'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*'
foreach ($entry in @(Get-ItemProperty $keys -ErrorAction SilentlyContinue | Where-Object { $_.PSObject.Properties['DisplayName'] -and $programs -contains $_.DisplayName })) {
    # Finish pages often start the program, which would block the uninstaller.
    $exe = $(if ($entry.UninstallString -match '^"([^"]+)"') { $Matches[1] } else { $entry.UninstallString })
    $place = Split-Path $exe
    Get-Process | Where-Object { $_.Path -and $_.Path.StartsWith("$place\", [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force
    Start-Process $exe '/S'
    for ($i = 0; $i -lt 45 -and (Test-Path -LiteralPath $entry.PSPath); $i++) { Start-Sleep 1 }
    "$($entry.DisplayName): $(if (Test-Path -LiteralPath $entry.PSPath) { 'STILL INSTALLED' } else { 'uninstalled' })"
}
Start-Sleep 5
Press $script:Ui.BackButton; Wait-Page HomePage
Press $script:Ui.SavedList.Children[0].Child.Children[0].Children[1]; Wait-Page ResultPage
'=== LEFTOVERS'; Show-Text $script:Ui.ResultList
$script:Window.Close()
'WINDOW TEST PASSED'
[Environment]::Exit(0)
