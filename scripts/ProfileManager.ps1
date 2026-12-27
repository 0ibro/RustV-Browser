# RustV Firefox profile manager.
# New RustV profiles are copied only from profiles registered by Mozilla Firefox.
[CmdletBinding()]
param([string]$RustVInstallDir = '')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

$FirefoxRoot = Join-Path $env:APPDATA 'Mozilla\Firefox'
$FirefoxIni = Join-Path $FirefoxRoot 'profiles.ini'
$RustVRoot = Join-Path $env:APPDATA 'RustV\Firefox'
$ProfilesRoot = Join-Path $RustVRoot 'Profiles'
$RegistryFile = Join-Path $RustVRoot 'profiles.json'
$SettingsFile = Join-Path $RustVRoot 'settings.json'
$ProfileModeFile = Join-Path $RustVInstallDir '_RustV\profile-mode.txt'
$OpacityFile = Join-Path $RustVRoot 'window-opacity.txt'
New-Item -ItemType Directory -Path $ProfilesRoot -Force | Out-Null

function Read-Ini([string]$Path) {
    $sections = @{}
    $section = ''
    foreach ($raw in Get-Content -LiteralPath $Path) {
        $line = $raw.Trim().TrimStart([char]0xFEFF)
        if (!$line -or $line.StartsWith(';') -or $line.StartsWith('#')) { continue }
        if ($line.StartsWith('[') -and $line.EndsWith(']')) {
            $section = $line.Substring(1, $line.Length - 2).Trim()
            if (!$sections.ContainsKey($section)) { $sections[$section] = @{} }
            continue
        }
        $pair = $line -split '=', 2
        if ($pair.Count -eq 2 -and $section) {
            $sections[$section][$pair[0].Trim().ToLowerInvariant()] = $pair[1].Trim()
        }
    }
    return ,$sections
}

function Get-OriginalProfiles {
    if (!(Test-Path -LiteralPath $FirefoxIni -PathType Leaf)) {
        return @()
    }
    $sections = Read-Ini $FirefoxIni
    $installDefaults = @{}
    foreach ($sectionName in $sections.Keys) {
        if ($sectionName -like 'Install*' -and $sections[$sectionName].ContainsKey('default')) {
            $raw = $sections[$sectionName]['default'].Replace('/', '\')
            $candidate = if ([IO.Path]::IsPathRooted($raw)) { $raw } else { Join-Path $FirefoxRoot $raw }
            try { $installDefaults[[IO.Path]::GetFullPath($candidate).ToLowerInvariant()] = $true } catch {}
        }
    }

    $items = @()
    foreach ($sectionName in $sections.Keys) {
        if ($sectionName -notmatch '^Profile\d+$') { continue }
        $values = $sections[$sectionName]
        if (!$values.ContainsKey('path')) { continue }
        $rawPath = $values['path'].Replace('/', '\')
        $relative = !$values.ContainsKey('isrelative') -or $values['isrelative'] -eq '1'
        $fullPath = if ($relative) { Join-Path $FirefoxRoot $rawPath } else { $rawPath }
        try { $fullPath = [IO.Path]::GetFullPath($fullPath) } catch { continue }
        if (!(Test-Path -LiteralPath (Join-Path $fullPath 'prefs.js') -PathType Leaf)) { continue }

        $name = if ($values.ContainsKey('name') -and $values['name']) { $values['name'] } else { $sectionName }
        $legacyDefault = $values.ContainsKey('default') -and $values['default'] -eq '1'
        $installDefault = $installDefaults.ContainsKey($fullPath.ToLowerInvariant())
        $tag = if ($installDefault) { ' — профиль установки' } elseif ($legacyDefault) { ' — профиль по умолчанию' } else { '' }
        $items += [pscustomobject]@{
            Name = $name
            Path = $fullPath
            IsDefault = ($legacyDefault -or $installDefault)
            Display = "$name$tag"
        }
    }
    return @($items | Sort-Object @{Expression={if ($_.Display -like '*профиль установки*') {0} elseif ($_.IsDefault) {1} else {2}}}, Name)
}

function Save-RustVProfiles($Items) {
    ConvertTo-Json -InputObject @($Items) -Depth 6 |
        Set-Content -LiteralPath $RegistryFile -Encoding UTF8
}

function Load-RustVProfiles {
    $items = @()
    if (Test-Path -LiteralPath $RegistryFile -PathType Leaf) {
        try {
            $loaded = Get-Content -LiteralPath $RegistryFile -Raw | ConvertFrom-Json
            if ($null -ne $loaded) { $items = @($loaded) }
        } catch {
            [System.Windows.Forms.MessageBox]::Show(
                "Не удалось прочитать список профилей RustV." + [Environment]::NewLine + [Environment]::NewLine + $_.Exception.Message,
                'RustV Firefox', 'OK', 'Warning'
            ) | Out-Null
        }
    }

    # Import the previous single-profile layout without overwriting it.
    $legacy = Join-Path $ProfilesRoot 'default'
    if ((Test-Path -LiteralPath (Join-Path $legacy 'prefs.js')) -and
        !($items | Where-Object { ([string]$_.Path).Equals($legacy, [StringComparison]::OrdinalIgnoreCase) })) {
        $items += [pscustomobject]@{
            Id = 'legacy-default'
            Name = 'Старый профиль RustV'
            Path = $legacy
            SourceName = 'Импортированная копия'
            SourcePath = ''
            Created = (Get-Date).ToString('s')
        }
        Save-RustVProfiles $items
    }
    return @($items | Where-Object {
        $_.Path -and (Test-Path -LiteralPath ([string]$_.Path) -PathType Container)
    })
}

function New-RustVBlankProfile([string]$Name) {
    $id = [Guid]::NewGuid().ToString('N')
    $destination = Join-Path $ProfilesRoot "profile-$id"
    New-Item -ItemType Directory -Path $destination -Force | Out-Null
    $item = [pscustomobject]@{
        Id = $id
        Name = $Name
        Path = $destination
        SourceName = 'Чистый профиль'
        SourcePath = ''
        Created = (Get-Date).ToString('s')
        IsEmpty = $true
    }
    $script:rustProfiles += $item
    Save-RustVProfiles $script:rustProfiles
    $script:lastId = $id
    return $item
}

function Copy-ProfileTree([string]$Source, [string]$Destination) {
    New-Item -ItemType Directory -Path $Destination -Force | Out-Null
    foreach ($entry in Get-ChildItem -LiteralPath $Source -Force) {
        if ($entry.Attributes -band [IO.FileAttributes]::ReparsePoint) { continue }
        $name = $entry.Name
        if ($entry.PSIsContainer -and $name -match '^(cache2|startupCache|crashes|minidumps|shader-cache|thumbnails)$') { continue }
        if (!$entry.PSIsContainer -and $name -match '^(parent\.lock|\.parentlock|lock)$') { continue }
        $target = Join-Path $Destination $name
        if ($entry.PSIsContainer) {
            Copy-ProfileTree -Source $entry.FullName -Destination $target
        } else {
            Copy-Item -LiteralPath $entry.FullName -Destination $target -Force
        }
    }
}

try { $originalProfiles = @(Get-OriginalProfiles) } catch { $originalProfiles = @() }
$script:rustProfiles = @(Load-RustVProfiles)
$lastId = ''
if (Test-Path -LiteralPath $SettingsFile -PathType Leaf) {
    try { $lastId = [string](Get-Content -LiteralPath $SettingsFile -Raw | ConvertFrom-Json).LastProfileId } catch {}
}
$profileMode = 'fresh'
if (Test-Path -LiteralPath $ProfileModeFile -PathType Leaf) {
    try { $profileMode = (Get-Content -LiteralPath $ProfileModeFile -Raw).Trim().ToLowerInvariant() } catch {}
}
$windowOpacity = 100
if (Test-Path -LiteralPath $OpacityFile -PathType Leaf) {
    try { $windowOpacity = [Math]::Max(70, [Math]::Min(100, [int](Get-Content -LiteralPath $OpacityFile -Raw).Trim())) } catch {}
}
if ($script:rustProfiles.Count -eq 0 -and ($profileMode -ne 'import' -or $originalProfiles.Count -eq 0)) {
    $firstProfile = New-RustVBlankProfile -Name 'Новый профиль'
    $lastId = [string]$firstProfile.Id
}

$form = New-Object System.Windows.Forms.Form
$form.Text = 'RustV Firefox — Менеджер профилей'
$form.StartPosition = 'CenterScreen'
$form.Size = New-Object System.Drawing.Size(820, 620)
$form.MinimumSize = New-Object System.Drawing.Size(820, 620)
$form.MaximumSize = New-Object System.Drawing.Size(820, 620)
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false
$form.BackColor = [System.Drawing.Color]::FromArgb(246, 247, 250)
$form.Font = New-Object System.Drawing.Font('Segoe UI', 9)
$form.Opacity = $windowOpacity / 100.0

$header = New-Object System.Windows.Forms.Label
$header.Text = 'Выберите профиль RustV'
$header.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 17)
$header.Location = New-Object System.Drawing.Point(24, 18)
$header.Size = New-Object System.Drawing.Size(700, 34)
[void]$form.Controls.Add($header)

$sub = New-Object System.Windows.Forms.Label
$sub.Text = 'Можно импортировать Mozilla Firefox или начать с чистого профиля. Обычный Firefox не обязателен.'
$sub.Location = New-Object System.Drawing.Point(26, 55)
$sub.Size = New-Object System.Drawing.Size(730, 24)
$sub.ForeColor = [System.Drawing.Color]::FromArgb(90, 98, 112)
[void]$form.Controls.Add($sub)

$profilesLabel = New-Object System.Windows.Forms.Label
$profilesLabel.Text = 'Мои профили RustV'
$profilesLabel.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 10)
$profilesLabel.Location = New-Object System.Drawing.Point(26, 95)
$profilesLabel.Size = New-Object System.Drawing.Size(350, 24)
[void]$form.Controls.Add($profilesLabel)

$list = New-Object System.Windows.Forms.ListBox
$list.Location = New-Object System.Drawing.Point(26, 125)
$list.Size = New-Object System.Drawing.Size(360, 270)
$list.Font = New-Object System.Drawing.Font('Segoe UI', 10)
$list.IntegralHeight = $false
$list.DisplayMember = 'Display'
[void]$form.Controls.Add($list)

$launch = New-Object System.Windows.Forms.Button
$launch.Text = 'Запустить профиль'
$launch.Location = New-Object System.Drawing.Point(26, 408)
$launch.Size = New-Object System.Drawing.Size(170, 38)
$launch.BackColor = [System.Drawing.Color]::FromArgb(89, 83, 196)
$launch.ForeColor = [System.Drawing.Color]::White
$launch.FlatStyle = 'Flat'
$launch.Enabled = $false
[void]$form.Controls.Add($launch)

$right = New-Object System.Windows.Forms.GroupBox
$right.Text = 'Дополнительные профили и внешний вид'
$right.Location = New-Object System.Drawing.Point(410, 96)
$right.Size = New-Object System.Drawing.Size(380, 430)
$right.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 9)
[void]$form.Controls.Add($right)

$sourceLabel = New-Object System.Windows.Forms.Label
$sourceLabel.Text = 'Исходный профиль Firefox'
$sourceLabel.Location = New-Object System.Drawing.Point(18, 34)
$sourceLabel.Size = New-Object System.Drawing.Size(330, 22)
$sourceLabel.Font = New-Object System.Drawing.Font('Segoe UI', 9)
[void]$right.Controls.Add($sourceLabel)

$sourceCombo = New-Object System.Windows.Forms.ComboBox
$sourceCombo.Location = New-Object System.Drawing.Point(18, 61)
$sourceCombo.Size = New-Object System.Drawing.Size(330, 30)
$sourceCombo.DropDownStyle = 'DropDownList'
$sourceCombo.DisplayMember = 'Display'
foreach ($item in $originalProfiles) { [void]$sourceCombo.Items.Add($item) }
if ($sourceCombo.Items.Count -gt 0) {
    $defaultIndex = 0
    for ($i = 0; $i -lt $sourceCombo.Items.Count; $i++) {
        if ($sourceCombo.Items[$i].IsDefault) { $defaultIndex = $i; break }
    }
    $sourceCombo.SelectedIndex = $defaultIndex
}
[void]$right.Controls.Add($sourceCombo)

$nameLabel = New-Object System.Windows.Forms.Label
$nameLabel.Text = 'Название новой копии'
$nameLabel.Location = New-Object System.Drawing.Point(18, 112)
$nameLabel.Size = New-Object System.Drawing.Size(330, 22)
$nameLabel.Font = New-Object System.Drawing.Font('Segoe UI', 9)
[void]$right.Controls.Add($nameLabel)

$nameBox = New-Object System.Windows.Forms.TextBox
$nameBox.Location = New-Object System.Drawing.Point(18, 139)
$nameBox.Size = New-Object System.Drawing.Size(330, 28)
$nameBox.Text = if ($sourceCombo.SelectedItem) { [string]$sourceCombo.SelectedItem.Name } else { 'Мой профиль' }
[void]$right.Controls.Add($nameBox)

$hint = New-Object System.Windows.Forms.Label
$hint.Text = 'При импорте копируются cookies, входы на сайты, хранилища, пароли, расширения, закладки и настройки. Оригинал не изменяется.'
$hint.Location = New-Object System.Drawing.Point(18, 185)
$hint.Size = New-Object System.Drawing.Size(330, 72)
$hint.Font = New-Object System.Drawing.Font('Segoe UI', 9)
$hint.ForeColor = [System.Drawing.Color]::FromArgb(90, 98, 112)
[void]$right.Controls.Add($hint)

$create = New-Object System.Windows.Forms.Button
$create.Text = 'Создать копию'
$create.Location = New-Object System.Drawing.Point(18, 275)
$create.Size = New-Object System.Drawing.Size(150, 38)
$create.BackColor = [System.Drawing.Color]::FromArgb(232, 233, 241)
$create.FlatStyle = 'Flat'
$create.Enabled = ($sourceCombo.Items.Count -gt 0)
[void]$right.Controls.Add($create)

$sourceRefresh = New-Object System.Windows.Forms.Button
$sourceRefresh.Text = 'Обновить список Firefox'
$sourceRefresh.Location = New-Object System.Drawing.Point(180, 275)
$sourceRefresh.Size = New-Object System.Drawing.Size(168, 38)
$sourceRefresh.FlatStyle = 'Flat'
[void]$right.Controls.Add($sourceRefresh)

$blankProfile = New-Object System.Windows.Forms.Button
$blankProfile.Text = 'Создать чистый профиль'
$blankProfile.Location = New-Object System.Drawing.Point(18, 316)
$blankProfile.Size = New-Object System.Drawing.Size(330, 32)
$blankProfile.FlatStyle = 'Flat'
[void]$right.Controls.Add($blankProfile)

$opacityLabel = New-Object System.Windows.Forms.Label
$opacityLabel.Text = "Прозрачность окна Firefox: $windowOpacity%"
$opacityLabel.Location = New-Object System.Drawing.Point(18, 355)
$opacityLabel.Size = New-Object System.Drawing.Size(330, 20)
$opacityLabel.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 9)
[void]$right.Controls.Add($opacityLabel)

$opacitySlider = New-Object System.Windows.Forms.TrackBar
$opacitySlider.Location = New-Object System.Drawing.Point(12, 375)
$opacitySlider.Size = New-Object System.Drawing.Size(342, 43)
$opacitySlider.Minimum = 70
$opacitySlider.Maximum = 100
$opacitySlider.TickFrequency = 5
$opacitySlider.SmallChange = 1
$opacitySlider.LargeChange = 5
$opacitySlider.Value = $windowOpacity
[void]$right.Controls.Add($opacitySlider)

$footer = New-Object System.Windows.Forms.Label
$footer.Text = 'Если обычный Firefox не найден, чистый профиль RustV создаётся автоматически. Импортировать данные можно по желанию.'
$footer.Location = New-Object System.Drawing.Point(27, 555)
$footer.Size = New-Object System.Drawing.Size(750, 38)
$footer.ForeColor = [System.Drawing.Color]::FromArgb(90, 98, 112)
$footer.Font = New-Object System.Drawing.Font('Segoe UI', 8.5)
[void]$form.Controls.Add($footer)

$script:SelectedProfilePath = $null

$opacitySlider.add_ValueChanged({
    $opacityLabel.Text = "Прозрачность окна Firefox: $($opacitySlider.Value)%"
    $form.Opacity = $opacitySlider.Value / 100.0
    Set-Content -LiteralPath $OpacityFile -Value ([string]$opacitySlider.Value) -Encoding ASCII
})

$blankProfile.add_Click({
    $profileName = $nameBox.Text.Trim()
    if (!$profileName) { $profileName = 'Новый профиль' }
    if ($script:rustProfiles | Where-Object { $_.Name -eq $profileName }) {
        [System.Windows.Forms.MessageBox]::Show('Профиль с таким названием уже существует. Укажи другое название.', 'RustV Firefox', 'OK', 'Warning') | Out-Null
        return
    }
    try {
        $item = New-RustVBlankProfile -Name $profileName
        Refresh-RustVList
        $list.SelectedIndex = $list.Items.Count - 1
    } catch {
        [System.Windows.Forms.MessageBox]::Show("Не удалось создать профиль: $($_.Exception.Message)", 'RustV Firefox', 'OK', 'Error') | Out-Null
    }
})

function Refresh-RustVList {
    $list.Items.Clear()
    foreach ($item in $script:rustProfiles) {
        $display = [pscustomobject]@{
            Id = [string]$item.Id
            Name = [string]$item.Name
            Path = [string]$item.Path
            Display = [string]$item.Name
        }
        [void]$list.Items.Add($display)
    }
    if ($list.Items.Count -gt 0) {
        $index = 0
        for ($i = 0; $i -lt $list.Items.Count; $i++) {
            if ($list.Items[$i].Id -eq $lastId) { $index = $i; break }
        }
        $list.SelectedIndex = $index
    }
    $launch.Enabled = ($list.SelectedIndex -ge 0)
}
Refresh-RustVList

$list.add_SelectedIndexChanged({ $launch.Enabled = ($list.SelectedIndex -ge 0) })
$sourceCombo.add_SelectedIndexChanged({
    if ($sourceCombo.SelectedItem) { $nameBox.Text = [string]$sourceCombo.SelectedItem.Name }
})

$sourceRefresh.add_Click({
    try {
        $newSources = @(Get-OriginalProfiles)
        $sourceCombo.Items.Clear()
        foreach ($item in $newSources) { [void]$sourceCombo.Items.Add($item) }
        if ($sourceCombo.Items.Count -gt 0) {
            $sourceCombo.SelectedIndex = 0
            $create.Enabled = $true
        } else {
            $create.Enabled = $false
        }
    } catch {
        [System.Windows.Forms.MessageBox]::Show($_.Exception.Message, 'RustV Firefox', 'OK', 'Error') | Out-Null
    }
})

$create.add_Click({
    $source = $sourceCombo.SelectedItem
    if (!$source) {
        [System.Windows.Forms.MessageBox]::Show('Выберите исходный профиль обычного Firefox.', 'RustV Firefox', 'OK', 'Warning') | Out-Null
        return
    }
    $profileName = $nameBox.Text.Trim()
    if (!$profileName) {
        [System.Windows.Forms.MessageBox]::Show('Введите название новой копии.', 'RustV Firefox', 'OK', 'Warning') | Out-Null
        return
    }
    if ($script:rustProfiles | Where-Object { $_.Name -eq $profileName }) {
        [System.Windows.Forms.MessageBox]::Show('Профиль с таким названием уже существует. Выберите другое название.', 'RustV Firefox', 'OK', 'Warning') | Out-Null
        return
    }
    $rustPrefix = ''
    if ($RustVInstallDir) {
        try { $rustPrefix = [IO.Path]::GetFullPath($RustVInstallDir).TrimEnd('\') + '\' } catch {}
    }
    $originalFirefoxProcesses = @()
    try {
        $allFirefox = @(Get-CimInstance -ClassName Win32_Process -Filter "Name = 'firefox.exe'" -ErrorAction Stop)
        $originalFirefoxProcesses = @($allFirefox | Where-Object {
            $_.ExecutablePath -and (!$rustPrefix -or !([string]$_.ExecutablePath).StartsWith($rustPrefix, [StringComparison]::OrdinalIgnoreCase))
        })
    } catch {
        [System.Windows.Forms.MessageBox]::Show(
            'Не удалось проверить процессы Firefox. Закройте обычный Firefox и повторите создание копии.' + [Environment]::NewLine + [Environment]::NewLine + $_.Exception.Message,
            'RustV Firefox', 'OK', 'Warning'
        ) | Out-Null
        return
    }
    if ($originalFirefoxProcesses.Count -gt 0) {
        [System.Windows.Forms.MessageBox]::Show(
            'Чтобы создать полную копию, закройте окна обычного Mozilla Firefox и дождитесь завершения его процессов.' + [Environment]::NewLine + [Environment]::NewLine + 'RustV отличает свой Firefox по папке установки. Уже созданные копии RustV можно запускать одновременно с обычным Firefox.',
            'RustV Firefox', 'OK', 'Warning'
        ) | Out-Null
        return
    }

    $id = [Guid]::NewGuid().ToString('N')
    $destination = Join-Path $ProfilesRoot "profile-$id"
    $create.Enabled = $false
    $launch.Enabled = $false
    $form.Cursor = [System.Windows.Forms.Cursors]::WaitCursor
    $form.Text = 'RustV Firefox — копирование профиля...'
    $form.Refresh()
    try {
        Copy-ProfileTree -Source ([string]$source.Path) -Destination $destination
        if (!(Test-Path -LiteralPath (Join-Path $destination 'prefs.js') -PathType Leaf)) {
            throw 'В копии отсутствует prefs.js. Она не будет добавлена в список профилей.'
        }
        $newItem = [pscustomobject]@{
            Id = $id
            Name = $profileName
            Path = $destination
            SourceName = [string]$source.Name
            SourcePath = [string]$source.Path
            Created = (Get-Date).ToString('s')
        }
        $script:rustProfiles += $newItem
        Save-RustVProfiles $script:rustProfiles
        $lastId = $id
        Refresh-RustVList
        $list.SelectedIndex = $list.Items.Count - 1
        [System.Windows.Forms.MessageBox]::Show(
            "Профиль '$profileName' создан." + [Environment]::NewLine + [Environment]::NewLine + 'Выберите его слева и нажмите «Запустить профиль».',
            'RustV Firefox', 'OK', 'Information'
        ) | Out-Null
    } catch {
        if (Test-Path -LiteralPath $destination) {
            Remove-Item -LiteralPath $destination -Recurse -Force -ErrorAction SilentlyContinue
        }
        [System.Windows.Forms.MessageBox]::Show(
            "Не удалось создать копию профиля. Исходный Firefox не изменён." + [Environment]::NewLine + [Environment]::NewLine + $_.Exception.Message,
            'RustV Firefox', 'OK', 'Error'
        ) | Out-Null
    } finally {
        $form.Cursor = [System.Windows.Forms.Cursors]::Default
        $form.Text = 'RustV Firefox — Менеджер профилей'
        $create.Enabled = ($sourceCombo.Items.Count -gt 0)
        $launch.Enabled = ($list.SelectedIndex -ge 0)
    }
})

$launch.add_Click({
    if ($list.SelectedItem) {
        $selected = $script:rustProfiles | Where-Object { [string]$_.Id -eq [string]$list.SelectedItem.Id } | Select-Object -First 1
        if ($selected -and (Test-Path -LiteralPath ([string]$selected.Path) -PathType Container)) {
            $script:SelectedProfilePath = [string]$selected.Path
            $settings = [pscustomobject]@{
                LastProfileId = [string]$selected.Id
                WindowOpacity = [int]$opacitySlider.Value
            }
            ConvertTo-Json $settings | Set-Content -LiteralPath $SettingsFile -Encoding UTF8
            Set-Content -LiteralPath $OpacityFile -Value ([string]$opacitySlider.Value) -Encoding ASCII
            $form.Close()
        }
    }
})
$list.add_DoubleClick({ if ($list.SelectedIndex -ge 0) { $launch.PerformClick() } })
$form.add_Shown({
    if ($sourceCombo.Items.Count -eq 0) {
        $hint.Text = 'Профили обычного Firefox не найдены. Можно сразу запускать чистый профиль или создать дополнительные профили.'
        $sourceLabel.Text = 'Обычный Firefox не найден'
        $create.Enabled = $false
        $sourceRefresh.Enabled = $true
    }
    if ($list.Items.Count -eq 0) {
        $hint.Text = 'Создайте чистый профиль или выберите исходный профиль Firefox для копирования.'
    }
})
[void]$form.ShowDialog()
if ($script:SelectedProfilePath) {
    [Console]::Out.WriteLine($script:SelectedProfilePath)
    exit 0
}
exit 2
