<#
.SYNOPSIS
    The Residue window. It shows what residue.ps1 finds, without any commands to type.
.DESCRIPTION
    Open it with "Residue App.cmd". All reading and comparing happens in residue.ps1.
.PARAMETER Installer
    An installer to start with. Dropping a file on "Residue App.cmd" uses this.
.PARAMETER Folder
    Where snapshots and reports are saved. The default is "snapshots" next to this script.
#>
param([string]$Installer, [string]$Folder)
. (Join-Path $PSScriptRoot 'residue.ps1') -Folder $(if ($Folder) { $Folder } else { Join-Path $PSScriptRoot 'snapshots' })
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase

$Colors = @{
    light = @{ Page = '#f6f6f2'; Panel = '#ffffff'; Ink = '#22241f'; Quiet = '#5f6459'; Line = '#d6d8cf'; High = '#b3261e'; Notice = '#8a5a00'; Info = '#4d6470'; Main = '#1f5f8b'; MainInk = '#ffffff'; Hover = '#ecede6' }
    dark  = @{ Page = '#1a1c18'; Panel = '#252822'; Ink = '#ebece5'; Quiet = '#a9ae9f'; Line = '#41453b'; High = '#ff9a8f'; Notice = '#f0bd5c'; Info = '#a3bccb'; Main = '#8cc4ee'; MainInk = '#10202c'; Hover = '#30342c' }
}

$Xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="Residue" Width="880" Height="720" MinWidth="560" MinHeight="460" WindowStartupLocation="CenterScreen"
        Background="{DynamicResource Page}" Foreground="{DynamicResource Ink}" FontFamily="Segoe UI" FontSize="15" UseLayoutRounding="True" AllowDrop="True">
  <Window.Resources>
    <Style TargetType="TextBlock"><Setter Property="TextWrapping" Value="Wrap"/></Style>
    <Style x:Key="Focus"><Setter Property="Control.Template"><Setter.Value><ControlTemplate><Rectangle Margin="-3" RadiusX="7" RadiusY="7" StrokeThickness="2" Stroke="{DynamicResource Main}"/></ControlTemplate></Setter.Value></Setter></Style>
    <Style TargetType="Button">
      <Setter Property="Foreground" Value="{DynamicResource Ink}"/><Setter Property="Background" Value="{DynamicResource Panel}"/><Setter Property="BorderBrush" Value="{DynamicResource Line}"/>
      <Setter Property="Padding" Value="14,7"/><Setter Property="Cursor" Value="Hand"/><Setter Property="FocusVisualStyle" Value="{StaticResource Focus}"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}" BorderThickness="1" CornerRadius="5" Padding="{TemplateBinding Padding}"><ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/></Border>
        <ControlTemplate.Triggers><Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="{DynamicResource Main}"/></Trigger><Trigger Property="IsEnabled" Value="False"><Setter Property="Opacity" Value="0.5"/></Trigger></ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="MainButton" TargetType="Button" BasedOn="{StaticResource {x:Type Button}}">
      <Setter Property="Background" Value="{DynamicResource Main}"/><Setter Property="Foreground" Value="{DynamicResource MainInk}"/><Setter Property="BorderBrush" Value="{DynamicResource Main}"/><Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Padding" Value="20,10"/>
    </Style>
    <Style x:Key="LinkButton" TargetType="Button" BasedOn="{StaticResource {x:Type Button}}">
      <Setter Property="Background" Value="Transparent"/><Setter Property="BorderBrush" Value="Transparent"/><Setter Property="Foreground" Value="{DynamicResource Main}"/><Setter Property="Padding" Value="6,4"/>
    </Style>
    <Style x:Key="Card" TargetType="ToggleButton">
      <Setter Property="Foreground" Value="{DynamicResource Ink}"/><Setter Property="Cursor" Value="Hand"/><Setter Property="FocusVisualStyle" Value="{StaticResource Focus}"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ToggleButton">
        <Border x:Name="b" Background="Transparent" CornerRadius="6" Padding="14,10"><DockPanel>
          <TextBlock x:Name="a" DockPanel.Dock="Left" Text="&#x25B8;" Width="22" Foreground="{DynamicResource Quiet}"/><ContentPresenter/></DockPanel></Border>
        <ControlTemplate.Triggers><Trigger Property="IsChecked" Value="True"><Setter TargetName="a" Property="Text" Value="&#x25BE;"/></Trigger><Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="Background" Value="{DynamicResource Hover}"/></Trigger></ControlTemplate.Triggers>
      </ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Thumb" TargetType="Thumb"><Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Thumb"><Border Margin="3,0" CornerRadius="4" Background="{DynamicResource Quiet}" Opacity="0.6"/></ControlTemplate></Setter.Value></Setter></Style>
    <Style TargetType="ScrollBar"><Setter Property="Width" Value="14"/><Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ScrollBar">
      <Grid Background="Transparent"><Track x:Name="PART_Track" IsDirectionReversed="True">
        <Track.DecreaseRepeatButton><RepeatButton Command="ScrollBar.PageUpCommand" Opacity="0" Focusable="False"/></Track.DecreaseRepeatButton>
        <Track.IncreaseRepeatButton><RepeatButton Command="ScrollBar.PageDownCommand" Opacity="0" Focusable="False"/></Track.IncreaseRepeatButton>
        <Track.Thumb><Thumb Style="{StaticResource Thumb}"/></Track.Thumb></Track></Grid>
    </ControlTemplate></Setter.Value></Setter></Style>
    <Style x:Key="H1" TargetType="TextBlock" BasedOn="{StaticResource {x:Type TextBlock}}"><Setter Property="FontSize" Value="28"/><Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Margin" Value="0,0,0,8"/></Style>
    <Style x:Key="H2" TargetType="TextBlock" BasedOn="{StaticResource {x:Type TextBlock}}"><Setter Property="FontSize" Value="19"/><Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Margin" Value="0,24,0,8"/></Style>
    <Style x:Key="Soft" TargetType="TextBlock" BasedOn="{StaticResource {x:Type TextBlock}}"><Setter Property="Foreground" Value="{DynamicResource Quiet}"/></Style>
  </Window.Resources>
  <Grid>
    <ScrollViewer x:Name="HomePage" VerticalScrollBarVisibility="Auto" Focusable="False"><StackPanel Margin="40,32" MaxWidth="760">
      <TextBlock Style="{StaticResource H1}" Text="See what a program really changes"/>
      <TextBlock Style="{StaticResource Soft}" Text="Residue looks at your PC, starts the installer you choose, then explains every change in plain words. It only reads. It never changes or removes anything itself."/>
      <Border BorderBrush="{DynamicResource Line}" Background="{DynamicResource Panel}" BorderThickness="1" CornerRadius="8" Margin="0,22,0,10" Padding="24,30"><StackPanel>
        <Button x:Name="ChooseButton" Style="{StaticResource MainButton}" HorizontalAlignment="Center" Content="Choose an installer"/>
        <TextBlock x:Name="DropHint" Style="{StaticResource Soft}" HorizontalAlignment="Center" Margin="0,12,0,0" Text="or drop one here (.exe, .msi, .bat or .cmd)"/>
      </StackPanel></Border>
      <Border BorderBrush="{DynamicResource Line}" Background="{DynamicResource Panel}" BorderThickness="1" CornerRadius="8" Margin="0,4,0,10" Padding="18,14"><DockPanel>
        <Button x:Name="CheckButton" DockPanel.Dock="Right" VerticalAlignment="Center" Margin="16,0,0,0" Content="Check my PC"/>
        <StackPanel><TextBlock FontWeight="SemiBold" Text="Nothing to install?"/><TextBlock x:Name="CheckText" Style="{StaticResource Soft}"/></StackPanel>
      </DockPanel></Border>
      <Button x:Name="ManualButton" Style="{StaticResource LinkButton}" HorizontalAlignment="Left" Content="Checking something else, such as a Microsoft Store app?"/>
      <StackPanel x:Name="AdminBox" Margin="6,8,0,0"><TextBlock Style="{StaticResource Soft}" Text="Residue can't see antivirus exceptions unless it runs as administrator. Everything else works. As administrator, the installer also starts with those rights."/>
        <Button x:Name="AdminButton" Style="{StaticResource LinkButton}" HorizontalAlignment="Left" Margin="-6,2,0,0" Content="Restart as administrator"/></StackPanel>
      <TextBlock x:Name="SavedTitle" Style="{StaticResource H2}" Text="Saved installs"/>
      <StackPanel x:Name="SavedList"/>
    </StackPanel></ScrollViewer>
    <StackPanel x:Name="ConfirmPage" Margin="40,32" MaxWidth="760" Visibility="Collapsed">
      <TextBlock Style="{StaticResource H1}" Text="Ready to start this installer?"/>
      <Border BorderBrush="{DynamicResource Line}" Background="{DynamicResource Panel}" BorderThickness="1" CornerRadius="8" Padding="18,14" Margin="0,8,0,16"><StackPanel>
        <TextBlock x:Name="ConfirmFile" FontWeight="SemiBold" FontSize="17"/><TextBlock x:Name="ConfirmPath" Style="{StaticResource Soft}" Margin="0,2,0,8"/><TextBlock x:Name="ConfirmSigner"/></StackPanel></Border>
      <TextBlock Text="The program will really be installed. Residue shows what it changes but doesn't protect you from it. If you don't trust it, stop here."/>
      <StackPanel Orientation="Horizontal" Margin="0,22,0,0"><Button x:Name="StartButton" Style="{StaticResource MainButton}" Content="Start"/><Button x:Name="CancelButton" Margin="10,0,0,0" Content="Cancel"/></StackPanel>
    </StackPanel>
    <StackPanel x:Name="BusyPage" Margin="40,32" MaxWidth="760" VerticalAlignment="Center" Visibility="Collapsed">
      <TextBlock x:Name="BusyTitle" Style="{StaticResource H1}" AutomationProperties.LiveSetting="Polite"/>
      <ProgressBar x:Name="BusyBar" Height="6" Margin="0,10" BorderThickness="0" Background="{DynamicResource Line}" Foreground="{DynamicResource Main}" AutomationProperties.Name="Progress"/>
      <TextBlock x:Name="BusyText" Style="{StaticResource Soft}"/>
    </StackPanel>
    <StackPanel x:Name="WaitPage" Margin="40,32" MaxWidth="760" VerticalAlignment="Center" Visibility="Collapsed">
      <TextBlock x:Name="WaitTitle" Style="{StaticResource H1}"/>
      <TextBlock x:Name="WaitText"/>
      <TextBlock x:Name="WaitNote" Foreground="{DynamicResource Notice}" Margin="0,14,0,0" Visibility="Collapsed" AutomationProperties.LiveSetting="Polite"/>
      <Button x:Name="DoneButton" Style="{StaticResource MainButton}" HorizontalAlignment="Left" Margin="0,22,0,0"/>
      <TextBlock Style="{StaticResource Soft}" Margin="0,18,0,0" Text="If you need to restart your PC, go ahead. Open Residue again afterwards and choose Compare now."/>
    </StackPanel>
    <StackPanel x:Name="MessagePage" Margin="40,32" MaxWidth="760" VerticalAlignment="Center" Visibility="Collapsed">
      <TextBlock x:Name="MessageTitle" Style="{StaticResource H1}"/><TextBlock x:Name="MessageText"/>
      <Button x:Name="MessageButton" Style="{StaticResource MainButton}" HorizontalAlignment="Left" Margin="0,22,0,0" Content="Back to start"/>
    </StackPanel>
    <DockPanel x:Name="ResultPage" Visibility="Collapsed">
      <Border DockPanel.Dock="Top" BorderBrush="{DynamicResource Line}" BorderThickness="0,0,0,1" Padding="40,14"><DockPanel MaxWidth="760" LastChildFill="False">
        <Button x:Name="BackButton" Content="Back to start"/><Button x:Name="ReportButton" DockPanel.Dock="Right" Content="Open full report"/><Button x:Name="ShareButton" DockPanel.Dock="Right" Content="Make a copy to share" Margin="0,0,8,0" HorizontalAlignment="Right"/></DockPanel></Border>
      <ScrollViewer x:Name="ResultScroll" VerticalScrollBarVisibility="Auto" Focusable="False"><StackPanel x:Name="ResultList" Margin="40,24" MaxWidth="760"/></ScrollViewer>
    </DockPanel>
  </Grid>
</Window>
'@

# ---------------------------------------------------------------- Helpers

function New-Text([string]$text, [string]$style = '', [string]$color = '', [string]$margin = '') {
    $t = New-Object Windows.Controls.TextBlock
    $t.Text = $text -replace '\p{C}', ' '
    $t.TextWrapping = 'Wrap'
    if ($style) { $t.Style = $script:Window.FindResource($style) }
    if ($color) { $t.SetResourceReference([Windows.Controls.TextBlock]::ForegroundProperty, $color) }
    if ($margin) { $t.Margin = (New-Object Windows.ThicknessConverter).ConvertFromInvariantString($margin) }
    $t
}
function New-Panel { $b = New-Object Windows.Controls.Border; $b.BorderThickness = 1; $b.CornerRadius = 6; $b.Margin = '0,0,0,8'
    $b.SetResourceReference([Windows.Controls.Border]::BorderBrushProperty, 'Line'); $b.SetResourceReference([Windows.Controls.Border]::BackgroundProperty, 'Panel'); $b }

$Pages = 'HomePage', 'ConfirmPage', 'BusyPage', 'WaitPage', 'MessagePage', 'ResultPage'
function Show-Page([string]$page) {
    $script:Page = $page
    foreach ($p in $Pages) { $script:Ui[$p].Visibility = $(if ($p -eq $page) { 'Visible' } else { 'Collapsed' }) }
    $focus = @{ HomePage = 'ChooseButton'; ConfirmPage = 'StartButton'; WaitPage = 'DoneButton'; MessagePage = 'MessageButton'; ResultPage = 'BackButton' }[$page]
    if ($focus) { [void]$script:Ui[$focus].Focus() }
}
function Show-Message([string]$title, [string]$text) {
    $script:Ui.MessageTitle.Text = $title; $script:Ui.MessageText.Text = $text -replace '\p{C}', ' '
    Show-Page MessagePage
}

# Reading takes a while, so it happens in the background. Only one job runs at a time.
function Start-Work([string]$title, [scriptblock]$work, $argument, [scriptblock]$then) {
    if ($script:Job) { return }
    $script:Shared.text = ''; $script:Shared.done = 0; $script:Shared.total = 0
    $script:Ui.BusyTitle.Text = $title; $script:Ui.BusyText.Text = ''; $script:Ui.BusyBar.Value = 0
    Show-Page BusyPage
    $shell = [PowerShell]::Create(); $shell.Runspace = $script:Runspace
    [void]$shell.AddScript($work.ToString()).AddArgument($argument)
    $script:Job = @{ shell = $shell; handle = $shell.BeginInvoke(); then = $then }
    $script:Timer.Start()
}
function Update-Work {
    if (-not $script:Job) { $script:Timer.Stop(); return }
    if (-not $script:Job.handle.IsCompleted) {
        if ($script:Shared.total) {
            $script:Ui.BusyText.Text = "Reading: $($script:Shared.text)"
            $script:Ui.BusyBar.Maximum = $script:Shared.total; $script:Ui.BusyBar.Value = $script:Shared.done
        }
        return
    }
    $script:Timer.Stop()
    $job = $script:Job; $script:Job = $null
    try { $result = @($job.shell.EndInvoke($job.handle)) | Select-Object -Last 1 }
    catch { Show-Message "That didn't work" $_.Exception.GetBaseException().Message; return }
    finally { $job.shell.Dispose() }
    & $job.then $result
}

# ---------------------------------------------------------------- Steps

function Get-SavedInstalls {
    @(Get-ChildItem -LiteralPath $Folder -Filter '*-before.json' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending | ForEach-Object {
        $id = $_.Name -replace '-before\.json$', ''
        [pscustomobject]@{ id = $id; title = $id -replace '-\d{8}-\d{6}$', ''; date = $_.LastWriteTime; done = Test-Path -LiteralPath (Join-Path $Folder "$id-after.json") }
    })
}

function Show-Home {
    $list = $script:Ui.SavedList; $list.Children.Clear()
    $saved = @(Get-SavedInstalls | Select-Object -First 30)
    $script:Ui.SavedTitle.Visibility = $(if ($saved.Count) { 'Visible' } else { 'Collapsed' })
    foreach ($s in $saved) {
        $panel = New-Panel; $row = New-Object Windows.Controls.DockPanel; $row.Margin = '14,10'; $panel.Child = $row
        $buttons = New-Object Windows.Controls.StackPanel; $buttons.Orientation = 'Horizontal'; $buttons.VerticalAlignment = 'Center'
        [Windows.Controls.DockPanel]::SetDock($buttons, 'Right'); [void]$row.Children.Add($buttons)
        $choices = @(if ($s.done) { @('See changes', { Open-Saved $this.Tag }), @("What's left?", { Open-Leftovers $this.Tag }) } else { , @('Compare now', { Complete-Install $this.Tag }) })
        foreach ($c in $choices) {
            $b = New-Object Windows.Controls.Button; $b.Content = $c[0]; $b.Tag = $s.id; $b.Margin = '8,0,0,0'; $b.Add_Click($c[1])
            [Windows.Automation.AutomationProperties]::SetName($b, "$($c[0]) $($s.title)")
            if ($c[0] -like 'What*') { $b.ToolTip = 'After you uninstall it: shows what it left behind' }
            [void]$buttons.Children.Add($b)
        }
        $text = New-Object Windows.Controls.StackPanel; [void]$row.Children.Add($text)
        $title = New-Text $s.title; $title.FontWeight = 'SemiBold'; [void]$text.Children.Add($title)
        [void]$text.Children.Add((New-Text "$($s.date.ToString('g'))$(if (-not $s.done) { ', not finished' })" 'Soft'))
        [void]$list.Children.Add($panel)
    }
    $last = Get-Item -LiteralPath (Join-Path $Folder 'last-check.json') -ErrorAction SilentlyContinue
    $script:Ui.CheckText.Text = "See what starts by itself and what looks unusual.$(if ($last) { " Last check: $($last.LastWriteTime.ToString('g'))." } else { ' It takes about a minute.' })"
    Show-Page HomePage
}

function Select-Installer([string]$path) {
    if ($script:Job) { return }
    if ($path -notmatch '\.(exe|msi|bat|cmd)$' -or -not (Test-Path -LiteralPath $path -PathType Leaf)) {
        Show-Message "Residue can't start that file" 'It can start .exe, .msi, .bat and .cmd files. For anything else, use "Checking something else" on the start page.'; return
    }
    $script:Path = (Resolve-Path -LiteralPath $path).ProviderPath
    Start-Work 'Checking who made it' { param($p) Get-InstallerInfo $p } $script:Path {
        param($info)
        $script:Info = $info
        $script:Ui.ConfirmFile.Text = $info.file; $script:Ui.ConfirmPath.Text = $script:Path
        $script:Ui.ConfirmSigner.Text = $(if ($info.signer) { "Signed by $($info.signer)" } else { 'It has no valid signature, so Windows cannot confirm who made it.' })
        $script:Ui.ConfirmSigner.SetResourceReference([Windows.Controls.TextBlock]::ForegroundProperty, $(if ($info.signer) { 'Ink' } else { 'High' }))
        Show-Page ConfirmPage
    }
}

function Show-Wait([bool]$installer) {
    $script:Ui.WaitNote.Visibility = 'Collapsed'
    $script:Ui.WaitTitle.Text = $(if ($installer) { 'Now finish the install' } else { 'Now make your change' })
    $script:Ui.WaitText.Text = $(if ($installer) { "The installer is open in its own window. Follow its steps, then come back here. If you don't see it, look for it on the taskbar." } else { 'Install the app or change what you want to check. Then come back here.' })
    $script:Ui.DoneButton.Content = $(if ($installer) { "I've finished installing" } else { "I'm done, compare now" })
    Show-Page WaitPage
}

function Start-Install {
    $script:Current = New-InstallName $script:Path
    Start-Work 'Looking at your PC before the install' {
        param($a)
        $script:Name = $a.name
        [void](Save-Before $a.info)
        try { $process = Start-Installer $a.path '' }
        catch {
            # Nothing was installed, so there is nothing to keep.
            Remove-Item -LiteralPath (Join-Path $Folder "$($a.name)-before.json")
            throw "The installer did not start. $($_.Exception.GetBaseException().Message)"
        }
        [pscustomobject]@{ process = $process }
    } @{ name = $script:Current; info = $script:Info; path = $script:Path } { param($r) $script:Process = $r.process; Show-Wait $true }
}

function Start-Manual {
    $script:Current = New-InstallName 'My-change'; $script:Process = $null
    Start-Work 'Looking at your PC' { param($n) $script:Name = $n; [void](Save-Before) } $script:Current { Show-Wait $false }
}

function Complete-Wait {
    if ($script:Ui.WaitNote.Visibility -ne 'Visible' -and (Test-Running $script:Process)) {
        $script:Ui.WaitNote.Text = 'The installer still seems to be open. Close it first, or compare anyway.'
        $script:Ui.WaitNote.Visibility = 'Visible'; $script:Ui.DoneButton.Content = 'Compare anyway'
        return
    }
    Complete-Install $script:Current
}

$ShowResult = { param($r) Show-Result $r.result $r.report }
function Complete-Install([string]$id) {
    Start-Work 'Comparing' {
        param($n)
        $script:Name = $n; $result = Get-Comparison
        $report = Join-Path $Folder "$n-report.html"; Save-Text $report (ConvertTo-Report $result)
        [pscustomobject]@{ result = $result; report = $report }
    } $id $ShowResult
}
function Open-Saved([string]$id) {
    Start-Work 'Opening' {
        param($n)
        $result = New-Result (Import-Snapshot (Join-Path $Folder "$n-before.json")) (Import-Snapshot (Join-Path $Folder "$n-after.json"))
        $report = Join-Path $Folder "$n-report.html"; Save-Text $report (ConvertTo-Report $result)
        [pscustomobject]@{ result = $result; report = $report }
    } $id $ShowResult
}
function Start-Check {
    Start-Work 'Checking your PC' {
        $result = Get-Check
        $report = Join-Path $Folder 'check-report.html'; Save-Text $report (ConvertTo-Report $result)
        [pscustomobject]@{ result = $result; report = $report }
    } $null $ShowResult
}
function Open-Leftovers([string]$id) {
    Start-Work 'Looking for leftovers' {
        param($n)
        $result = Get-Leftovers $n
        $report = Join-Path $Folder "$n-leftovers.html"; Save-Text $report (ConvertTo-Report $result)
        [pscustomobject]@{ result = $result; report = $report }
    } $id $ShowResult
}

# ---------------------------------------------------------------- Result

function Add-CardBody($body, $f, $program, [string]$group) {
    foreach ($c in $f.clues) { [void]$body.Children.Add((New-Text "$([char]0x2022) $c" '' 'High' '0,0,0,6')) }
    if ($f.note) { $t = New-Text $f.note '' '' '0,0,0,8'; $t.FontWeight = 'SemiBold'; [void]$body.Children.Add($t) }
    [void]$body.Children.Add((New-Text $(if ($f.change -eq 'removed') { 'This was there before and is gone now.' } else { "$($f.what) $($f.why)" }) '' '' '0,0,0,8'))
    $lines = @(Get-Lines $f)
    if ($lines.Count) {
        # A text box, so that people can copy from it.
        $box = New-Object Windows.Controls.TextBox
        $box.Text = ($lines | ForEach-Object { $_ -replace '\p{C}', ' ' }) -join "`n"; $box.IsReadOnly = $true; $box.TextWrapping = 'Wrap'; $box.BorderThickness = 0; $box.Padding = '10,8'; $box.Margin = '0,0,0,10'
        $box.FontFamily = 'Consolas'; $box.FontSize = 13
        $box.SetResourceReference([Windows.Controls.Control]::BackgroundProperty, 'Page'); $box.SetResourceReference([Windows.Controls.Control]::ForegroundProperty, 'Ink')
        [Windows.Automation.AutomationProperties]::SetName($box, 'Details')
        [void]$body.Children.Add($box)
    }
    if ($f.link) { [void]$body.Children.Add((New-Text "Link to ${program}: $($f.link)" '' '' '0,0,0,8')) }
    elseif ($program -and $group -ne 'other') { [void]$body.Children.Add((New-Text "Link to ${program}: none found. That doesn't make it harmless." '' '' '0,0,0,8')) }
    if ($f.change -ne 'removed') { [void]$body.Children.Add((New-Text "If you don't want it: $($f.undo)")) }
    $row = New-Object Windows.Controls.WrapPanel; $row.Margin = '0,8,0,0'
    $add = { param($label, $tip, $tag, $click) $b = New-Object Windows.Controls.Button; $b.Content = $label; $b.ToolTip = $tip; $b.Tag = $tag; $b.Margin = '0,4,8,0'; $b.Add_Click($click); [void]$row.Children.Add($b) }
    foreach ($a in Get-Actions $f) { & $add $a.label $a.tip $a { Open-Action $this.Tag } }
    if ($script:Result.mode -eq 'check' -and $f.mark) {
        if ($f.familiar) { & $add 'Point it out again' 'Removes your mark' $f { Switch-Known $this.Tag } }
        else { & $add 'I know this one' 'Later checks stop pointing it out, unless it changes' $f { Switch-Known $this.Tag } }
    }
    if ($row.Children.Count) { [void]$body.Children.Add($row) }
}

# These open a page of Windows, a folder or the browser. Residue itself changes nothing there.
function Open-Action($a) {
    $script:Opened = $a
    if ($script:Quiet) { return }
    try { if ($a.arguments) { Start-Process $a.file $a.arguments } else { Start-Process $a.file } }
    catch { [void][Windows.MessageBox]::Show($script:Window, "Windows could not open this.`n`n$($_.Exception.Message)", 'Residue') }
}
function Switch-Known($f) {
    try { Set-Known $f (-not $f.familiar) } catch { [void][Windows.MessageBox]::Show($script:Window, $_.Exception.Message, 'Residue'); return }
    $offset = $script:Ui.ResultScroll.VerticalOffset
    if ($script:Report) { Save-Text $script:Report (ConvertTo-Report $script:Result) }
    Show-Result $script:Result $script:Report
    $script:Ui.ResultScroll.UpdateLayout(); $script:Ui.ResultScroll.ScrollToVerticalOffset($offset)
}

function New-Card($f, $program, [string]$group) {
    $panel = New-Panel; $stack = New-Object Windows.Controls.StackPanel; $panel.Child = $stack
    $head = New-Object Windows.Controls.Primitives.ToggleButton; $head.Style = $script:Window.FindResource('Card')
    $text = New-Object Windows.Controls.StackPanel
    [void]$text.Children.Add((New-Text "$($f.label), $($f.status)" 'Soft'))
    $name = New-Text $f.name; $name.FontWeight = 'SemiBold'; $name.FontSize = 16; [void]$text.Children.Add($name)
    if ($f.known) { [void]$text.Children.Add((New-Text $f.known '' '' '0,2,0,2')) }
    if ($f.publisher) { [void]$text.Children.Add((New-Text "Signed by $($f.publisher)" 'Soft')) }
    $head.Content = $text
    [Windows.Automation.AutomationProperties]::SetName($head, "$($f.label), $($f.status): $($f.name)")
    $body = New-Object Windows.Controls.StackPanel; $body.Margin = '36,4,16,14'; $body.Visibility = 'Collapsed'
    # The details are built only when somebody opens them, which keeps long results fast.
    $head.Tag = @{ body = $body; f = $f; program = $program; group = $group }
    $head.Add_Checked({ $t = $this.Tag; if (-not $t.body.Children.Count) { Add-CardBody $t.body $t.f $t.program $t.group }; $t.body.Visibility = 'Visible' })
    $head.Add_Unchecked({ $this.Tag.body.Visibility = 'Collapsed' })
    [void]$stack.Children.Add($head); [void]$stack.Children.Add($body)
    if ($group -eq 'high') { $head.IsChecked = $true }
    $panel
}

function Show-Result($result, [string]$report) {
    $script:Report = $report; $script:Result = $result
    $list = $script:Ui.ResultList; $list.Children.Clear()
    $add = { param($x) [void]$list.Children.Add($x) }
    $left = $result.mode -eq 'leftovers'; $check = $result.mode -eq 'check'
    $program = $(if ($result.program) { $result.program } else { 'the install' })
    & $add (New-Text $(if ($check) { "What's on this PC" } elseif ($left) { "What $program left behind" } elseif ($result.program) { "What changed with $program" } else { 'What changed' }) 'H1')
    if ($check) { & $add (New-Text (Get-CheckIntro $result)) }
    elseif ($left) { & $add (New-Text "If you haven't restarted since uninstalling, do that and check again. Another program may need some of these, so remove only what you understand." 'Soft') }
    else { & $add (New-Text "This shows changes. It can't tell whether something is malware. If you don't recognise something, look up its name before you act." 'Soft') }
    foreach ($w in $result.warnings) { & $add (New-Text $w '' 'Notice' '0,8,0,0') }
    if (-not @($result.findings).Count) { & $add (New-Text (Get-NothingText $result) 'H2') }
    $color = @{ high = 'High'; notice = 'Notice'; info = 'Info'; other = 'Info'; new = 'Info'; known = 'Info' }
    foreach ($g in Get-Groups $result) {
        & $add (New-Text "$($g.title) ($($g.findings.Count))" 'H2' $color[$g.key])
        if ($g.about) { & $add (New-Text $g.about 'Soft' '' '0,0,0,8') }
        foreach ($f in $g.findings) { & $add (New-Card $f $result.program $g.key) }
    }
    if (-not $left -and -not $check) { & $add (New-Text "Planning to uninstall it later? Come back afterwards and choose What's left? on the start page." 'Soft' '' '0,16,0,0') }
    $script:Ui.ResultScroll.ScrollToTop()
    Show-Page ResultPage
}

# ---------------------------------------------------------------- Window

function Set-Theme([string]$theme) {
    foreach ($k in $Colors[$theme].Keys) { 
        # WPF does not accept the wrapper that PowerShell puts around new objects.
        $brush = New-Object Windows.Media.SolidColorBrush ([Windows.Media.ColorConverter]::ConvertFromString($Colors[$theme][$k]))
        $script:Window.Resources[$k] = $brush.PSObject.BaseObject
    }
}

function New-Icon {
    # A square with a piece left behind.
    $visual = New-Object Windows.Media.DrawingVisual; $c = $visual.RenderOpen()
    $brush = { param($h) New-Object Windows.Media.SolidColorBrush ([Windows.Media.ColorConverter]::ConvertFromString($h)) }
    $c.DrawRoundedRectangle((& $brush '#1f5f8b'), $null, (New-Object Windows.Rect 0, 0, 64, 64), 12, 12)
    $c.DrawRoundedRectangle($null, (New-Object Windows.Media.Pen (& $brush '#ffffff'), 5), (New-Object Windows.Rect 14, 14, 28, 28), 4, 4)
    $c.DrawRectangle((& $brush '#f0bd5c'), $null, (New-Object Windows.Rect 40, 40, 12, 12)); $c.Close()
    $bitmap = New-Object Windows.Media.Imaging.RenderTargetBitmap 64, 64, 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($visual); $bitmap
}

function New-Window {
    $script:Window = [Windows.Markup.XamlReader]::Parse($Xaml)
    $script:Ui = @{}
    foreach ($m in [regex]::Matches($Xaml, 'x:Name="([A-Z]\w+)"')) { $script:Ui[$m.Groups[1].Value] = $script:Window.FindName($m.Groups[1].Value) }
    $light = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize' -ErrorAction SilentlyContinue | ForEach-Object { if ($_.PSObject.Properties['AppsUseLightTheme']) { $_.AppsUseLightTheme } else { 1 } })
    Set-Theme $(if ($light -eq 0) { 'dark' } else { 'light' })
    $script:Window.Icon = New-Icon

    $script:Job = $null; $script:Process = $null; $script:Report = ''; $script:Result = $null; $script:Copy = ''; $script:Opened = $null; $script:Quiet = $false
    $script:Shared = [hashtable]::Synchronized(@{ text = ''; done = 0; total = 0 })
    $script:Runspace = [RunspaceFactory]::CreateRunspace(); $script:Runspace.Open()
    $setup = [PowerShell]::Create(); $setup.Runspace = $script:Runspace
    [void]$setup.AddScript('param($file, $folder, $shared) . $file -Folder $folder; $script:Json = $true; $script:Progress = $shared').AddArgument((Join-Path $PSScriptRoot 'residue.ps1')).AddArgument($Folder).AddArgument($script:Shared)
    [void]$setup.Invoke(); $setup.Dispose()
    $script:Timer = New-Object Windows.Threading.DispatcherTimer
    $script:Timer.Interval = [TimeSpan]::FromMilliseconds(150); $script:Timer.Add_Tick({ Update-Work })

    $ui = $script:Ui
    $admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
    # Windows does not let files be dropped from a normal window onto an administrator's.
    if ($admin) { $ui.AdminBox.Visibility = 'Collapsed'; $ui.DropHint.Text = '.exe, .msi, .bat or .cmd' }
    $ui.ChooseButton.Add_Click({
        $dialog = New-Object Microsoft.Win32.OpenFileDialog
        $dialog.Title = 'Choose an installer'; $dialog.Filter = 'Installers|*.exe;*.msi;*.bat;*.cmd'
        if ($dialog.ShowDialog($script:Window)) { Select-Installer $dialog.FileName }
    })
    $ui.ManualButton.Add_Click({ Start-Manual })
    $ui.AdminButton.Add_Click({
        $arguments = "-NoProfile -ExecutionPolicy Bypass -STA -WindowStyle Hidden -File `"$(Join-Path $PSScriptRoot 'app.ps1')`" -Folder `"$($Folder.TrimEnd('\'))`""
        # Saying no to Windows' question is fine. The window just stays open.
        try { Start-Process "$env:SystemRoot\System32\WindowsPowerShell\v1.0\powershell.exe" $arguments -Verb RunAs; $script:Window.Close() } catch { }
    })
    $ui.StartButton.Add_Click({ Start-Install }); $ui.CancelButton.Add_Click({ Show-Home })
    $ui.CheckButton.Add_Click({ Start-Check }); $ui.DoneButton.Add_Click({ Complete-Wait })
    $ui.MessageButton.Add_Click({ Show-Home }); $ui.BackButton.Add_Click({ Show-Home })
    $ui.ReportButton.Add_Click({ Invoke-Item -LiteralPath $script:Report })
    # Opens the copy as text, so that people read it before they post it.
    $ui.ShareButton.Add_Click({ $script:Copy = Save-Share $script:Result ([IO.Path]::GetFileNameWithoutExtension($script:Report) -replace '-report$', ''); if (-not $script:Quiet) { Invoke-Item -LiteralPath $script:Copy } })
    $script:Window.Add_DragOver({ param($s, $e) $e.Effects = $(if ($script:Page -eq 'HomePage' -and $e.Data.GetDataPresent('FileDrop')) { 'Copy' } else { 'None' }); $e.Handled = $true })
    $script:Window.Add_Drop({ param($s, $e) if ($script:Page -eq 'HomePage' -and $e.Data.GetDataPresent('FileDrop')) { Select-Installer @($e.Data.GetData('FileDrop'))[0] } })
    $script:Window.Add_Closed({ $script:Timer.Stop() })
    Show-Home
}

# Dot-sourcing loads the functions without opening the window. The tests use this.
if ($MyInvocation.InvocationName -ne '.') {
    try {
        New-Window
        if ($Installer) { Select-Installer $Installer }
        [void]$script:Window.ShowDialog()
    } catch { [void][Windows.MessageBox]::Show("Residue could not open its window.`n`n$($_.Exception.Message)", 'Residue') ; exit 1 }
    # Don't wait for a reading that nobody will see.
    [Environment]::Exit(0)
}
