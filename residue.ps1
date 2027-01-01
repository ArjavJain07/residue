<#
.SYNOPSIS
    Shows what a program really changed on your Windows PC, in plain words.
.DESCRIPTION
    residue watch FILE    Do everything in one go: snapshot, start the installer, compare, open a report.
    residue check         Look at this PC as it is now, and show what is new since the last check.
    residue know NAME     Mark something from the last check as known, so that later checks don't point it out.
    residue forget NAME   Undo that.
    residue before        Take a snapshot before you install something.
    residue after         Take another one, compare them and open a report.
    residue leftovers     After uninstalling a program, show what it left behind.
    residue share         Make a text copy of a saved result with private details replaced.
    residue show          List everything that starts by itself or weakens protection right now.
    residue compare A B   Compare two snapshot files.

    Residue only reads. It never changes, removes or uploads anything.
    "watch" also starts the installer you name, exactly as if you had opened it yourself.
.PARAMETER Name
    Keeps several comparisons apart, for example: residue before -Name vpn
.PARAMETER Folder
    Where snapshots and reports are saved. The default is "snapshots" next to this script.
.PARAMETER Json
    Print the result as JSON instead of text, and don't open a report.
.PARAMETER NoOpen
    Save the report without opening it.
.PARAMETER NoPrompt
    With watch: compare as soon as the installer's own process ends, without asking. -Json does the same.
.PARAMETER Share
    With watch, check, after, leftovers and compare: also make the copy for sharing.
.PARAMETER Deep
    Fingerprint whole files instead of their size, date, start and end. Slower, but harder to fool.
.PARAMETER Force
    Replace an existing "before" snapshot.
#>
[CmdletBinding()]
param(
    [Parameter(Position = 0)][ValidateSet('watch', 'check', 'know', 'forget', 'before', 'after', 'leftovers', 'share', 'show', 'compare', 'help')][string]$Command = 'help',
    [Parameter(Position = 1)][string]$First,
    [Parameter(Position = 2)][string]$Second,
    [ValidatePattern('^[A-Za-z0-9_-]{1,40}$')][string]$Name = 'default',
    [string]$Folder,
    [switch]$Json,
    [switch]$NoOpen,
    [switch]$NoPrompt,
    [switch]$Share,
    [switch]$Deep,
    [switch]$Force
)
Set-StrictMode -Version 2
$ErrorActionPreference = 'Stop'
$ResidueVersion = '0.11.0'
$NameGiven = $PSBoundParameters.ContainsKey('Name')
if (-not $Folder) { $Folder = Join-Path $PSScriptRoot 'snapshots' }

# ---------------------------------------------------------------- What each area means
# level: how much attention something NEW in this area deserves before looking at details.

$Areas = [ordered]@{
    startup   = @{ level = 'notice'; label = 'Starts when you sign in'; attack = 'T1547.001'
        what = 'This program runs by itself every time you sign in to Windows.'
        why  = 'Many normal apps do this. Malware does it too, because it brings the malware back after a restart.'
        undo = 'Open Task Manager, choose Startup apps, select it and choose Disable.' }
    task      = @{ level = 'notice'; label = 'Scheduled task'; attack = 'T1053.005'
        what = 'Windows runs this command by itself at set times or when something happens.'
        why  = 'Updaters use tasks. So does software that wants to keep running without being noticed.'
        undo = 'Open Task Scheduler, find the task by its path, right-click it and choose Disable.' }
    service   = @{ level = 'notice'; label = 'Background service'; attack = 'T1543.003'
        what = 'A program that Windows runs in the background, often with more power than your own account.'
        why  = 'A service can run before anyone signs in, and it has no window you would notice.'
        undo = 'Uninstall the program it belongs to. To pause it, open Services and set its startup type to Disabled.' }
    driver    = @{ level = 'notice'; label = 'Driver'; attack = 'T1543.003'
        what = 'Code that runs inside the core of Windows.'
        why  = 'Drivers have full control of the PC. Hardware, VPNs, antivirus and game anti-cheat install them. Little else should.'
        undo = 'Uninstall the program or device it belongs to. Do not delete driver files by hand.' }
    explorer  = @{ level = 'notice'; label = 'File Explorer add-on'; attack = ''
        what = 'It adds something to File Explorer, such as a right-click menu item, a page in Properties or a small mark on icons.'
        why  = 'Archive tools, editors and cloud storage do this. Add-ons that are libraries run inside File Explorer, so a bad one can slow it down, crash it or see the files you open.'
        undo = 'Turn it off in the settings of the program it belongs to, or uninstall that program.' }
    file      = @{ level = 'notice'; label = 'File that runs by itself'; attack = 'T1554'
        what = 'The file kept its name and place, but its contents are different now.'
        why  = 'Updates do this all the time. Malware can do it too, because nothing new appears in any startup list.'
        undo = 'If you did not expect an update, scan the file with your antivirus. Reinstalling its program from the official site restores the original.' }
    wmi       = @{ level = 'high'; label = 'Hidden event trigger (WMI)'; attack = 'T1546.003'
        what = 'An instruction stored inside Windows that runs when a chosen event happens.'
        why  = 'It appears in none of the usual startup lists, so attackers like it. Ordinary apps rarely need one.'
        undo = 'Find out which program made it before removing it. Autoruns from Microsoft shows it on its WMI tab.' }
    hijack    = @{ level = 'high'; label = 'Windows start-up setting'; attack = 'T1547.004'
        what = 'A setting that makes Windows load or start something in place of, or together with, its own parts.'
        why  = 'Few normal programs touch these settings, and a bad value can stop Windows from starting properly.'
        undo = 'Search for the exact setting name first. If you did not expect it, ask someone experienced before editing it.' }
    defender  = @{ level = 'high'; label = 'Antivirus exception'; attack = 'T1562.001'
        what = 'Microsoft Defender protects this PC less than before: it skips this item, or a protection is off.'
        why  = 'Anything Defender skips can run unchecked. An installer should not need this.'
        undo = 'Open Windows Security, Virus & threat protection, Manage settings. Exceptions are under Exclusions.' }
    cert      = @{ level = 'high'; label = 'Trusted root certificate'; attack = 'T1553.004'
        what = 'Your PC now trusts everything this certificate signs, which can include websites and programs.'
        why  = 'Its owner could imitate secure websites to you. Some antivirus, work and developer tools add one. Windows also adds well-known ones by itself.'
        undo = 'Search for the certificate name. To remove it, open "Manage computer certificates" (or "Manage user certificates"), Trusted Root Certification Authorities.' }
    hosts     = @{ level = 'high'; label = 'Website redirect (hosts file)'; attack = ''
        what = 'Your PC now uses this fixed address for the site instead of looking it up.'
        why  = 'It can block a site or silently send you to a fake one. Developers and ad blockers use it on purpose.'
        undo = 'Open C:\Windows\System32\drivers\etc\hosts in Notepad as administrator and delete the line.' }
    proxy     = @{ level = 'high'; label = 'Proxy setting'; attack = 'T1090'
        what = 'Your web traffic can now go through another program or computer first.'
        why  = 'Whoever runs the proxy can see which sites you visit, and may change what you receive.'
        undo = 'Open Settings, Network & internet, Proxy, and turn it off.' }
    dns       = @{ level = 'high'; label = 'DNS server'; attack = ''
        what = 'A different server now tells your PC where websites are.'
        why  = 'It sees the site names you look up, and could send you to the wrong place. VPNs and privacy tools change this on purpose.'
        undo = 'Open Settings, Network & internet, your connection, and set DNS to Automatic.' }
    extension = @{ level = 'notice'; label = 'Browser extension'; attack = 'T1176'
        what = 'An add-on inside your web browser.'
        why  = 'Depending on its permissions, it may read and change the pages you visit.'
        undo = 'Open the extensions page of your browser and remove it.' }
    firewall  = @{ level = 'notice'; label = 'Firewall opening'; attack = 'T1562.004'
        what = 'Other devices on the network may now connect to this program.'
        why  = 'Games, file sharing and servers need this. Most other apps do not.'
        undo = 'Open Windows Defender Firewall with Advanced Security, Inbound Rules, and disable the rule.' }
    path      = @{ level = 'info'; label = 'Command search folder (PATH)'; attack = 'T1574.007'
        what = 'Windows now also looks in this folder when a command is typed or a program starts another one.'
        why  = 'Developer tools add these. It is mainly a risk if other people can write to the folder.'
        undo = 'Search Start for "environment variables" and edit Path.' }
    program   = @{ level = 'info'; label = 'Installed program'; attack = ''
        what = 'It appears in the list of installed apps.'
        why  = 'This is normal. Check that you recognise every new name, because some installers add extra software.'
        undo = 'Open Settings, Apps, and uninstall it.' }
    app       = @{ level = 'info'; label = 'App package'; attack = ''
        what = 'An app from the Microsoft Store, or one that was installed the same way.'
        why  = 'Many of these run with limited access to your PC. Some have full access, like ordinary programs.'
        undo = 'Open Settings, Apps, and uninstall it.' }
}
$LevelNames = [ordered]@{ high = 'Look closely'; notice = 'Worth knowing'; info = 'Usually harmless' }

# ---------------------------------------------------------------- Reading Windows

$script:Skipped = @{}
function Add-Skipped([string]$area) { $script:Skipped[$area] = 1 + [int]$script:Skipped[$area] }

function New-Entry([string]$area, [string]$id, [string]$label, $detail) {
    [pscustomobject]@{ area = $area; id = $id; name = $label; detail = [pscustomobject]$detail }
}

# Opens a key in the real (64-bit) registry, read-only. Returns $null if it doesn't exist.
function Open-Key([string]$path) {
    $hive, $rest = $path -split '\\', 2
    $base = [Microsoft.Win32.RegistryKey]::OpenBaseKey($(if ($hive -eq 'HKLM') { 'LocalMachine' } else { 'CurrentUser' }), 'Registry64')
    $base.OpenSubKey($rest)
}
function Get-Value($key, [string]$valueName) {
    $value = $key.GetValue($valueName, $null, 'DoNotExpandEnvironmentNames')
    if ($null -eq $value) { '' } else { (@($value) -join '; ').Trim() }
}

# Every subkey that may be read. Protected ones are counted, so one of them can't hide the rest.
function Get-SubKeys($root, [string]$area) {
    foreach ($n in $root.GetSubKeyNames()) {
        try { $key = $root.OpenSubKey($n) } catch { Add-Skipped $area; continue }
        if ($key) { [pscustomobject]@{ name = $n; key = $key } }
    }
}

$RunKeys = foreach ($hive in 'HKLM', 'HKCU') {
    foreach ($middle in 'Software', 'Software\WOW6432Node') {
        foreach ($last in 'Run', 'RunOnce') { "$hive\$middle\Microsoft\Windows\CurrentVersion\$last" }
    }
}
function Read-Startup($keys = $RunKeys, $folders = @([Environment]::GetFolderPath('Startup'), [Environment]::GetFolderPath('CommonStartup'))) {
    foreach ($path in $keys) {
        $key = Open-Key $path
        if (-not $key) { continue }
        foreach ($n in $key.GetValueNames()) {
            New-Entry startup "$path\$n" $n @{ command = Get-Value $key $n; where = $path }
        }
    }
    $shell = New-Object -ComObject WScript.Shell
    foreach ($dir in $folders | Where-Object { $_ -and (Test-Path -LiteralPath $_) }) {
        foreach ($file in Get-ChildItem -LiteralPath $dir -File -Force | Where-Object Name -ne 'desktop.ini') {
            $target = "`"$($file.FullName)`""
            if ($file.Extension -eq '.lnk') {
                $link = $shell.CreateShortcut($file.FullName)
                if ($link.TargetPath) { $target = "`"$($link.TargetPath)`" $($link.Arguments)".Trim() }
            }
            New-Entry startup $file.FullName $file.BaseName @{ command = $target; where = $dir }
        }
    }
}

function ConvertFrom-TaskXml([string]$path, [string]$xml) {
    $task = ([xml]$xml).DocumentElement
    $text = { param($query) @($task.SelectNodes($query) | ForEach-Object InnerText) -join '; ' }
    $actions = foreach ($a in $task.SelectNodes("*[local-name()='Actions']/*")) {
        $part = { param($n) $x = $a.SelectSingleNode("*[local-name()='$n']"); if ($x) { $x.InnerText } else { '' } }
        switch ($a.LocalName) {
            'Exec' {
                $exe = (& $part 'Command').Trim('"')
                if ($exe -match '\s') { $exe = "`"$exe`"" }
                "$exe $(& $part 'Arguments')".Trim()
            }
            'ComHandler' { "component $(& $part 'ClassId')" }
            default { $a.LocalName }
        }
    }
    New-Entry task $path $path.TrimStart('\') @{
        command  = @($actions) -join '; '
        triggers = @($task.SelectNodes("*[local-name()='Triggers']/*") | ForEach-Object { $_.LocalName -replace 'Trigger$', '' } | Sort-Object -Unique) -join ', '
        account  = & $text "*[local-name()='Principals']/*/*[local-name()='UserId' or local-name()='GroupId']"
        highest  = (& $text "*[local-name()='Principals']/*/*[local-name()='RunLevel']") -eq 'HighestAvailable'
        hidden   = (& $text "*[local-name()='Settings']/*[local-name()='Hidden']") -eq 'true'
        enabled  = (& $text "*[local-name()='Settings']/*[local-name()='Enabled']") -ne 'false'
    }
}
function Read-Task {
    $service = New-Object -ComObject Schedule.Service
    $service.Connect()
    $queue = New-Object System.Collections.Queue
    $queue.Enqueue($service.GetFolder('\'))
    while ($queue.Count) {
        $dir = $queue.Dequeue()
        try {
            foreach ($sub in $dir.GetFolders(0)) { $queue.Enqueue($sub) }
            foreach ($task in $dir.GetTasks(1)) { ConvertFrom-TaskXml $task.Path $task.Xml }
        } catch { Add-Skipped task }
    }
}

$StartTypes = @{ 0 = 'boot'; 1 = 'system'; 2 = 'automatic'; 3 = 'on demand'; 4 = 'disabled' }
function Read-Service {
    $root = Open-Key 'HKLM\SYSTEM\CurrentControlSet\Services'
    foreach ($n in $root.GetSubKeyNames()) {
        try {
            $key = $root.OpenSubKey($n)
            $type = $key.GetValue('Type')
            # 0x80 marks per-user copies whose names change at every sign-in.
            if ($null -eq $type -or ($type -band 0x80)) { continue }
            $isDriver = [bool]($type -band 0x0B)
            $label = Get-Value $key 'DisplayName'
            if (-not $label -or $label.StartsWith('@')) { $label = $n }
            $detail = @{ command = Get-Value $key 'ImagePath'; start = [string]$StartTypes[[int]$key.GetValue('Start', 3)] }
            if (-not $isDriver) {
                $detail.account = Get-Value $key 'ObjectName'
                # Windows shows a few of these only to administrators. The service itself is still listed.
                try {
                    $parameters = $key.OpenSubKey('Parameters')
                    if ($parameters) { $detail.library = Get-Value $parameters 'ServiceDll' }
                } catch { Add-Skipped service }
            }
            New-Entry $(if ($isDriver) { 'driver' } else { 'service' }) $n $label $detail
        } catch { Add-Skipped service }
    }
}

function Read-Wmi {
    foreach ($c in Get-CimInstance -Namespace root/subscription -ClassName __EventConsumer) {
        $kind = $c.CimClass.CimClassName
        $detail = @{ kind = $kind }
        foreach ($p in 'CommandLineTemplate', 'ExecutablePath', 'ScriptText', 'ScriptFileName') {
            $property = $c.CimInstanceProperties[$p]
            if ($property -and $property.Value) { $detail[$(if ($p -eq 'CommandLineTemplate') { 'command' } else { $p })] = [string]$property.Value }
        }
        New-Entry wmi "$kind\$($c.Name)" $c.Name $detail
    }
    foreach ($f in Get-CimInstance -Namespace root/subscription -ClassName __EventFilter) {
        New-Entry wmi "filter\$($f.Name)" "$($f.Name) (event)" @{ query = $f.Query }
    }
}

function Read-Hijack {
    $winlogon = 'SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon'
    $windows = 'Microsoft\Windows NT\CurrentVersion\Windows'
    $control = 'HKLM\SYSTEM\CurrentControlSet\Control'
    $settings = @(
        @("HKLM\$winlogon", 'Shell'), @("HKLM\$winlogon", 'Userinit'), @("HKCU\$winlogon", 'Shell'),
        @("HKLM\SOFTWARE\$windows", 'AppInit_DLLs'), @("HKLM\SOFTWARE\WOW6432Node\$windows", 'AppInit_DLLs'),
        @("$control\Lsa", 'Security Packages'), @("$control\Lsa", 'Notification Packages'),
        @("$control\Session Manager", 'BootExecute')
    )
    foreach ($s in $settings) {
        $key = Open-Key $s[0]
        if (-not $key) { continue }
        $value = Get-Value $key $s[1]
        if ($value) { New-Entry hijack "$($s[0])\$($s[1])" $s[1] @{ value = $value; where = $s[0] } }
    }
    foreach ($view in 'SOFTWARE', 'SOFTWARE\WOW6432Node') {
        $path = "HKLM\$view\Microsoft\Windows NT\CurrentVersion\Image File Execution Options"
        $root = Open-Key $path
        if (-not $root) { continue }
        foreach ($sub in Get-SubKeys $root hijack) {
            $n = $sub.name
            $value = Get-Value $sub.key 'Debugger'
            if ($value) { New-Entry hijack "$path\$n" "$n is replaced by another program" @{ command = $value; where = $path } }
        }
    }
}

function Read-Defender {
    $p = Get-MpPreference
    foreach ($kind in 'Path', 'Extension', 'Process', 'IpAddress') {
        foreach ($value in @($p."Exclusion$kind") | Where-Object { $_ }) {
            # Without administrator rights Defender answers "N/A: Must be an administrator".
            if ($value -like 'N/A*') { throw $NeedsAdmin }
            New-Entry defender "$kind\$value" $value @{ kind = $kind.ToLower() }
        }
    }
    if ($p.DisableRealtimeMonitoring) { New-Entry defender 'realtime' 'Real-time protection is turned off' @{ kind = 'setting' } }
}

function Read-Cert {
    foreach ($place in 'LocalMachine', 'CurrentUser') {
        foreach ($c in Get-ChildItem "Cert:\$place\Root") {
            $label = $c.GetNameInfo('SimpleName', $false)
            if (-not $label) { $label = $c.Subject }
            New-Entry cert "$place\$($c.Thumbprint)" $label @{ subject = $c.Subject; expires = $c.NotAfter.ToString('yyyy-MM-dd'); store = $place; thumbprint = $c.Thumbprint }
        }
    }
}

function Read-Hosts([string]$file = "$env:SystemRoot\System32\drivers\etc\hosts") {
    if (-not (Test-Path -LiteralPath $file)) { return }
    foreach ($line in [IO.File]::ReadAllLines($file)) {
        $parts = @(($line -replace '#.*', '').Trim() -split '\s+' | Where-Object { $_ })
        for ($i = 1; $i -lt $parts.Count; $i++) {
            New-Entry hosts "$($parts[$i].ToLower()) $($parts[0])" $parts[$i].ToLower() @{ address = $parts[0] }
        }
    }
}

function Read-Proxy {
    $key = Open-Key 'HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
    if (-not $key) { return }
    if ($key.GetValue('ProxyEnable') -eq 1) { New-Entry proxy 'server' 'Proxy server' @{ value = Get-Value $key 'ProxyServer' } }
    $url = Get-Value $key 'AutoConfigURL'
    if ($url) { New-Entry proxy 'script' 'Proxy setup script' @{ value = $url } }
}

function Read-Dns {
    foreach ($family in 'Tcpip', 'Tcpip6') {
        $root = Open-Key "HKLM\SYSTEM\CurrentControlSet\Services\$family\Parameters\Interfaces"
        if (-not $root) { continue }
        foreach ($sub in Get-SubKeys $root dns) {
            $n = $sub.name
            $value = Get-Value $sub.key 'NameServer'
            if ($value) { New-Entry dns "$family\$n" "DNS server $value" @{ servers = $value; connection = $n } }
        }
    }
}

function Read-Extension([string]$local = $env:LOCALAPPDATA, [string]$roaming = $env:APPDATA) {
    $browsers = @{ Chrome = 'Google\Chrome'; Edge = 'Microsoft\Edge'; Brave = 'BraveSoftware\Brave-Browser' }
    foreach ($browser in $browsers.Keys) {
        foreach ($dir in Get-ChildItem -Path "$local\$($browsers[$browser])\User Data\*\Extensions\*" -Directory -ErrorAction SilentlyContinue) {
            $manifestFile = Get-ChildItem -Path "$($dir.FullName)\*\manifest.json" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
            if (-not $manifestFile) { continue }
            $label = $dir.Name; $permissions = ''
            try {
                $manifest = [IO.File]::ReadAllText($manifestFile.FullName) | ConvertFrom-Json
                if ($manifest.name -notlike '__MSG_*') { $label = $manifest.name }
                $permissions = @(foreach ($p in 'permissions', 'host_permissions') {
                    if ($manifest.PSObject.Properties[$p]) { $manifest.$p | Where-Object { $_ -is [string] } }
                }) -join ', '
            } catch { Add-Skipped extension }
            $browserProfile = $dir.Parent.Parent.Name
            New-Entry extension "$browser\$browserProfile\$($dir.Name)" $label @{ browser = $browser; profile = $browserProfile; id = $dir.Name; permissions = $permissions }
        }
    }
    foreach ($file in Get-ChildItem -Path "$roaming\Mozilla\Firefox\Profiles\*\extensions.json" -ErrorAction SilentlyContinue) {
        try {
            $data = [IO.File]::ReadAllText($file.FullName) | ConvertFrom-Json
            foreach ($a in $data.addons | Where-Object { $_.type -eq 'extension' -and $_.location -eq 'app-profile' }) {
                New-Entry extension "Firefox\$($file.Directory.Name)\$($a.id)" $a.defaultLocale.name @{ browser = 'Firefox'; profile = $file.Directory.Name; id = $a.id }
            }
        } catch { Add-Skipped extension }
    }
    foreach ($hive in 'HKLM', 'HKCU') {
        foreach ($policy in 'Google\Chrome', 'Microsoft\Edge', 'BraveSoftware\Brave') {
            $key = Open-Key "$hive\SOFTWARE\Policies\$policy\ExtensionInstallForcelist"
            if (-not $key) { continue }
            foreach ($n in $key.GetValueNames()) {
                $value = Get-Value $key $n
                New-Entry extension "forced\$hive\$policy\$value" ($value -split ';')[0] @{ browser = $policy; forced = $true; source = $value }
            }
        }
    }
}

# Finds the library behind a component id such as {23170F69-40C1-278A-1000-000100020000}.
function Get-ComponentFile([string]$clsid) {
    foreach ($root in 'HKCU\Software\Classes', 'HKLM\Software\Classes', 'HKLM\Software\Classes\WOW6432Node') {
        foreach ($kind in 'InprocServer32', 'LocalServer32') {
            $key = Open-Key "$root\CLSID\$clsid\$kind"
            if (-not $key) { continue }
            # .NET add-ons name a Windows loader here and keep their own file in CodeBase.
            $own = Get-Value $key 'CodeBase'
            if ($own) { try { return ([Uri]$own).LocalPath } catch { return $own } }
            $file = Get-Value $key ''
            if ($file) { return $file }
        }
    }
    ''
}

function Read-Explorer($roots = @('HKLM\Software\Classes', 'HKCU\Software\Classes'), $overlays = 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\ShellIconOverlayIdentifiers') {
    $isId = '^\{[0-9A-Fa-f-]{36}\}$'
    $found = [ordered]@{}
    # One add-on is often registered for files, folders and drives. It is listed once, with all its places.
    $add = {
        param($id, $label, $place, $detail)
        if (-not $found.Contains($id)) { $found[$id] = @{ label = $label; places = @(); detail = $detail } }
        if ($found[$id].places -notcontains $place) { $found[$id].places += $place }
    }
    $addComponent = {
        param($hive, $name, $value, $place)
        $clsid = $(if ($value -match $isId) { $value } elseif ($name -match $isId) { $name } else { return })
        $label = $name.Trim()
        if ($label -match $isId) {
            $label = $(if ($value -and $value -notmatch $isId) { $value } else { '' })
            if (-not $label) { $key = Open-Key "$hive\Software\Classes\CLSID\$clsid"; if ($key) { $label = Get-Value $key '' } }
            if (-not $label) { $label = $clsid }
        }
        & $add "$hive\$($clsid.ToLower())" $label $place @{ library = Get-ComponentFile $clsid; component = $clsid }
    }
    foreach ($root in $roots) {
        $hive = $root.Substring(0, 4)
        foreach ($class in '*', 'AllFilesystemObjects', 'Directory', 'Directory\Background', 'Folder', 'Drive', 'DesktopBackground') {
            $on = @{ '*' = 'files'; AllFilesystemObjects = 'files and folders'; 'Directory\Background' = 'folder background'; DesktopBackground = 'desktop' }[$class]
            if (-not $on) { $on = $class.ToLower() }
            foreach ($kind in 'ContextMenuHandlers', 'PropertySheetHandlers', 'DragDropHandlers', 'CopyHookHandlers') {
                $key = Open-Key "$root\$class\shellex\$kind"
                if ($key) { foreach ($sub in Get-SubKeys $key explorer) { & $addComponent $hive $sub.name (Get-Value $sub.key '') "$on ($(($kind -creplace 'Handlers$', '' -creplace '([a-z])([A-Z])', '$1 $2').ToLower()))" } }
            }
            $key = Open-Key "$root\$class\shell"
            if (-not $key) { continue }
            foreach ($sub in Get-SubKeys $key explorer) {
                $label = $sub.name
                foreach ($n in 'MUIVerb', '') { $text = (Get-Value $sub.key $n) -replace '&', ''; if ($text -and $text[0] -ne '@') { $label = $text; break } }
                $commandKey = $sub.key.OpenSubKey('command')
                $command = $(if ($commandKey) { Get-Value $commandKey '' } else { '' })
                $handler = Get-Value $sub.key 'ExplorerCommandHandler'
                if ($command) { & $add "$hive\menu\$($sub.name)\$((Get-ProgramPath $command).ToLower())" $label "$on (menu)" @{ command = $command } }
                elseif ($handler) { & $addComponent $hive $label $handler "$on (menu)" }
            }
        }
    }
    $key = Open-Key $overlays
    if ($key) { foreach ($sub in Get-SubKeys $key explorer) { & $addComponent $overlays.Substring(0, 4) $sub.name (Get-Value $sub.key '') 'icon marks' } }
    foreach ($id in $found.Keys) {
        $f = $found[$id]
        $f.detail.where = ($f.places | Sort-Object) -join ', '
        New-Entry explorer $id $f.label $f.detail
    }
}

function ConvertFrom-FirewallRule([string]$id, [string]$text) {
    $f = @{}
    foreach ($part in $text -split '\|') {
        if ($part -match '^(\w+)=(.*)$' -and -not $f.ContainsKey($Matches[1])) { $f[$Matches[1]] = $Matches[2] }
    }
    if ($f['Action'] -ne 'Allow' -or $f['Active'] -ne 'TRUE' -or $f['Dir'] -ne 'In') { return }
    $label = if ($f['Name'] -and -not $f['Name'].StartsWith('@')) { $f['Name'] } else { $id }
    New-Entry firewall $id $label @{
        command = [string]$f['App']
        ports   = $(if ($f['LPort']) { $f['LPort'] } else { 'any' })
        from    = $(if ($f['RA4']) { $f['RA4'] } else { 'anywhere' })
    }
}
function Read-Firewall {
    $key = Open-Key 'HKLM\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules'
    foreach ($n in $key.GetValueNames()) { ConvertFrom-FirewallRule $n (Get-Value $key $n) }
}

function Read-Path {
    foreach ($place in @('HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment', 'everyone'), @('HKCU\Environment', 'you')) {
        $key = Open-Key $place[0]
        if (-not $key) { continue }
        foreach ($entry in (Get-Value $key 'Path') -split ';' | Where-Object { $_.Trim() }) {
            New-Entry path "$($place[1])\$($entry.ToLower())" $entry @{ for = $place[1] }
        }
    }
}

function Read-Program {
    foreach ($start in 'HKLM\SOFTWARE', 'HKLM\SOFTWARE\WOW6432Node', 'HKCU\SOFTWARE') {
        $path = "$start\Microsoft\Windows\CurrentVersion\Uninstall"
        $root = Open-Key $path
        if (-not $root) { continue }
        foreach ($sub in Get-SubKeys $root program) {
            $n = $sub.name
            $key = $sub.key
            $label = Get-Value $key 'DisplayName'
            if (-not $label -or $key.GetValue('SystemComponent') -eq 1) { continue }
            $entry = New-Entry program "$path\$n" $label @{ version = Get-Value $key 'DisplayVersion'; publisher = Get-Value $key 'Publisher' }
            # Kept outside "detail", so that older snapshots still compare cleanly.
            $entry | Add-Member folder (Get-Value $key 'InstallLocation').Trim('"') -PassThru
        }
    }
}

# Every existing file named in a command: the program itself, and any script or library handed to it.
# Apps from the Store and other app packages. Start-up entries and menu items are declared in the package's own manifest.
# The version is part of the folder name and changes often, so neither belongs in the details that are compared.
$AppModel = 'HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel'
# A program can bring a small package for its Windows 11 menu items. Windows then keeps the package's own files in the
# WindowsApps folder, while the registry names the program's folder.
function Find-PackageFile([string]$dir, [string]$package, [string]$file, [string]$store = "$env:ProgramFiles\WindowsApps") {
    foreach ($path in "$dir\$file", "$store\$package\$file") { if ([IO.File]::Exists($path)) { return $path } }
}
function Get-PackageSigner([string]$file) {
    if (-not $file) { return }
    if (-not ('Security.Cryptography.Pkcs.SignedCms' -as [type])) { Add-Type -AssemblyName $(if ($PSVersionTable.PSVersion.Major -ge 6) { 'System.Security.Cryptography.Pkcs' } else { 'System.Security' }) }
    try {
        # Four bytes, "PKCX", come before the actual signature.
        $bytes = [IO.File]::ReadAllBytes($file); $cms = New-Object Security.Cryptography.Pkcs.SignedCms
        $cms.Decode([byte[]]$bytes[4..($bytes.Length - 1)]); $cms.SignerInfos[0].Certificate
    } catch { }
}
function ConvertFrom-AppManifest([string]$family, [string]$title, [string]$source, [string]$signer, [xml]$xml, $states) {
    $one = { param($query) $n = $xml.SelectSingleNode($query); if ($n) { $n.InnerText.Trim() } else { '' } }
    foreach ($kind in 'Framework', 'ResourcePackage') { if ((& $one "/*/*[local-name()='Properties']/*[local-name()='$kind']") -eq 'true') { return } }
    # Names such as "ms-resource:AppName" are translated by Windows. The package name is a good stand-in.
    $readable = { param($text) $text -and $text -notlike 'ms-resource:*' -and $text -notlike '@{*' }
    if (-not (& $readable $title)) { $title = & $one "/*/*[local-name()='Properties']/*[local-name()='DisplayName']" }
    if (-not (& $readable $title)) { $title = $family -replace '_[^_]*$', '' }
    $maker = $signer
    if (-not $maker) { $maker = & $one "/*/*[local-name()='Properties']/*[local-name()='PublisherDisplayName']" }
    if (-not (& $readable $maker)) { $maker = '' }
    $full = [bool]$xml.SelectSingleNode("//*[local-name()='Capability' and @Name='runFullTrust']")
    New-Entry app "app\$family" $title @{ package = $family; maker = $maker; source = $source; access = $(if ($full) { 'full, like an ordinary program' } else { 'limited' }) }
    foreach ($t in $xml.SelectNodes("//*[local-name()='Extension' and @Category='windows.startupTask']/*[local-name()='StartupTask']")) {
        $id = $t.GetAttribute('TaskId')
        # 2 and 4 mean on. Without a recorded choice, the app's own default counts.
        $on = $(if ($states.ContainsKey($id)) { 2, 4 -contains $states[$id] } else { $t.GetAttribute('Enabled') -eq 'true' })
        if (-not $on) { continue }
        $label = $t.GetAttribute('DisplayName')
        New-Entry startup "app\$family\$id" $(if (& $readable $label) { $label } else { $title }) @{ package = $family; maker = $maker }
    }
    $menus = [ordered]@{}
    foreach ($v in $xml.SelectNodes("//*[local-name()='Extension' and @Category='windows.fileExplorerContextMenus']//*[local-name()='Verb']")) {
        $id = $v.GetAttribute('Clsid').Trim('{}').ToLower(); $type = $v.ParentNode.GetAttribute('Type')
        $place = $(switch ($type) { '*' { 'files' } 'Directory' { 'directory' } 'Directory\Background' { 'folder background' } 'Drive' { 'drive' } default { "$type files" } })
        if (-not $menus.Contains($id)) { $menus[$id] = @() }
        if ($menus[$id] -notcontains $place) { $menus[$id] += $place }
    }
    foreach ($id in @($menus.Keys)) {
        $types = @($menus[$id] | Where-Object { $_ -like '.*' })
        if ($types.Count -gt 3) { $menus[$id] = @($menus[$id] | Where-Object { $_ -notlike '.*' }) + 'some file types' }
        New-Entry explorer "app\$family\$id" $title @{ package = $family; maker = $maker; component = "{$id}"; where = "$(($menus[$id] | Sort-Object) -join ', ') (menu)" }
    }
}
function Read-App([string]$model = $AppModel) {
    $root = Open-Key "$model\Repository\Packages"
    if (-not $root) { return }
    $newest = @{}
    foreach ($sub in Get-SubKeys $root app) {
        $parts = $sub.name -split '_'; $dir = Get-Value $sub.key 'PackageRootFolder'
        # Windows keeps some records of packages that are gone.
        if ($parts.Count -ne 5 -or $dir -notmatch '^[A-Za-z]:\\' -or -not [IO.Directory]::Exists($dir)) { continue }
        $version = $parts[1] -as [version]; $family = "$($parts[0])_$($parts[4])"
        if ($newest[$family] -and $newest[$family].version -ge $version) { continue }
        $title = Get-Value $sub.key 'DisplayName'
        # Some parts of Windows have only a number as their name, but a readable folder.
        if ($parts[0] -match '^[0-9A-Fa-f]{8}-' -and $title -match '^@|^$') { $title = (Split-Path $dir -Leaf) -replace '_[^_]*$', '' }
        $newest[$family] = @{ version = $version; dir = $dir; package = $sub.name; title = $title }
    }
    foreach ($family in $newest.Keys | Sort-Object) {
        $p = $newest[$family]; $states = @{}
        $key = Open-Key "$model\SystemAppData\$family"
        if ($key) { foreach ($sub in Get-SubKeys $key app) { $state = $sub.key.GetValue('State'); if ($state -is [int]) { $states[$sub.name] = $state } } }
        $signer = ''
        if ($p.dir.StartsWith("$env:SystemRoot\", [StringComparison]::OrdinalIgnoreCase)) { $source = 'Windows itself' }
        else {
            $c = Get-PackageSigner (Find-PackageFile $p.dir $p.package 'AppxSignature.p7x')
            if (-not $c) { $source = 'no signature found' }
            elseif ($c.GetNameInfo('SimpleName', $true) -match '^Microsoft Marketplace ') { $source = 'Microsoft Store' }
            else { $source = "signed by its maker, not from the Store"; $signer = $c.GetNameInfo('SimpleName', $false) }
        }
        $file = Find-PackageFile $p.dir $p.package 'AppxManifest.xml'
        try { $xml = $(if ($file) { [IO.File]::ReadAllText($file) } else { '<Package/>' }); ConvertFrom-AppManifest $family $p.title $source $signer $xml $states }
        catch { Add-Skipped app }
    }
}

function Get-FilesOf($item) {
    $d = Get-Fields $item.detail
    foreach ($text in $d['command'], $d['library'] | Where-Object { $_ -and $_ -notlike 'component *' }) {
        Get-ProgramPath $text
        $full = [Environment]::ExpandEnvironmentVariables($text)
        foreach ($m in [regex]::Matches($full, '(?i)[A-Z]:\\[^"<>|:*?]+?\.(exe|dll|ps1|bat|cmd|vbs|js|hta)(?![\w.])')) { $m.Value }
    }
}

function Get-Fingerprint([string]$path) {
    $stream = [IO.File]::Open($path, 'Open', 'Read', 'ReadWrite, Delete')
    $sha = [Security.Cryptography.SHA256]::Create()
    try {
        if ($Deep) { $kind = 'full'; $hash = $sha.ComputeHash($stream) }
        else {
            # Programs keep their build details at the start and their signature at the end.
            $kind = 'quick'; $part = 64KB
            $buffer = New-Object byte[] (2 * $part)
            $size = $stream.Read($buffer, 0, $part)
            if ($stream.Length -gt $part) {
                [void]$stream.Seek([Math]::Max($part, $stream.Length - $part), 'Begin')
                $size += $stream.Read($buffer, $size, $part)
            }
            $hash = $sha.ComputeHash($buffer, 0, $size)
        }
        "${kind}:" + [BitConverter]::ToString($hash).Replace('-', '').ToLower()
    } finally { $stream.Dispose(); $sha.Dispose() }
}

function Read-File($items) {
    $uses = [ordered]@{}
    foreach ($item in $items | Where-Object { $RunsCode -contains $_.area }) {
        foreach ($path in Get-FilesOf $item | Select-Object -Unique) {
            if ($path -notmatch '^[A-Za-z]:\\' -or -not [IO.File]::Exists($path)) { continue }
            $id = [IO.Path]::GetFullPath($path).ToLower()
            if (-not $uses.Contains($id)) { $uses[$id] = New-Object System.Collections.ArrayList }
            [void]$uses[$id].Add("$($item.name) ($($Areas[$item.area].label.ToLower()))")
        }
    }
    foreach ($id in $uses.Keys) {
        try {
            $info = New-Object IO.FileInfo $id
            $maker = ''
            try { $maker = (New-Object Security.Cryptography.X509Certificates.X509Certificate2 ([Security.Cryptography.X509Certificates.X509Certificate]::CreateFromSignedFile($id))).GetNameInfo('SimpleName', $false) } catch { $maker = '' }
            $entry = New-Entry file $id $info.Name @{
                command     = $id
                size        = $info.Length
                modified    = $info.LastWriteTimeUtc.ToString('yyyy-MM-dd HH:mm:ss.fffffff')
                version     = ([string][System.Diagnostics.FileVersionInfo]::GetVersionInfo($id).FileVersion).Trim()
                maker       = $maker
                fingerprint = Get-Fingerprint $id
            }
            $names = @($uses[$id] | Select-Object -First 5)
            if ($uses[$id].Count -gt 5) { $names += "and $($uses[$id].Count - 5) more" }
            $entry | Add-Member uses $names -PassThru
        } catch { Add-Skipped file }
    }
}

$Readers = [ordered]@{
    startup = 'Read-Startup'; task = 'Read-Task'; service = 'Read-Service'; wmi = 'Read-Wmi'; hijack = 'Read-Hijack'
    defender = 'Read-Defender'; cert = 'Read-Cert'; hosts = 'Read-Hosts'; proxy = 'Read-Proxy'; dns = 'Read-Dns'
    extension = 'Read-Extension'; explorer = 'Read-Explorer'; firewall = 'Read-Firewall'; path = 'Read-Path'; program = 'Read-Program'; app = 'Read-App'
}

# The window sets this to a shared table so it can show what is being read.
$script:Progress = $null
function Set-Progress([string]$area) {
    if ($script:Progress) { $script:Progress.text = $Areas[$area].label; $script:Progress.done++; $script:Progress.total = $Readers.Count + 1 }
}

function New-Snapshot {
    if ($script:Progress) { $script:Progress.done = 0 }
    $items = New-Object System.Collections.ArrayList
    $unread = [ordered]@{}
    $script:Skipped = @{}
    foreach ($area in $Readers.Keys) {
        Set-Progress $area
        # An area counts only if all of it could be read, so a failure never looks like a removal.
        try { $found = @(& $Readers[$area]); $items.AddRange($found) } catch { $unread[$area] = $_.Exception.GetBaseException().Message }
    }
    Set-Progress file
    try { $found = @(Read-File $items.ToArray()); $items.AddRange($found) } catch { $unread['file'] = $_.Exception.GetBaseException().Message }
    $identity = [Security.Principal.WindowsIdentity]::GetCurrent()
    [pscustomobject]@{
        format  = 'residue-snapshot-1'
        taken   = (Get-Date).ToString("yyyy-MM-dd' at 'HH:mm:ss")
        admin   = ([Security.Principal.WindowsPrincipal]$identity).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
        areas   = @($Readers.Keys) + 'driver', 'file'
        unread  = [pscustomobject]$unread
        skipped = [pscustomobject]$script:Skipped
        items   = $items.ToArray()
    }
}

function Save-Text([string]$path, [string]$text) {
    $path = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($path)
    [void][IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path))
    [IO.File]::WriteAllText($path, $text, (New-Object Text.UTF8Encoding $false))
}
function Import-Snapshot([string]$path) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { throw "There is no snapshot at $path" }
    try { $snapshot = [IO.File]::ReadAllText((Resolve-Path -LiteralPath $path).ProviderPath) | ConvertFrom-Json } catch { $snapshot = $null }
    if (-not $snapshot -or -not $snapshot.PSObject.Properties['format'] -or $snapshot.format -ne 'residue-snapshot-1') {
        throw "$path is not a Residue snapshot"
    }
    $snapshot
}

# ---------------------------------------------------------------- Comparing

function Get-Fields($detail) {
    $h = [ordered]@{}
    foreach ($p in @($detail.PSObject.Properties) | Sort-Object Name) { $h[$p.Name] = [string]$p.Value }
    $h
}

# Did the contents change? Fingerprints of different kinds can't be compared, so size and date decide then.
function Test-Replaced($old, $new) {
    $a = Get-Fields $old.detail; $b = Get-Fields $new.detail
    $kindA = ($a['fingerprint'] -split ':')[0]; $kindB = ($b['fingerprint'] -split ':')[0]
    if ($kindA -eq 'full' -and $kindB -eq 'full') { return $a['fingerprint'] -ne $b['fingerprint'] }
    if ($kindA -eq $kindB -and $a['fingerprint'] -ne $b['fingerprint']) { return $true }
    $a['size'] -ne $b['size'] -or $a['modified'] -ne $b['modified']
}

# Areas a snapshot says nothing about, with the reason. Version 0.4 and older could not read File Explorer add-ons.
function Get-NotRead($snapshot) {
    foreach ($p in $snapshot.unread.PSObject.Properties) { [pscustomobject]@{ Name = $p.Name; Value = $p.Value } }
    $known = $(if ($snapshot.PSObject.Properties['areas']) { $snapshot.areas } else { @($Areas.Keys | Where-Object { 'explorer', 'app' -notcontains $_ }) })
    foreach ($area in $Areas.Keys) {
        if ($known -notcontains $area) { [pscustomobject]@{ Name = $area; Value = 'this snapshot was made by an older version of Residue' } }
    }
}

function Compare-Snapshot($before, $after) {
    $unread = @(foreach ($s in $before, $after) { Get-NotRead $s | ForEach-Object Name })
    # The driver list comes from the same place as the service list.
    if ($unread -contains 'service') { $unread += 'driver' }
    # Start-up entries and menu items of app packages are read together with the packages.
    $noApps = $unread -contains 'app'
    $index = {
        param($snapshot)
        $h = @{}
        foreach ($i in $snapshot.items) { if ($unread -notcontains $i.area -and -not ($noApps -and $i.id -like 'app\*')) { $h["$($i.area)|$($i.id)"] = $i } }
        $h
    }
    $old = & $index $before
    $new = & $index $after
    foreach ($k in @(@($old.Keys) + @($new.Keys) | Sort-Object -Unique)) {
        $a = $old[$k]; $b = $new[$k]
        # The entry that runs a file is reported by itself, so a file matters only when it was swapped.
        if ($k -like 'file|*' -and -not ($a -and $b -and (Test-Replaced $a $b))) { continue }
        if (-not $a) { [pscustomobject]@{ change = 'added'; item = $b; fields = @() } }
        elseif (-not $b) { [pscustomobject]@{ change = 'removed'; item = $a; fields = @() } }
        else {
            $x = Get-Fields $a.detail; $y = Get-Fields $b.detail
            $fields = @(foreach ($f in @(@($x.Keys) + @($y.Keys) | Sort-Object -Unique)) {
                if ([string]$x[$f] -cne [string]$y[$f]) { [pscustomobject]@{ field = $f; before = [string]$x[$f]; after = [string]$y[$f] } }
            })
            if ($fields.Count) { [pscustomobject]@{ change = 'changed'; item = $b; fields = $fields } }
        }
    }
}

# ---------------------------------------------------------------- Explaining

# Finds the program file in a command line such as: "C:\a b\c.exe" /x  or  \SystemRoot\System32\d.sys
function Get-ProgramPath([string]$command) {
    $c = [Environment]::ExpandEnvironmentVariables($command).Trim() -replace '^\\\?\?\\', ''
    $c = $c -replace '^\\?SystemRoot\\', "$env:SystemRoot\" -replace '^system32\\', "$env:SystemRoot\System32\"
    if ($c -match '^"([^"]+)"') { $c = $Matches[1] }
    elseif ($c -match '^(.+?\.(exe|sys|dll|bat|cmd|ps1|vbs|js|com|scr|lnk))(\s|,|;|$)') { $c = $Matches[1] }
    else { $c = ($c -split '\s')[0] }
    if ($c -and $c -notmatch '[\\/]') {
        $found = Get-Command $c -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { $c = $found.Source }
    }
    $c
}

# What runs for this entry: a service may keep its real code in a library.
function Get-CommandOf($item) {
    $d = Get-Fields $item.detail
    $command = [string]$(if ($d['library']) { $d['library'] } else { $d['command'] })
    if ($command -like 'component *') { '' } else { $command }
}

$script:Signers = @{}
$ReadSignature = {
    param([string]$path)
    $state = 'unknown'; $signer = ''
    if ($path -match '^[A-Za-z]:\\' -and (Test-Path -LiteralPath $path -PathType Leaf)) {
        try {
            $s = Get-AuthenticodeSignature -LiteralPath $path
            switch ([string]$s.Status) {
                'Valid' { $state = 'valid'; $signer = $s.SignerCertificate.GetNameInfo('SimpleName', $false) }
                'NotSigned' { $state = 'none' }
                'UnknownError' { $state = 'none' }
                default { $state = 'bad'; $signer = $_ }
            }
        } catch { $state = 'unknown' }
    }
    [pscustomobject]@{ state = $state; name = $signer }
}
function Get-Signer([string]$path) {
    if (-not $script:Signers.ContainsKey($path)) { $script:Signers[$path] = & $ReadSignature $path }
    $script:Signers[$path]
}

# Reads many signatures at once, a few at a time so that the PC stays usable. Anything missed here is read later.
function Read-Signers($paths) {
    $todo = @($paths | Where-Object { $_ -and -not $script:Signers.ContainsKey($_) } | Sort-Object -Unique)
    if (-not $todo.Count) { return }
    $pool = [RunspaceFactory]::CreateRunspacePool(1, [Math]::Max(1, [Math]::Min(4, [Environment]::ProcessorCount - 1))); $pool.Open()
    try {
        $jobs = @(foreach ($path in $todo) {
            $shell = [PowerShell]::Create(); $shell.RunspacePool = $pool
            [void]$shell.AddScript($ReadSignature.ToString()).AddArgument($path)
            @{ path = $path; shell = $shell; handle = $shell.BeginInvoke() }
        })
        $done = 0
        foreach ($job in $jobs) {
            try { $r = @($job.shell.EndInvoke($job.handle)); if ($r.Count) { $script:Signers[$job.path] = $r[0] } } catch { Write-Verbose "read later: $($job.path)" }
            $job.shell.Dispose()
            if ($script:Progress) { $script:Progress.text = 'who made each program'; $script:Progress.done = ++$done; $script:Progress.total = $todo.Count }
        }
    } finally { $pool.Dispose() }
}

# Windows programs whose job is to run something else.
$Runners = '^(powershell|pwsh|cmd|wscript|cscript|mshta|rundll32|regsvr32|bitsadmin|certutil)(\.exe)?$'
$RunsCode = 'startup', 'task', 'service', 'driver', 'wmi', 'hijack', 'explorer'

# Explanations for well-known names, from names.txt. Residue works without that file.
$NamesFile = Join-Path $PSScriptRoot 'names.txt'
$script:KnownNames = $null
function Get-KnownNames {
    if ($null -eq $script:KnownNames) {
        $script:KnownNames = @(if (Test-Path -LiteralPath $NamesFile) {
            foreach ($line in [IO.File]::ReadAllLines($NamesFile)) {
                $part = @($line -split '\|', 4 | ForEach-Object { $_.Trim() })
                if ($line -notmatch '^\s*(#|$)' -and $part.Count -eq 4) { [pscustomobject]@{ area = $part[0]; name = $part[1]; maker = $part[2]; text = $part[3] } }
            }
        })
    }
    $script:KnownNames
}

# Microsoft also signs drivers of other companies. That signature does not mean Microsoft made them.
function Test-Maker([string]$signer, [string]$maker) {
    $signer.StartsWith($maker, [StringComparison]::OrdinalIgnoreCase) -and ($maker -ne 'Microsoft' -or $signer -notlike '*Hardware Compatibility*')
}

# Looks up a name and says whether the signature fits it. Returns nothing if the name is unknown or cannot be checked.
function Find-KnownName($item, [string]$program) {
    $file = ($program -split '[\\/]')[-1]
    # A shared Windows program says nothing about the code it is told to run.
    if (-not $file -or $file -match $Runners -or $file -eq 'svchost.exe') { return }
    $name = $(if ('service', 'driver' -contains $item.area) { $item.id } else { $item.name })
    $known = $null
    foreach ($k in Get-KnownNames) { if ($k.area -eq $item.area -and $name -like $k.name) { $known = $k; break } }
    if (-not $known) { return }
    $signer = Get-Signer $program
    if ($signer.state -ne 'valid') { return }
    [pscustomobject]@{ text = $known.text; maker = $known.maker; signer = $signer.name; fits = Test-Maker $signer.name $known.maker }
}

# Reasons to look closer. These are clues, not proof.
# Hidden tasks and rundll32 are normal inside Windows. The name of a task proves nothing, so this checks the code it runs.
function Test-WindowsTask($item) {
    if ($item.area -ne 'task' -or $item.id -notlike '\Microsoft\Windows\*') { return $false }
    $command = [string](Get-Fields $item.detail)['command']
    if ($command -match '^component (\{[0-9A-Fa-f-]+\})$') {
        $code = Get-ComponentFile $Matches[1]
        # Some components have no file of their own, because a Windows service provides them.
        if (-not $code) { return -not (Open-Key "HKCU\Software\Classes\CLSID\$($Matches[1])") }
        $code = Get-ProgramPath $code
    }
    elseif ($command -match '^"?(%windir%|%SystemRoot%|[A-Z]:\\Windows)\\system32\\rundll32\.exe"?\s+(/d\s+)?(?<dll>[^\s,]+\.dll),\w+$') {
        $code = [Environment]::ExpandEnvironmentVariables($Matches['dll'])
        if ($code -notmatch '[\\/]') { $code = "$env:SystemRoot\System32\$code" }
    }
    else {
        $code = Get-ProgramPath $command
        if (($code -split '[\\/]')[-1] -match $Runners) { return $false }
        $rest = $command -replace '^("[^"]+"|\S+)', '' -replace '%(windir|SystemRoot)%', ''
        # A Windows program that is given a file or an address may be running somebody else's code.
        if ($rest -match '[\\%;]|//|\.[a-z]{2,4}(\s|"|$)') { return $false }
    }
    if ($code -notmatch '[\\/]') { $code = "$env:SystemRoot\System32\$code" }
    $signer = Get-Signer $code
    $signer.state -eq 'valid' -and $signer.name -match '^Microsoft (Windows( Publisher)?|Corporation)$'
}
# The two "open a window here" menu items that come with Windows.
$WindowsMenus = 'cmd.exe /s /k pushd "%V"', "powershell.exe -noexit -command Set-Location -literalPath '%V'"

function Get-Clues($item) {
    $d = Get-Fields $item.detail
    $command = Get-CommandOf $item
    $windowsOwn = (Test-WindowsTask $item) -or ($item.area -eq 'explorer' -and $WindowsMenus -contains $command)
    if ($RunsCode -contains $item.area -and $command) {
        $program = Get-ProgramPath $command
        $file = ($program -split '[\\/]')[-1]
        if ("$program $command" -match '\\(Temp|Tmp|Downloads)\\|[A-Z]:\\Users\\Public\\|[A-Z]:\\(PerfLogs|\$Recycle\.Bin)\\') {
            'It runs from a temporary or shared folder, where installed programs do not normally live.'
        }
        if ($file -match $Runners -and -not $windowsOwn) {
            "It uses $file, a Windows tool that can run other code. What matters is the rest of the command."
        }
        if ($command -match '\s[-/]e[a-z]*\s+[A-Za-z0-9+/=]{20,}') { 'Part of the command is encoded, which hides what it does.' }
        if ($command -match 'https?://') { 'The command contains a web address, so it may download something.' }
        if ($file -match '^(svchost|lsass|csrss|services|winlogon|explorer|smss|wininit)\.exe$' -and $program -match '^[A-Z]:\\' -and
            $program -notmatch ('^' + [regex]::Escape($env:SystemRoot) + '\\(System32\\|SysWOW64\\)?[^\\]+$')) {
            "It has the name of a Windows program ($file) but is not in the Windows folder."
        }
        $signer = Get-Signer $program
        if ($signer.state -eq 'none') { 'The file is not signed, so Windows cannot confirm who made it.' }
        if ($signer.state -eq 'bad') { "The file's signature is not valid ($($signer.name))." }
        $known = Find-KnownName $item $program
        # Other makers rename themselves now and then, so only Windows' own names are strict.
        if ($known -and -not $known.fits -and $known.maker -eq 'Microsoft') { "It uses the name of a part of Windows, but its file is signed by $($known.signer.TrimEnd('.')), not Microsoft." }
    }
    if ($item.area -eq 'app' -and $d['source'] -eq 'no signature found') { 'Residue found no signature in its folder, so it cannot confirm who made it.' }
    if ($item.area -eq 'task' -and $d['hidden'] -eq 'True' -and -not $windowsOwn) { 'The task is marked as hidden, so Task Scheduler does not show it by default.' }
    if ($item.area -eq 'defender' -and $item.name -match '^[A-Z]:\\?$|^[A-Z]:\\(Users|Windows|ProgramData)\\?$|\\(Temp|Downloads)\\?$|^\.?(exe|dll|ps1|bat|cmd|js|vbs)$') { 'This exception is very broad, so a lot could hide behind it.' }
    if ($d['forced'] -eq 'True') { 'It is installed by a policy, so the browser will not let you remove it. This is normal only on a work or school PC.' }
    if ($item.area -eq 'hosts' -and $item.name -match '(^|\.)(microsoft|windowsupdate|google|paypal|virustotal|malwarebytes|avast|kaspersky|bitdefender|eset|norton|mcafee)\.') {
        'It affects a security, update, payment or sign-in site.'
    }
}

# Tells a normal update from a swap that deserves attention.
function Get-FileClues($change) {
    $new = Get-Fields $change.item.detail
    $old = Get-Fields $change.item.detail
    foreach ($f in $change.fields) { $old[$f.field] = $f.before }
    $signer = Get-Signer $new['command']
    $maker = $(if ($signer.state -eq 'valid') { $signer.name } else { $new['maker'] })
    if ($signer.state -eq 'bad') { "The new file's signature is not valid ($($signer.name))." }
    elseif ($old['maker'] -and -not $maker) { "The old file was signed by $($old['maker'].TrimEnd('.')). The new one is not signed." }
    elseif ($old['maker'] -and $maker -ne $old['maker']) { "The signature changed from $($old['maker'].TrimEnd('.')) to $($maker.TrimEnd('.'))." }
    if ($signer.state -ne 'valid') {
        if ($new['version'] -and $new['version'] -eq $old['version']) { 'The contents changed but the version number did not, which is unusual for an update.' }
        if ($new['command'] -like "$env:SystemRoot\*" -and $signer.state -eq 'none') { 'It is in the Windows folder but is not signed.' }
    }
}

# ---------------------------------------------------------------- Linking changes to the installer
# Windows and other programs change things too. A link is a clue about where a change came from.
# "No link" never lowers a finding's level, because unwanted software can use any name it likes.

# Words too common to connect two things. Microsoft is here because its name is on half of Windows.
$CommonWords = @('the and for app apps new pro inc ltd llc gmbh corp corporation company limited software soft technologies
    technology win windows microsoft msi exe com net www setup install installer uninstall update updater updates upgrade service
    services helper launcher desktop client tool tools free edition version release stable latest user users program programs files
    file data local roaming appdata common system bin run current machine control set default online offline full bit driver
    drivers runtime package redistributable arm arm64' -split '\s+')

function Get-Words([string]$text) {
    @(($text -creplace '([a-z])([A-Z])', '$1 $2').ToLower() -split '[^\p{L}]+' | Where-Object { $_.Length -ge 3 -and $CommonWords -notcontains $_ } | Select-Object -Unique)
}

function Get-InstallerInfo([string]$path) {
    $version = [System.Diagnostics.FileVersionInfo]::GetVersionInfo($path)
    $signer = Get-Signer $path
    [pscustomobject]@{
        file    = [IO.Path]::GetFileName($path)
        product = ([string]$version.ProductName).Trim()
        company = ([string]$version.CompanyName).Trim()
        signer  = $(if ($signer.state -eq 'valid') { $signer.name } else { '' })
    }
}

# What is known about the installed program: its names, its maker and its folders.
function Get-Evidence($changes, $installer) {
    $names = @(); $folders = @(); $title = ''
    if ($installer) {
        $names += [IO.Path]::GetFileNameWithoutExtension($installer.file), $installer.product, $installer.company, $installer.signer
        $title = $(if ($installer.product) { $installer.product } else { $installer.file })
    }
    $programs = @($changes | Where-Object { $_.item.area -eq 'program' })
    $bare = { param($n) $n -replace '[\d.()]+', '' }
    $removed = @($programs | Where-Object change -eq 'removed' | ForEach-Object { & $bare $_.item.name })
    # A new entry that replaces an old one is an update, which often happens by itself.
    $added = @($programs | Where-Object { $_.change -eq 'added' -and $removed -notcontains (& $bare $_.item.name) })
    foreach ($p in $added) {
        $names += $p.item.name, (Get-Fields $p.item.detail)['publisher']
        $folder = $(if ($p.item.PSObject.Properties['folder']) { $p.item.folder.TrimEnd('\') } else { '' })
        if ($folder -match '^[A-Z]:\\[^\\]+\\[^\\]+' -and $folder -notmatch '^[A-Z]:\\(Windows(\\|$)|Users\\[^\\]+$|Program Files[^\\]*\\Common Files$)') {
            $folders += [pscustomobject]@{ path = $folder; name = $p.item.name }
        }
    }
    # The name in the list of installed apps reads better than the installer's file name.
    if ($added.Count -eq 1) { $title = $added[0].item.name } elseif (-not $title -and $added.Count) { $title = 'the new programs' }
    $phrases = @(foreach ($n in $names | Where-Object { $_ } | Select-Object -Unique) {
        $words = @(Get-Words $n)
        if ($words.Count) { [pscustomobject]@{ text = $n; words = $words; joined = $words -join '' } }
    })
    [pscustomobject]@{
        title = $title; phrases = $phrases; folders = $folders; programs = @($added | ForEach-Object { $_.item.id })
        signer = $(if ($installer -and @(Get-Words $installer.signer).Count) { $installer.signer } else { '' })
    }
}

# Says why a change seems to belong to the installed program, or returns ''.
function Get-Link($item, [string]$publisher, $evidence) {
    if ($item.area -eq 'program' -and $evidence.programs -contains $item.id) { return 'This program is new.' }
    $command = Get-CommandOf $item
    foreach ($f in $evidence.folders) {
        foreach ($place in "$(if ($command) { Get-ProgramPath $command })\", "$($item.name)\", $command) {
            if ($place.IndexOf("$($f.path)\", [StringComparison]::OrdinalIgnoreCase) -ge 0) { return "It uses the folder of $($f.name)." }
        }
    }
    if ($publisher -and $publisher -eq $evidence.signer) { return "Its file and the installer are both signed by $($publisher.TrimEnd('.'))." }
    # Other ids are registry paths, whose own words (such as WOW6432Node) would match by accident.
    $short = $(if ('service', 'driver' -contains $item.area) { $item.id } elseif ($item.id -like 'app\*') { (Get-Fields $item.detail)['package'] } else { '' })
    $words = @(Get-Words "$($item.name) $short $command")
    $joined = (Get-Words "$($item.name) $command") -join ''
    foreach ($p in $evidence.phrases) {
        # Every word must match, up to three. "Video" alone proves little about "Video Converter".
        $shared = @($p.words | Where-Object { $words -contains $_ }).Count
        if ($shared -ge [Math]::Min(3, $p.words.Count) -or ($p.joined.Length -ge 6 -and $joined.Contains($p.joined))) { return "Its name matches `"$($p.text)`"." }
    }
    ''
}

function Add-Explanation($change, $evidence = $null) {
    $item = $change.item
    $about = $Areas[$item.area]
    $clues = @(); $level = 'info'; $publisher = ''; $knownText = ''
    if ($change.change -ne 'removed') {
        $clues = @($(if ($item.area -eq 'file') { Get-FileClues $change } else { Get-Clues $item }))
        $level = $(if ($clues.Count) { 'high' } else { $about.level })
        $command = Get-CommandOf $item
        $program = $(if ($command) { Get-ProgramPath $command } else { '' })
        # Microsoft's signature on PowerShell says nothing about the script it is told to run.
        if ($program -and ($program -split '[\\/]')[-1] -notmatch $Runners) {
            $publisher = Get-Signer $program | Where-Object state -eq 'valid' | ForEach-Object name
        }
    }
    if ($change.change -ne 'removed' -and $program) {
        $known = Find-KnownName $item $program
        if ($known -and $known.fits) { $knownText = $known.text }
    }
    $link = $(if ($evidence -and $evidence.title) { Get-Link $item $publisher $evidence } else { '' })
    [pscustomobject]@{
        level = $level; link = $link; change = $change.change; status = $change.change; note = ''; area = $item.area; label = $about.label; name = $item.name; id = $item.id
        publisher = [string]$publisher; known = $knownText; detail = $item.detail; fields = $change.fields
        uses = @($(if ($item.PSObject.Properties['uses']) { $item.uses })); clues = $clues
        what = $about.what; why = $about.why; undo = $about.undo; attack = $about.attack; mark = ''; familiar = $false
    }
}

# Missing administrator rights are normal, so that case must not sound like a fault.
$NeedsAdmin = 'needs administrator rights'
function Get-UnreadText($entry) {
    $label = $Areas[$entry.Name].label
    if ($entry.Value -eq $NeedsAdmin) { "Skipped: $label. This is normal: Windows shows it only to administrators." }
    else { "Could not read: $label ($($entry.Value.TrimEnd('.')))." }
}

# What could make the comparison incomplete or misleading.
function Get-Warnings($snapshots) {
    if (@($snapshots | ForEach-Object { [bool]$_.admin } | Select-Object -Unique).Count -gt 1) {
        'One snapshot was taken as administrator and the other was not. An administrator can see more, so some differences may not be real. Take both the same way.'
    }
    foreach ($s in $snapshots) {
        foreach ($p in Get-NotRead $s) { Get-UnreadText $p }
        foreach ($p in $s.skipped.PSObject.Properties) {
            if ($s.admin) { "Some details could not be read: $($Areas[$p.Name].label)." }
            else { "Some details could not be read: $($Areas[$p.Name].label). This is normal: Windows shows some of them only to administrators." }
        }
    }
}

function New-Result($before, $after) {
    $levels = @($LevelNames.Keys); $areaOrder = @($Areas.Keys)
    $changes = @(Compare-Snapshot $before $after)
    $installer = $(if ($after.PSObject.Properties['installer']) { $after.installer } else { $null })
    $evidence = Get-Evidence $changes $installer
    $findings = @($changes | ForEach-Object { Add-Explanation $_ $evidence } |
        Sort-Object { $levels.IndexOf($_.level) }, { $areaOrder.IndexOf($_.area) }, name)
    [pscustomobject]@{ format = 'residue-result-1'; mode = 'changes'; before = $before.taken; after = $after.taken; program = $evidence.title; warnings = @(Get-Warnings @($before, $after) | Select-Object -Unique); findings = $findings }
}

# ---------------------------------------------------------------- Leftovers

# "Uninstall the program" is no help once that is done, so leftovers need their own advice.
$LeftoverUndo = @{
    task     = 'Open Task Scheduler and find the task by its path. Disable it first. If nothing else misses it, delete it.'
    service  = 'If it is still here after a restart, open Services and set its startup type to Disabled. Deleting a service is for experienced users.'
    driver   = 'Restart first. Another program may use the same driver, so do not delete it by hand. Its maker may offer a cleanup tool.'
    explorer = 'Restart first. If it is still here, installing the program again and then uninstalling it often clears it.'
    file     = 'This file belongs to something that was here before the install. Reinstalling or updating that program restores it.'
    firewall = 'Open Windows Defender Firewall with Advanced Security, Inbound Rules, and delete the rule.'
    program  = 'Open Settings, Apps, and uninstall it, unless another program needs it. Shared parts such as runtimes are often kept on purpose.'
}

# What an install changed that is still so now. "after" is the snapshot from just after the install.
function New-Leftovers($before, $after, $now) {
    $during = @(Compare-Snapshot $before $after)
    $installer = $(if ($after.PSObject.Properties['installer']) { $after.installer } else { $null })
    $evidence = Get-Evidence $during $installer
    $first = @{}
    foreach ($c in $during) { $first["$($c.item.area)|$($c.item.id)"] = $c }
    # The files may be gone, but the snapshot remembers who signed them.
    $makers = @{}
    foreach ($i in $after.items) { if ($i.area -eq 'file') { $makers[$i.id] = $i.detail.maker } }
    $notReadAfter = @(Get-NotRead $after | ForEach-Object Name)
    if ($notReadAfter -contains 'service') { $notReadAfter += 'driver' }

    $findings = @(foreach ($c in @(Compare-Snapshot $before $now)) {
        $was = $first["$($c.item.area)|$($c.item.id)"]
        if ($was) {
            # Something the install changed and the uninstaller then removed is not a leftover.
            if ($was.change -ne $c.change) { continue }
            if ($c.change -eq 'changed') {
                $touched = @($was.fields | ForEach-Object field)
                $c.fields = @($c.fields | Where-Object { $touched -contains $_.field })
                if (-not $c.fields.Count) { continue }
            }
        }
        elseif ($c.change -ne 'added' -or $notReadAfter -contains $c.item.area -or ($notReadAfter -contains 'app' -and $c.item.id -like 'app\*')) { continue }

        $f = Add-Explanation $c $evidence
        $command = Get-CommandOf $c.item
        $path = $(if ($command) { Get-ProgramPath $command } else { '' })
        if (-not $f.link -and $evidence.title -and $path -and $makers[$path.ToLower()]) { $f.link = Get-Link $c.item $makers[$path.ToLower()] $evidence }
        # Programs often add more on first use. Without a link, a later change says nothing about this program.
        if (-not $was -and -not $f.link) { continue }
        $f.status = $(if (-not $was) { 'appeared after the install' } else { @{ added = 'still there'; changed = 'still changed'; removed = 'not put back' }[$c.change] })
        if ($c.change -eq 'added' -and $path -match '^[A-Za-z]:\\' -and -not (Test-Path -LiteralPath $path)) {
            $f.note = 'The file it points to seems to be gone, so this entry probably does nothing now.'
        }
        if ($LeftoverUndo.ContainsKey($f.area)) { $f.undo = $LeftoverUndo[$f.area] }
        $f
    })
    $findings += @(foreach ($folder in $evidence.folders) {
        if (-not (Test-Path -LiteralPath $folder.path -PathType Container)) { continue }
        $files = @(Get-ChildItem -LiteralPath $folder.path -Recurse -File -Force -ErrorAction SilentlyContinue | Select-Object -First 1000)
        [pscustomobject]@{
            level = 'info'; link = "This is where $($folder.name) was installed."; change = 'added'; status = 'still there'; note = ''; area = 'folder'
            label = 'Program folder'; name = $folder.path; id = $folder.path; publisher = ''; known = ''; fields = @(); uses = @(); clues = @(); attack = ''
            detail = [pscustomobject]@{ files = $(if ($files.Count -eq 1000) { '1000 or more' } else { [string]$files.Count }) }
            what = 'The program was installed in this folder, and the folder is still here.'
            why = 'Uninstallers often keep settings, logs or files you saved there.'
            undo = 'Restart first. Then look inside for anything you want to keep before you delete it.'
        }
    })
    $levels = @($LevelNames.Keys); $areaOrder = @($Areas.Keys)
    $warnings = @()
    $here = @($now.items | Where-Object { $_.area -eq 'program' -and $evidence.programs -contains $_.id } | ForEach-Object name)
    if ($here.Count) { $warnings += "Still installed: $($here -join ', '). Uninstall it first, or this list shows a working program instead of leftovers." }
    elseif (-not $evidence.programs.Count) { $warnings += 'The install added nothing to the list of installed apps, so Residue cannot tell whether the program is uninstalled.' }
    $warnings += @(Get-Warnings @($before, $after, $now))
    [pscustomobject]@{
        format = 'residue-result-1'; mode = 'leftovers'; before = $before.taken; after = $now.taken; program = $evidence.title; warnings = @($warnings | Select-Object -Unique)
        findings = @($findings | Sort-Object { $levels.IndexOf($_.level) }, { $areaOrder.IndexOf($_.area) }, name)
    }
}

# ---------------------------------------------------------------- Checking the PC as it is
# Everything on a normal PC is unusual to somebody, so the bar is higher here than for a change that was just made.

# Signs that many honest programs show, too. One alone is worth knowing. Two together deserve a closer look.
$MildClues = '^(The file is not signed|The task is marked as hidden|The command contains a web address|It uses \S+, a Windows tool|It is installed by a policy|Residue found no signature)'

# Root certificates that come with Windows itself, by thumbprint.
$WindowsRoots = -split '
    0119E81BE9A14CD8E22F40AC118C687ECBA3F4D8 06F1AA330B927B753A40E68CDF22E34BCBEF3352 18F7C1FCC3090203FD5BAA2F861A754976C8DD25
    245C97DF7514E7CF2DF8BE72AE957B9E04741E85 31F9FC8BA3805986B721EA7295C65B3A44534274 3B1EFD3A66EA28B16697394703A72CA340A05BD5
    7F88CD7223F3C813818C994614A89C99FA3B5247 8F43288AD272F3103B6FB1428485EA3014C0BCFE 92B46C76E13054E104F230517E6E504D43AB10B5
    A43489159A520F0D93D032CCAF37E7FE20A8B419 BE36A4562FB2EE05DBB3D32323ADF445084ED656 CDD4EEAE6000AC7F40C3802C171E30148030C072'

# Windows keeps Microsoft's list of trusted root certificates in the registry. It contains the thumbprint of each one.
$script:RootList = $null
function Get-RootList {
    if ($null -eq $script:RootList) {
        $script:RootList = ''
        $key = Open-Key 'HKLM\SOFTWARE\Microsoft\SystemCertificates\AuthRoot\AutoUpdate'
        if ($key) { $bytes = $key.GetValue('EncodedCtl'); if ($bytes -is [byte[]]) { $script:RootList = [BitConverter]::ToString($bytes) -replace '-', '' } }
    }
    $script:RootList
}

# Is this one of the sensitive settings that every Windows PC has?
function Test-UsualSetting($item) {
    $d = Get-Fields $item.detail
    switch ($item.area) {
        'wmi' { ($d['kind'] -eq 'NTEventLogEventConsumer' -and $item.name -eq 'SCM Event Log Consumer') -or ($d['query'] -eq 'select * from MSFT_SCMEventLogEvent') }
        'hijack' {
            $usual = @{
                'Shell' = '^explorer\.exe$'; 'Userinit' = '^(%SystemRoot%|[A-Z]:\\Windows)\\system32\\userinit\.exe,?$'; 'BootExecute' = '^autocheck autochk (/q /v )?\*$'
                'Security Packages' = '^("")?$|^((kerberos|msv1_0|schannel|wdigest|tspkg|pku2u|cloudAP)[\s,;]*)+$'; 'Notification Packages' = '^((scecli|rassfm)[\s,;]*)+$'
            }[$item.name]
            [bool]($usual -and $d['value'] -match $usual)
        }
        'cert' {
            $print = [string]$d['thumbprint']
            $WindowsRoots -contains $print -or ($print -match '^[0-9A-F]{40}$' -and ((Get-RootList).Contains($print) -or [bool](Open-Key "HKLM\SOFTWARE\Microsoft\SystemCertificates\AuthRoot\Certificates\$print")))
        }
        default { $false }
    }
}

function Get-CheckLevel($f, $item) {
    if ($f.change -eq 'removed') { return 'info' }
    if ('wmi', 'hijack', 'cert' -contains $f.area) { return $(if (Test-UsualSetting $item) { 'info' } else { 'high' }) }
    if ($f.area -eq 'defender' -and $f.id -eq 'realtime') { return 'high' }
    $mild = @($f.clues | Where-Object { $_ -match $MildClues }).Count
    if (@($f.clues).Count -gt $mild -or $mild -ge 2) { return 'high' }
    # Updaters of well-known programs often hide their task. The signature was already checked against the name.
    if ($mild -and $f.known -and $f.clues[0] -like 'The task is marked as hidden*') { return 'info' }
    if ($mild -or 'hosts', 'proxy', 'defender' -contains $f.area) { return 'notice' }
    'info'
}

# One line that stands for many entries. The names are inside.
function New-List([string]$area, [string]$label, [string]$status, $entries, [string]$what, [string]$why, [string]$undo) {
    $entries = @($entries)
    [pscustomobject]@{
        level = 'info'; link = ''; change = 'list'; status = $status; note = ''; area = $area; label = $label; name = "$($entries.Count) $(if ($entries.Count -eq 1) { 'entry' } else { 'entries' })"; id = "list $label"
        publisher = ''; known = ''; detail = [pscustomobject]@{ entries = $entries }; fields = @(); uses = @(); clues = @(); what = $what; why = $why; undo = $undo; attack = ''; mark = ''; familiar = $false
    }
}
function Get-ListLine($f) { "$($f.name)$(if ($f.known) { ": $($f.known)" })$(if ($f.publisher) { " ($($f.publisher))" } elseif ($f.area -eq 'app') { $m = (Get-Fields $f.detail)['maker']; if ($m) { " ($m)" } })" }

# Things people marked as known. Each mark also covers the details and the maker, so that a changed one shows up again.
# Without a maker's signature, the contents of the file have to stay the same, too.
function Get-MarkKey($f) { "$($f.area)|$($f.id)" }
function Get-Mark($f, $prints) {
    $d = Get-Fields $f.detail
    $parts = @(Get-MarkKey $f) + @($d.Keys | ForEach-Object { "$_=$($d[$_])" }) + "maker=$($f.publisher)"
    if (-not $f.publisher) { $parts += @(Get-FilesOf $f | Where-Object { $_ -match '^[A-Za-z]:\\' } | ForEach-Object { $id = [IO.Path]::GetFullPath($_).ToLower(); "$id=$($prints[$id])" } | Sort-Object -Unique) }
    $sha = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($parts -join "`n"))) -replace '-', '' } finally { $sha.Dispose() }
}
function Import-Marks {
    $marks = @{}; $file = Join-Path $Folder 'known.json'
    if (-not (Test-Path -LiteralPath $file)) { return $marks }
    try {
        $saved = [IO.File]::ReadAllText($file) | ConvertFrom-Json
        if ($saved.format -ne 'residue-known-1') { throw 'format' }
        foreach ($m in $saved.items) { $marks[[string]$m.key] = [pscustomobject]@{ key = [string]$m.key; mark = [string]$m.mark; name = [string]$m.name; since = [string]$m.since } }
    } catch { throw "The list of things you marked as known could not be read: $file. Delete it to start a new one." }
    $marks
}
function Export-Marks($marks) {
    Save-Text (Join-Path $Folder 'known.json') (ConvertTo-Json ([pscustomobject]@{ format = 'residue-known-1'; items = @($marks.Values | Sort-Object key) }) -Depth 4)
}
function Set-Known($f, [bool]$known) {
    $marks = Import-Marks; $key = Get-MarkKey $f
    if ($known) { $marks[$key] = [pscustomobject]@{ key = $key; mark = $f.mark; name = $f.name; since = (Get-Date).ToString('yyyy-MM-dd') } } else { $marks.Remove($key) }
    Export-Marks $marks
    $f.familiar = $known; $f.note = ''
}

function New-Check($now, $last = $null, $marks = @{}) {
    $findings = New-Object System.Collections.ArrayList
    $seen = @{}; $windows = @(); $updated = @()
    $changes = @(if ($last) { Compare-Snapshot $last $now })
    $standing = @($now.items | Where-Object { $_.area -ne 'file' })
    Read-Signers @($standing + @($changes | ForEach-Object item) | ForEach-Object { $c = Get-CommandOf $_; if ($c) { Get-ProgramPath $c } })

    foreach ($c in $changes) {
        $seen["$($c.item.area)|$($c.item.id)"] = $true
        $f = Add-Explanation $c
        $f.level = Get-CheckLevel $f $c.item
        $f.status = @{ added = 'new since the last check'; changed = 'changed since the last check'; removed = 'gone since the last check' }[$c.change]
        # Updates change a lot. Verified ones without any warning sign are counted, not listed one by one.
        if ($f.level -eq 'info' -and $c.change -ne 'removed') {
            if ($f.publisher -match '^Microsoft Windows( Publisher)?$' -or (Test-UsualSetting $c.item) -or (Test-WindowsTask $c.item) -or ($f.area -eq 'app' -and $f.detail.source -eq 'Windows itself')) { $windows += Get-ListLine $f; continue }
            if ($f.area -eq 'file' -and $f.publisher) { $updated += Get-ListLine $f; continue }
        }
        [void]$findings.Add($f)
    }
    $rest = [ordered]@{}; $roots = @{}; $oddRoots = @()
    foreach ($i in $standing) {
        if ($seen["$($i.area)|$($i.id)"]) { continue }
        # Windows shows each certificate of the PC again for the user.
        if ($i.area -eq 'cert') { if ($roots[$i.detail.thumbprint]) { continue }; $roots[$i.detail.thumbprint] = $true }
        $f = Add-Explanation ([pscustomobject]@{ change = 'present'; item = $i; fields = @() })
        $f.level = Get-CheckLevel $f $i; $f.status = 'on this PC'
        if ($i.area -eq 'cert' -and $f.level -eq 'high') { $oddRoots += $f; continue }
        if ($f.level -ne 'info') { [void]$findings.Add($f); continue }
        if (-not $rest.Contains($i.area)) { $rest[$i.area] = New-Object System.Collections.ArrayList }
        [void]$rest[$i.area].Add((Get-ListLine $f))
    }
    # A company can add many certificates at once. One line for all of them keeps the other findings visible.
    if ($oddRoots.Count -gt 10) {
        $a = $Areas.cert; $many = New-List cert $a.label 'on this PC' ($oddRoots | ForEach-Object name | Sort-Object) $a.what $a.why $a.undo
        $many.level = 'high'; $many.clues = @("Microsoft's list of trusted certificates does not include these."); [void]$findings.Add($many)
    } else {
        foreach ($f in $oddRoots) { $f.clues = @("Microsoft's list of trusted certificates does not include it."); [void]$findings.Add($f) }
    }
    $prints = @{}
    foreach ($i in $now.items) { if ($i.area -eq 'file') { $prints[$i.id] = $i.detail.fingerprint } }
    foreach ($f in $findings) {
        if ($f.level -eq 'info' -or 'list', 'removed' -contains $f.change) { continue }
        $f.mark = Get-Mark $f $prints; $m = $marks[(Get-MarkKey $f)]
        if ($m) { if ($m.mark -eq $f.mark) { $f.familiar = $true } else { $f.note = 'You marked this as known, but it has changed since then.' } }
    }
    $levels = @($LevelNames.Keys); $areaOrder = @($Areas.Keys)
    $sorted = @($findings | Sort-Object { $levels.IndexOf($_.level) }, { $areaOrder.IndexOf($_.area) }, name)
    $since = 'since the last check'
    if ($updated.Count) { $sorted += New-List file 'Updated programs' $since ($updated | Sort-Object -Unique) 'These files have new contents and a valid signature from their maker.' 'Programs that update themselves do this all the time.' 'There is usually nothing to do.' }
    if ($windows.Count) { $sorted += New-List file 'Changes to Windows itself' $since ($windows | Sort-Object -Unique) 'These parts of Windows are new or different, and Microsoft signed them.' 'Windows updates cause this.' 'There is usually nothing to do.' }
    foreach ($area in $areaOrder | Where-Object { $rest.Contains($_) }) {
        $a = $Areas[$area]
        $sorted += New-List $area $a.label 'on this PC' ($rest[$area] | Sort-Object) $a.what $a.why $a.undo
    }
    [pscustomobject]@{
        format = 'residue-result-1'; mode = 'check'; before = $(if ($last) { $last.taken } else { '' }); after = $now.taken; program = ''
        warnings = @(Get-Warnings @(@($last) + $now | Where-Object { $_ }) | Select-Object -Unique); findings = $sorted
    }
}

function Get-CheckIntro($result) {
    $high = @($result.findings | Where-Object { $_.level -eq 'high' -and -not $_.familiar }).Count
    $text = $(if ($high) { "$high $(if ($high -eq 1) { 'thing deserves' } else { 'things deserve' }) a closer look. Unusual doesn't mean bad: read the reasons, and look up names you don't recognise before you act." }
        else { "Nothing here deserves a closer look by Residue's rules. That isn't proof that this PC is clean." })
    "$text $(if ($result.before) { "Compared with the last check on $($result.before)." } else { 'This was the first check. The next one will also show what is new.' })"
}

# ---------------------------------------------------------------- Showing

# Splits findings into the groups people see. Anything to look at closely stays on top, linked or not.
# So do new drivers: many programs bring one made by somebody else, and drivers control the whole PC.
function Test-KeepInPlace($f) { $f.level -eq 'high' -or ($f.area -eq 'driver' -and $f.change -eq 'added') }
function Get-CheckGroups($result) {
    $all = @($result.findings | Where-Object { -not $_.familiar }); $new = { $_.status -like '*since the last check' }
    $groups = @(
        @{ key = 'high'; title = $LevelNames.high; about = ''; findings = @($all | Where-Object { $_.level -eq 'high' }) }
        @{ key = 'new'; title = 'Since the last check'; about = ''; findings = @($all | Where-Object { $_.level -ne 'high' } | Where-Object $new) }
        @{ key = 'notice'; title = $LevelNames.notice; about = 'Many honest programs look like this, too. Check that you recognise the names.'; findings = @($all | Where-Object { $_.level -eq 'notice' -and $_.status -eq 'on this PC' }) }
        @{ key = 'known'; title = 'You know these'; findings = @($result.findings | Where-Object familiar)
            about = 'You marked these as known. If the details or the maker change, or the contents of an unsigned file, Residue points them out again.' }
        @{ key = 'other'; title = 'Everything else'; about = "Residue noticed nothing unusual here. That doesn't make all of it harmless. Open a line to see the names."; findings = @($all | Where-Object { $_.level -eq 'info' -and $_.status -eq 'on this PC' }) }
    )
    foreach ($g in $groups) { if ($g.findings.Count) { [pscustomobject]$g } }
}
function Get-Groups($result) {
    if ($result.mode -eq 'check') { Get-CheckGroups $result; return }
    foreach ($level in $LevelNames.Keys) {
        $group = @($result.findings | Where-Object { $_.level -eq $level -and ((Test-KeepInPlace $_) -or -not $result.program -or $_.link) })
        if ($group.Count) { [pscustomobject]@{ key = $level; title = $LevelNames[$level]; about = ''; findings = $group } }
    }
    $rest = @($result.findings | Where-Object { -not (Test-KeepInPlace $_) -and $result.program -and -not $_.link })
    if ($rest.Count) {
        [pscustomobject]@{ key = 'other'; title = 'Changed at the same time'; findings = $rest
            about = "Nothing here clearly points to $($result.program). Windows, another program or an automatic update may have made these changes. A program can also use a different name, so give the list a quick look." }
    }
}

function Get-Lines($f) {
    if ($f.change -eq 'list') { $f.detail.entries; return }
    if ($f.uses.Count) { "file: $((Get-Fields $f.detail)['command'])"; "used by: $($f.uses -join ', ')" }
    if ($f.change -eq 'changed') {
        foreach ($x in $f.fields) { "$($x.field): $(if ($x.before) { $x.before } else { '(nothing)' }) -> $(if ($x.after) { $x.after } else { '(nothing)' })" }
    } else {
        $d = Get-Fields $f.detail
        foreach ($k in $d.Keys) { if ($d[$k] -and $d[$k] -ne 'False') { "${k}: $($d[$k])" } }
    }
}

# Names come from other programs, so control characters must not reach the terminal.
function Write-Clean([string]$text, [string]$color = 'Gray') { Write-Host ($text -replace '\p{C}', '?') -ForegroundColor $color }

function Get-NothingText($result) {
    if ($result.mode -eq 'leftovers') { 'No leftovers found in the places Residue checks.' } else { 'Nothing changed in the places Residue checks.' }
}

function Write-Result($result) {
    if ($result.mode -eq 'leftovers') { Write-Clean "What $(if ($result.program) { $result.program } else { 'the install' }) left behind. If you haven't restarted since uninstalling, do that and check again." White }
    if ($result.mode -eq 'check') { Write-Clean (Get-CheckIntro $result) White }
    foreach ($w in $result.warnings) { Write-Clean "Note: $w" Yellow }
    if (-not $result.findings.Count) { Write-Clean (Get-NothingText $result) Green; return }
    $colors = @{ high = 'Red'; notice = 'Yellow'; info = 'Gray'; other = 'DarkGray'; new = 'Cyan'; known = 'DarkGray' }
    foreach ($group in Get-Groups $result) {
        Write-Host ''
        Write-Clean "$($group.title.ToUpper()) ($($group.findings.Count))" $colors[$group.key]
        if ($group.about) { Write-Clean "  $($group.about)" DarkGray }
        foreach ($f in $group.findings) {
            Write-Clean "  $($f.label), $($f.status): $($f.name)" White
            if ($f.note) { Write-Clean "      $($f.note)" }
            if ($f.known) { Write-Clean "      $($f.known)" }
            if ($f.publisher) { Write-Clean "      signed by $($f.publisher)" }
            foreach ($c in $f.clues) { Write-Clean "      ! $c" $colors[$group.key] }
            if ($group.key -ne 'other' -and $result.program -and -not $f.link) { Write-Clean "      no clear link to $($result.program)" }
        }
    }
    Write-Host ''
}

function ConvertTo-SafeHtml([string]$text) { [Net.WebUtility]::HtmlEncode(($text -replace '[\x00-\x08\x0B\x0C\x0E-\x1F]', '?')) }

function ConvertTo-Report($result) {
    $e = { param($t) ConvertTo-SafeHtml $t }
    $list = { param($class, $lines) if (@($lines).Count) { "<ul class=`"$class`">" + (($lines | ForEach-Object { "<li>$(& $e $_)</li>" }) -join '') + '</ul>' } }
    $sections = foreach ($group in Get-Groups $result) {
        "<section class=`"$($group.key)`"><h2>$($group.title) <small>$($group.findings.Count)</small></h2>"
        if ($group.about) { "<p class=`"quiet`">$(& $e $group.about)</p>" }
        foreach ($f in $group.findings) {
            "<details$(if ($group.key -eq 'high') { ' open' })><summary><span class=`"kind`">$(& $e $f.label), $($f.status)</span><strong>$(& $e $f.name)</strong>"
            if ($f.known) { "<span class=`"by`">$(& $e $f.known)</span>" }
            if ($f.publisher) { "<span class=`"by`">Signed by $(& $e $f.publisher)</span>" }
            '</summary><div>'
            & $list 'clues' $f.clues
            if ($f.note) { "<p><b>$(& $e $f.note)</b></p>" }
            if ($f.change -eq 'removed') { '<p>This was there before and is gone now.</p>' } else { "<p>$(& $e "$($f.what) $($f.why)")</p>" }
            "<pre>$(& $e ((Get-Lines $f) -join "`n"))</pre>"
            if ($f.link) { "<p><b>Link to $(& $e $result.program):</b> $(& $e $f.link)</p>" }
            elseif ($group.key -ne 'other' -and $result.program) { "<p><b>Link to $(& $e $result.program):</b> none found. That doesn't make it harmless.</p>" }
            if ($f.change -ne 'removed') { "<p><b>If you don't want it:</b> $(& $e $f.undo)</p>" }
            if ($f.attack) { "<p class=`"ref`">When attackers use this place, MITRE ATT&amp;CK calls it <a href=`"https://attack.mitre.org/techniques/$($f.attack.Replace('.', '/'))/`" rel=`"noreferrer`">$($f.attack)</a>.</p>" }
            '</div></details>'
        }
        '</section>'
    }
    if (-not $result.findings.Count) { $sections = "<p class=`"none`">$(Get-NothingText $result)</p>" }
    $heading = 'What changed on this PC'
    $intro = "Residue shows changes. It can't tell whether something is malware, and Windows or other programs may have made some of these changes at the same time. If you don't recognise something, look up its name before you act."
    if ($result.mode -eq 'leftovers') {
        $heading = "What $(if ($result.program) { $result.program } else { 'the install' }) left behind"
        $intro = 'These changes were made during or after the install and are still here. If you have not restarted since uninstalling, do that and check again. Leftovers are common and mostly harmless. Another program may need some of them, so remove only what you understand. Residue does not look for leftover settings or personal files elsewhere.'
    }
    $when = "Between $($result.before) and $($result.after)"
    if ($result.mode -eq 'check') { $heading = "What's on this PC"; $intro = Get-CheckIntro $result; $when = "Checked on $($result.after)" }
    @"
<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'">
<title>Residue report</title>
<style>
:root{color-scheme:light dark;--page:#f6f6f2;--panel:#fff;--ink:#22241f;--quiet:#5f6459;--line:#d6d8cf;--high:#b3261e;--notice:#8a5a00;--info:#4d6470;--link:#1f5f8b}
@media(prefers-color-scheme:dark){:root{--page:#1a1c18;--panel:#252822;--ink:#ebece5;--quiet:#a9ae9f;--line:#41453b;--high:#ff9a8f;--notice:#f0bd5c;--info:#a3bccb;--link:#8cc4ee}}
*{box-sizing:border-box}body{margin:0 auto;max-width:56rem;padding:2rem 1.25rem 4rem;background:var(--page);color:var(--ink);font:1rem/1.55 "Segoe UI",system-ui,sans-serif}
h1{font-size:2rem;margin:0 0 .25rem}h2{font-size:1.35rem;margin:2.25rem 0 .75rem;color:var(--c)}h2 small{font-weight:400}p{margin:0 0 .75rem;max-width:44rem}
.high{--c:var(--high)}.notice{--c:var(--notice)}.info,.other,.new,.known{--c:var(--info)}.quiet,.kind,.by,.ref{color:var(--quiet);font-size:.9rem}
details{background:var(--panel);border:1px solid var(--line);border-radius:6px;margin-bottom:.5rem}summary{cursor:pointer;padding:.7rem 1rem;overflow-wrap:anywhere}
summary strong,summary .by{display:block}summary strong{font-size:1.08rem}details>div{padding:.75rem 1rem;border-top:1px solid var(--line)}
pre{white-space:pre-wrap;overflow-wrap:anywhere;background:var(--page);padding:.75rem;margin:0 0 .75rem;border-radius:4px;font:.875rem/1.5 Consolas,monospace}
.clues{color:var(--high);font-weight:600;padding-left:1.2rem;margin:0 0 .75rem}.notes{padding:.75rem 1rem .75rem 2rem;border:1px solid var(--notice);border-radius:6px}a{color:var(--link)}.none{font-size:1.3rem;margin-top:2rem}
</style></head><body>
<h1>$(& $e $heading)</h1>
<p class="quiet">$(& $e $when)</p>
<p>$(& $e $intro)</p>
$(& $list 'notes' $result.warnings)
$($sections -join "`n")
<p class="quiet">Residue $ResidueVersion. This file stays on your PC. It can contain your user name and program names, so don't post it. Make a copy for sharing instead: use the button in Residue App, or .\residue.cmd share</p>
</body></html>
"@
}

# ---------------------------------------------------------------- Helping people act

# Where Windows shows each kind of thing. Residue only opens the place. The person decides what to do there.
$Places = @{
    startup = 'Open Startup apps', 'ms-settings:startupapps'; task = 'Open Task Scheduler', 'taskschd.msc'; service = 'Open Services', 'services.msc'
    explorer = 'Open installed apps', 'ms-settings:appsfeatures'; program = 'Open installed apps', 'ms-settings:appsfeatures'; app = 'Open installed apps', 'ms-settings:appsfeatures'
    defender = 'Open Windows Security', 'windowsdefender://threatsettings'; firewall = 'Open firewall rules', 'wf.msc'
    proxy = 'Open proxy settings', 'ms-settings:network-proxy'; dns = 'Open network settings', 'ms-settings:network-status'
}
function Get-Search($f) {
    if ('startup', 'task', 'service', 'driver', 'explorer', 'file', 'wmi', 'hijack', 'cert', 'extension', 'program', 'app' -notcontains $f.area) { return '' }
    $text = @(($f.name -split '\\')[-1])
    $command = Get-CommandOf $f
    if ($command -and $f.area -ne 'file') { $file = ((Get-ProgramPath $command) -split '[\\/]')[-1]; if ($file -and $file -notmatch $Runners -and $file -ne 'svchost.exe') { $text += $file } }
    # Private details and random numbers must not reach a search engine, and would not help there.
    $text = ($text | Select-Object -Unique) -join ' '
    $text = (Hide-Private $text @(Get-PrivateNames $text)) -replace '\[[^\]]*\]', ' ' -replace '\{?[0-9A-Fa-f]{8}(-[0-9A-Fa-f]{4}){3}-[0-9A-Fa-f]{12}\}?', ' ' -replace 'S-1-[\d-]+', ' ' -replace '[^\p{L}\p{N} ._+&()-]', ' '
    $text = ($text -replace '\s+', ' ').Trim()
    if ($text.Length -gt 100) { $text = $text.Substring(0, 100).Trim() }
    if ($text -match '[\p{L}]{2}') { "$text Windows" } else { '' }
}
function Get-Actions($f) {
    $new = { param($label, $tip, $file, $arguments = '') [pscustomobject]@{ label = $label; tip = $tip; file = $file; arguments = $arguments } }
    if ($f.change -ne 'removed') {
        if ($Places.ContainsKey($f.area)) { & $new $Places[$f.area][0] 'Opens the place in Windows where you can change this' $Places[$f.area][1] }
        elseif ($f.area -eq 'cert' -and $f.change -ne 'list') { & $new 'Open certificates' 'Opens the list of certificates in Windows' $(if ((Get-Fields $f.detail)['store'] -eq 'CurrentUser') { 'certmgr.msc' } else { 'certlm.msc' }) }
        elseif ($f.area -eq 'path') { & $new 'Open environment variables' 'Opens the place in Windows where you can change this' 'rundll32.exe' 'sysdm.cpl,EditEnvironmentVariables' }
    }
    if ($f.change -eq 'list') { return }
    $paths = @(if ($f.area -eq 'hosts') { "$env:SystemRoot\System32\drivers\etc\hosts" } elseif ($f.area -eq 'folder') { $f.name } else { Get-FilesOf $f })
    # Only paths on a drive: looking at a network path could already tell another computer who you are.
    $paths = @($paths | Where-Object { $_ -match '^[A-Za-z]:\\[^"]+$' -and $_ -notmatch '\\WindowsApps\\' -and (Test-Path -LiteralPath $_) } | Select-Object -Unique)
    if ($paths.Count) {
        # For a script, the script matters more than the Windows tool that runs it.
        $path = $(if (($paths[0] -split '\\')[-1] -match $Runners) { $paths[-1] } else { $paths[0] })
        & $new $(if ($f.area -eq 'folder') { 'Show folder' } else { 'Show file' }) "Shows it in File Explorer: $path" 'explorer.exe' "/select,`"$path`""
    }
    $search = Get-Search $f
    if ($search) { & $new 'Look it up online' "Opens your browser and searches DuckDuckGo for: $search" "https://duckduckgo.com/?q=$([Uri]::EscapeDataString($search))" }
}

# ---------------------------------------------------------------- A copy for sharing

# Names that say nothing about a person. Replacing them would only garble the text.
$CommonNames = 'user', 'users', 'admin', 'administrator', 'owner', 'public', 'default', 'default user', 'all users', 'guest', 'home', 'desktop', 'laptop', 'windows', 'microsoft', 'workgroup', 'azuread', 'system'

# Collects the names to replace: from this PC, and from the paths in the text, which may come from another PC.
function Get-PrivateNames([string]$text) {
    $found = New-Object System.Collections.Generic.List[object]
    $add = { param($name, $put, $whole = $true) if ($name -and $name.Trim().Length -ge 3 -and $CommonNames -notcontains $name.Trim()) { $found.Add([pscustomobject]@{ name = $name.Trim(); put = $put; whole = $whole }) } }
    $people = @($env:USERNAME)
    if ($env:USERPROFILE) { $people += Split-Path $env:USERPROFILE -Leaf }
    # The full name shown on the sign-in screen. Asking Windows' account service instead can take a minute.
    $signIn = Open-Key 'HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Authentication\LogonUI'
    if ($signIn) { $people += Get-Value $signIn 'LastLoggedOnDisplayName' }
    $people += [regex]::Matches($text, '(?i)[\\/]Users[\\/]+([^\\/:*?"<>|\r\n]+)(?=[\\/])') | ForEach-Object { $_.Groups[1].Value }
    foreach ($person in $people | Select-Object -Unique) {
        & $add $person '[user]'
        # First and last names also appear alone. These must match exactly, because "will" is a word, too.
        if ($person -match '\s') { foreach ($part in $person -split '\s+') { & $add $part '[user]' $false } }
    }
    foreach ($pc in $env:COMPUTERNAME, $env:USERDOMAIN, $env:USERDNSDOMAIN | Select-Object -Unique) { & $add $pc '[PC]' }
    # Longest first, so that no half of a name is left over.
    $found | Sort-Object { $_.name.Length } -Descending
}

function Hide-Private([string]$text, $names) {
    # Personal folders that were moved out of the user's folder.
    foreach ($folder in 'MyDocuments', 'Desktop', 'MyPictures', 'MyVideos', 'MyMusic', 'UserProfile') {
        $path = [Environment]::GetFolderPath($folder)
        if ($path -and $path -notmatch '^[A-Za-z]:\\Users\\') { $text = $text -replace ([regex]::Escape($path) + '(?![^\\/"\s])'), "C:\Users\[user]\$($folder -replace '^My|^UserProfile$')".TrimEnd('\') }
    }
    $text = $text -replace '(?<=//)[^/\s@]+@', '[hidden]@'
    $secret = '[\w-]*(?:password|passwd|token|secret|api[-_]?key)[\w-]*'
    $text = $text -replace "(?i)(${secret}[`"']?\s*[=:]\s*|(?<=^|\s)[-/]+$secret\s+)(`"[^`"]*`"|'[^']*'|[^\s`"']+)", '$1[hidden]'
    $text = $text -replace '[\w.+-]+@[\w-]+(\.[\w-]+)+', '[email]'
    $text = $text -replace 'S-1-(5-21|12-1)(-\d+)+', 'S-1-$1-[hidden]'
    $text = $text -replace '(?i)([\\/]Users[\\/]+)(?!(?:Public|Default|Default User|All Users)(?:[\\/"\s]|$))[^\\/:*?"<>|\r\n]+', '$1[user]'
    $text = $text -replace '(?i)(OneDrive - )[^\\/:*?"<>|\r\n]+', '$1[organisation]'
    # Folder names can be private. The file name stays, because it is needed to understand the finding.
    $text = $text -replace '(?i)([\\/](?:Documents|Desktop|Downloads|Pictures|Videos|Music|OneDrive[^\\/"]*)[\\/]+)(?:[^\\/:*?"<>|\r\n]*[^\\/:*?"<>|\s][\\/]+)+', '$1[folder]\'
    $text = $text -replace '(?<![\\\w:])\\\\(?![?.]\\)[^\\/\s"]+\\', '\\[server]\'
    foreach ($n in $names) {
        $text = $text -replace "$(if ($n.whole) { '(?i)' } else { '(?-i)' })(?<![\p{L}\p{N}])$([regex]::Escape($n.name))(?![\p{L}\p{N}])", $n.put
    }
    $text
}

# Plain text, because it can be pasted anywhere and is easy to check first.
function ConvertTo-ShareText($result) {
    $lines = New-Object System.Collections.Generic.List[string]
    $program = $(if ($result.program) { $result.program } else { 'the install' })
    if ($result.mode -eq 'check') { $lines.Add("What's on this PC"); $lines.Add((Get-CheckIntro $result)) }
    else { $lines.Add($(if ($result.mode -eq 'leftovers') { "What $program left behind" } else { "What changed$(if ($result.program) { " with $program" })" })) }
    foreach ($w in $result.warnings) { $lines.Add("Note: $w") }
    foreach ($group in Get-Groups $result) {
        $lines.Add(''); $lines.Add("== $($group.title) ($($group.findings.Count))")
        foreach ($f in $group.findings) {
            $lines.Add(''); $lines.Add("$($f.label), $($f.status): $($f.name)")
            if ($f.publisher) { $lines.Add("  signed by $($f.publisher)") }
            foreach ($c in $f.clues) { $lines.Add("  ! $c") }
            # Long lists of ordinary entries would say a lot about a person and help nobody.
            if ($f.change -ne 'list') { foreach ($l in Get-Lines $f) { $lines.Add("  $l") } }
            if ($f.link) { $lines.Add("  link: $($f.link)") }
        }
    }
    if (-not @($result.findings).Count) { $lines.Add(''); $lines.Add((Get-NothingText $result)) }
    $names = @(Get-PrivateNames ($lines -join "`n"))
    $safe = foreach ($line in $lines) { (Hide-Private $line $names) -replace '\p{C}', '?' }
    @("Residue $ResidueVersion, copy for sharing",
        'User names, the PC name, account numbers, email addresses and personal folder names were replaced.',
        'Read this before you post it. Residue cannot recognise every private detail, and the names of your programs are still here.',
        '') + $safe -join "`r`n"
}

function Save-Share($result, [string]$id) {
    $file = Join-Path $Folder "$id-share.txt"
    Save-Text $file (ConvertTo-ShareText $result)
    $file
}

# ---------------------------------------------------------------- Commands

function Write-Step([string]$text, [string]$color = 'Gray') { if (-not $Json) { Write-Clean $text $color } }

function Save-Before($installer = $null) {
    $file = Join-Path $Folder "$Name-before.json"
    if ((Test-Path -LiteralPath $file) -and -not $Force) {
        throw "A `"before`" snapshot called '$Name' already exists. Use -Force to replace it, or -Name to start another."
    }
    Write-Step 'Reading. This can take up to a minute.'
    $snapshot = New-Snapshot
    # Kept here too, so the comparison can still be finished after a restart.
    if ($installer) { $snapshot | Add-Member installer $installer }
    Save-Text $file (ConvertTo-Json $snapshot -Depth 6 -Compress)
    if (-not $Json) { Write-Unread $snapshot }
    Write-Step "Saved $($snapshot.items.Count) items." Green
    $snapshot
}

function Get-Comparison {
    $before = Import-Snapshot (Join-Path $Folder "$Name-before.json")
    # Fingerprint the same way as last time, or they can't be compared.
    if (@($before.items | Where-Object { $_.area -eq 'file' -and $_.detail.fingerprint -like 'full:*' }).Count) { $script:Deep = $true }
    Write-Step 'Reading and comparing. This can take up to a minute.'
    $afterFile = Join-Path $Folder "$Name-after.json"
    $after = New-Snapshot
    if ($before.PSObject.Properties['installer']) { $after | Add-Member installer $before.installer }
    Save-Text $afterFile (ConvertTo-Json $after -Depth 6 -Compress)
    New-Result $before (Import-Snapshot $afterFile)
}

# A new name every time, so an earlier result is never overwritten.
function New-InstallName([string]$path) {
    $base = [IO.Path]::GetFileNameWithoutExtension($path) -replace '[^A-Za-z0-9_-]+', '-'
    $base.Substring(0, [Math]::Min(24, $base.Length)) + (Get-Date).ToString('-yyyyMMdd-HHmmss')
}

# Opens the installer the way a double-click does, so Windows shows its usual warnings and questions.
function Start-Installer([string]$path, [string]$arguments) {
    $start = New-Object System.Diagnostics.ProcessStartInfo
    if ([IO.Path]::GetExtension($path) -eq '.msi') {
        $start.FileName = "$env:SystemRoot\System32\msiexec.exe"
        $start.Arguments = "/i `"$path`" $arguments".Trim()
    } else {
        $start.FileName = $path
        $start.Arguments = $arguments
    }
    $start.WorkingDirectory = [IO.Path]::GetDirectoryName($path)
    $start.UseShellExecute = $true
    [System.Diagnostics.Process]::Start($start)
}

function Test-Running($process) {
    # An installer with administrator rights may refuse to say. The person at the keyboard decides then.
    try { $process -and -not $process.HasExited } catch { $false }
}

function Invoke-Watch {
    if (-not $First) { throw 'Name the installer: .\residue.cmd watch C:\Users\you\Downloads\setup.exe' }
    if (-not (Test-Path -LiteralPath $First -PathType Leaf)) { throw "There is no file at $First" }
    $installer = (Resolve-Path -LiteralPath $First).ProviderPath
    if ($installer -notmatch '\.(exe|msi|bat|cmd)$') { throw 'Residue can start .exe, .msi, .bat and .cmd files. For anything else, use before and after.' }
    if (-not $NameGiven) { $script:Name = New-InstallName $installer }
    $signer = Get-Signer $installer
    # Read now, because some installers delete themselves.
    $info = Get-InstallerInfo $installer
    Write-Step "Installer: $installer" White
    if ($signer.state -eq 'valid') { Write-Step "Signed by $($signer.name)" }
    else { Write-Step 'It has no valid signature, so Windows cannot confirm who made it.' Yellow }
    Write-Step 'It will really run. Residue shows what it changes but does not protect you from it.'
    [void](Save-Before $info)

    Write-Step 'Starting the installer.'
    try { $process = Start-Installer $installer $Second }
    catch { throw "The installer did not start, so there is nothing to compare. $($_.Exception.GetBaseException().Message)" }

    if ($Json -or $NoPrompt) { if ($process) { $process.WaitForExit() } }
    else {
        [void](Read-Host 'Finish installing, then come back here and press Enter')
        if (Test-Running $process) { [void](Read-Host 'The installer still seems to be open. Close it and press Enter, or press Enter to compare anyway') }
    }
    Publish-Result (Get-Comparison)
    Write-Step "If you uninstall it later, see what it leaves behind: .\residue.cmd leftovers -Name $Name"
}

# Finds the install to check: by -Name, by part of its name, or the only one there is.
function Select-Install {
    if ($NameGiven) { $wanted = @($Name) }
    else {
        $wanted = @(Get-ChildItem -LiteralPath $Folder -Filter '*-after.json' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime -Descending |
            ForEach-Object { $_.Name -replace '-after\.json$', '' } | Where-Object { Test-Path -LiteralPath (Join-Path $Folder "$_-before.json") })
        if (-not $wanted.Count) { throw 'There is no saved install to check. Residue has to watch a program being installed first: .\residue.cmd watch FILE' }
        if ($First) {
            $all = $wanted
            $wanted = @($all | Where-Object { $_.IndexOf($First, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
            if (-not $wanted.Count) { throw "No saved install has `"$First`" in its name. There are: $($all -join ', ')" }
            # Installs of the same file differ only in their date. The newest one counts.
            if (@($wanted | ForEach-Object { $_ -replace '-\d{8}-\d{6}$', '' } | Select-Object -Unique).Count -eq 1) { $wanted = @($wanted[0]) }
        }
        if ($wanted.Count -gt 1) { throw "Say which install to check, for example: .\residue.cmd $Command -Name $($wanted[0])`nThere are: $($wanted -join ', ')" }
    }
    foreach ($part in 'before', 'after') {
        if (-not (Test-Path -LiteralPath (Join-Path $Folder "$($wanted[0])-$part.json"))) { throw "There is no `"$part`" snapshot called '$($wanted[0])'." }
    }
    $wanted[0]
}

function Get-Leftovers([string]$install) {
    $before = Import-Snapshot (Join-Path $Folder "$install-before.json")
    $after = Import-Snapshot (Join-Path $Folder "$install-after.json")
    if (@($before.items | Where-Object { $_.area -eq 'file' -and $_.detail.fingerprint -like 'full:*' }).Count) { $script:Deep = $true }
    Write-Step 'Reading and comparing. This can take up to a minute.'
    # Goes through JSON so that all three snapshots have the same form.
    $now = ConvertTo-Json (New-Snapshot) -Depth 6 -Compress | ConvertFrom-Json
    New-Leftovers $before $after $now
}

function Get-Check {
    $file = Join-Path $Folder 'last-check.json'
    $last = $null; $problem = ''
    if (Test-Path -LiteralPath $file) { try { $last = Import-Snapshot $file } catch { $problem = 'The last check could not be read, so there is nothing to compare with.' } }
    if ($last -and @($last.items | Where-Object { $_.area -eq 'file' -and $_.detail.fingerprint -like 'full:*' }).Count) { $script:Deep = $true }
    Write-Step 'Checking this PC. This can take a minute or two.'
    # Goes through JSON so that both snapshots have the same form.
    $json = ConvertTo-Json (New-Snapshot) -Depth 6 -Compress
    $marks = @{}; $trouble = ''
    try { $marks = Import-Marks } catch { $trouble = $_.Exception.Message }
    $result = New-Check ($json | ConvertFrom-Json) $last $marks
    if ($trouble) { $result.warnings = @($trouble) + $result.warnings }
    if ($problem) { $result.warnings = @($problem) + $result.warnings }
    Save-Text $file $json
    $result
}

function Select-ByName($things, [string]$text, [string]$nothing) {
    $match = @($things | Where-Object { $_.name.IndexOf($text, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    if (-not $match.Count) { throw $nothing }
    $exact = @($match | Where-Object { $_.name -eq $text })
    if ($exact.Count) { return $exact }
    if ($match.Count -gt 1) { throw "Several names match: $(($match | ForEach-Object { $_.name -replace '\p{C}', '?' }) -join ', '). Use a whole name in quotes." }
    $match
}
function Invoke-Know([bool]$known) {
    $marks = Import-Marks
    if (-not $First) {
        if (-not $marks.Count) { Write-Host 'You have not marked anything as known.' }
        foreach ($m in $marks.Values | Sort-Object name) { Write-Clean "  $($m.name) (since $($m.since))" White }
        return
    }
    if (-not $known) {
        foreach ($m in @(Select-ByName @($marks.Values) $First "Nothing you marked as known has `"$First`" in its name.")) { $marks.Remove($m.key); Write-Clean "Later checks point this out again: $($m.name)" Green }
        Export-Marks $marks; return
    }
    $file = Join-Path $Folder 'last-check.json'
    if (-not (Test-Path -LiteralPath $file)) { throw 'Run .\residue.cmd check first.' }
    # Only the entries with that name are looked at again, which takes a moment instead of a minute.
    $last = Import-Snapshot $file
    $last.items = @($last.items | Where-Object { $_.area -eq 'file' -or $_.name.IndexOf($First, [StringComparison]::OrdinalIgnoreCase) -ge 0 })
    $found = @((New-Check $last $null $marks).findings | Where-Object { $_.mark })
    foreach ($f in @(Select-ByName $found $First "The last check pointed out nothing with `"$First`" in its name.")) { Set-Known $f $true; Write-Clean "Marked as known: $($f.name). Later checks list it under `"You know these`"." Green }
}

function Invoke-Leftovers {
    $install = Select-Install
    Write-Step "Checking what is left of: $install"
    Publish-Result (Get-Leftovers $install) "$install-leftovers.html"
}

function Publish-Result($result, [string]$file = "$Name-report.html") {
    if ($Json) { ConvertTo-Json $result -Depth 8; return }
    Write-Result $result
    $report = Join-Path $Folder $file
    Save-Text $report (ConvertTo-Report $result)
    Write-Host "Report: $report"
    if ($Share) { Publish-Share $result ($file -replace '(-report)?\.html$', ''); return }
    if (-not $NoOpen) { Invoke-Item -LiteralPath $report }
}

function Publish-Share($result, [string]$id) {
    $copy = Save-Share $result $id
    Write-Host "Copy for sharing: $copy"
    Write-Host 'Read it before you post it. Residue cannot recognise every private detail.'
    if (-not $NoOpen) { Invoke-Item -LiteralPath $copy }
}

function Invoke-Share {
    $install = Select-Install
    $result = New-Result (Import-Snapshot (Join-Path $Folder "$install-before.json")) (Import-Snapshot (Join-Path $Folder "$install-after.json"))
    Publish-Share $result $install
}

function Write-Unread($snapshot) {
    foreach ($p in $snapshot.unread.PSObject.Properties) { Write-Clean (Get-UnreadText $p) $(if ($p.Value -eq $NeedsAdmin) { 'Gray' } else { 'Yellow' }) }
}

function Invoke-Residue {
    $beforeFile = Join-Path $Folder "$Name-before.json"
    switch ($Command) {
        'help' {
            Write-Host 'Residue shows what a program really changed on your PC. It only reads.'
            Write-Host ''
            Write-Host '  .\residue.cmd watch FILE    do it all: snapshot, start the installer FILE, compare'
            Write-Host ''
            Write-Host '  .\residue.cmd check         look at this PC now, and at what is new since the last check'
            Write-Host ''
            Write-Host '  .\residue.cmd know NAME     stop pointing out something you recognise ("forget NAME" undoes it)'
            Write-Host ''
            Write-Host '  Watch an install step by step:'
            Write-Host '  .\residue.cmd before        take a snapshot, then install your program'
            Write-Host '  .\residue.cmd after         compare, and open the report'
            Write-Host ''
            Write-Host '  .\residue.cmd leftovers     after uninstalling: show what the program left behind'
            Write-Host '  .\residue.cmd share         make a copy without your private details, to ask for help'
            Write-Host '  .\residue.cmd show          list what starts by itself or weakens protection now'
            Write-Host '  .\residue.cmd compare A B   compare two snapshot files'
            Write-Host ''
            Write-Host '  Options: -Name vpn   -Folder D:\reports   -Json   -NoOpen   -NoPrompt   -Share   -Deep   -Force'
        }
        'watch' { Invoke-Watch }
        'before' {
            $snapshot = Save-Before
            Write-Host "Now install your program, then run: .\residue.cmd after$(if ($Name -ne 'default') { " -Name $Name" })"
            if (-not $snapshot.admin) { Write-Host 'Tip: to see everything, run both steps as administrator.' }
        }
        'after' {
            if (-not (Test-Path -LiteralPath $beforeFile)) { throw "There is no `"before`" snapshot called '$Name'. Run .\residue.cmd before first." }
            Publish-Result (Get-Comparison)
        }
        'check' { Publish-Result (Get-Check) 'check-report.html' }
        'know' { Invoke-Know $true }
        'forget' { Invoke-Know $false }
        'leftovers' { Invoke-Leftovers }
        'share' { Invoke-Share }
        'compare' {
            if (-not $First -or -not $Second) { throw 'Give two snapshot files: .\residue.cmd compare before.json after.json' }
            Publish-Result (New-Result (Import-Snapshot $First) (Import-Snapshot $Second))
        }
        'show' {
            $snapshot = New-Snapshot
            if ($Json) { ConvertTo-Json $snapshot -Depth 6; return }
            foreach ($area in $Areas.Keys | Where-Object { $_ -ne 'file' }) {
                $group = @($snapshot.items | Where-Object area -eq $area | Sort-Object name)
                if (-not $group.Count) { continue }
                Write-Host ''
                Write-Clean "$($Areas[$area].label) ($($group.Count))" Cyan
                Write-Clean "  $($Areas[$area].what)" DarkGray
                foreach ($i in $group) { Write-Clean "  $($i.name)" White }
            }
            Write-Unread $snapshot
        }
    }
}

# Dot-sourcing (". .\residue.ps1") loads the functions without running a command. The tests use this.
if ($MyInvocation.InvocationName -ne '.') {
    try { Invoke-Residue } catch { Write-Host $_.Exception.Message -ForegroundColor Red; exit 1 }
}
