# RustV Browser profile manager.
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding($false)

$Root = Join-Path $env:APPDATA 'RustV\Chromium'
$ProfilesRoot = Join-Path $Root 'Profiles'
$RegistryFile = Join-Path $Root 'profiles.json'
$SettingsFile = Join-Path $Root 'settings.json'
New-Item -ItemType Directory -Path $ProfilesRoot -Force | Out-Null

function Save-Profiles {
    ConvertTo-Json -InputObject @($script:Profiles) -Depth 5 |
        Set-Content -LiteralPath $RegistryFile -Encoding UTF8
}

function New-Profile([string]$Name) {
    $id = [Guid]::NewGuid().ToString('N')
    $path = Join-Path $ProfilesRoot "profile-$id"
    New-Item -ItemType Directory -Path $path -Force | Out-Null
    $item = [pscustomobject]@{
        Id = $id
        Name = $Name
        Path = $path
        Created = (Get-Date).ToString('s')
    }
    $script:Profiles += $item
    Save-Profiles
    return $item
}

$script:Profiles = @()
if (Test-Path -LiteralPath $RegistryFile -PathType Leaf) {
    try {
        $loaded = Get-Content -LiteralPath $RegistryFile -Raw | ConvertFrom-Json
        if ($null -ne $loaded) { $script:Profiles = @($loaded) }
    } catch {
        [System.Windows.Forms.MessageBox]::Show(
            ("Не удалось прочитать список профилей. Будет создан новый список." + [Environment]::NewLine + [Environment]::NewLine + $_.Exception.Message),
            'RustV Browser', 'OK', 'Warning'
        ) | Out-Null
    }
}
$script:Profiles = @($script:Profiles | Where-Object {
    $_.Path -and (Test-Path -LiteralPath ([string]$_.Path) -PathType Container)
})
if ($script:Profiles.Count -eq 0) {
    [void](New-Profile 'Основной')
}

$lastId = ''
if (Test-Path -LiteralPath $SettingsFile -PathType Leaf) {
    try { $lastId = [string](Get-Content -LiteralPath $SettingsFile -Raw | ConvertFrom-Json).LastProfileId } catch {}
}

$form = New-Object System.Windows.Forms.Form
$form.Text = 'RustV Browser — профили'
$form.StartPosition = 'CenterScreen'
$form.Size = New-Object System.Drawing.Size(720, 470)
$form.MinimumSize = New-Object System.Drawing.Size(720, 470)
$form.MaximumSize = New-Object System.Drawing.Size(720, 470)
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false
$form.BackColor = [System.Drawing.Color]::FromArgb(247, 247, 250)
$form.Font = New-Object System.Drawing.Font('Segoe UI', 9)

$header = New-Object System.Windows.Forms.Label
$header.Text = 'Выберите профиль RustV'
$header.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 17)
$header.Location = New-Object System.Drawing.Point(24, 18)
$header.Size = New-Object System.Drawing.Size(650, 34)
[void]$form.Controls.Add($header)

$sub = New-Object System.Windows.Forms.Label
$sub.Text = 'Профили Chromium независимы: у каждого свои закладки, пароли, история и входы на сайты.'
$sub.Location = New-Object System.Drawing.Point(26, 57)
$sub.Size = New-Object System.Drawing.Size(650, 24)
$sub.ForeColor = [System.Drawing.Color]::FromArgb(90, 98, 112)
[void]$form.Controls.Add($sub)

$listLabel = New-Object System.Windows.Forms.Label
$listLabel.Text = 'Мои профили'
$listLabel.Font = New-Object System.Drawing.Font('Segoe UI Semibold', 10)
$listLabel.Location = New-Object System.Drawing.Point(26, 98)
$listLabel.Size = New-Object System.Drawing.Size(300, 24)
[void]$form.Controls.Add($listLabel)

$list = New-Object System.Windows.Forms.ListBox
$list.Location = New-Object System.Drawing.Point(26, 126)
$list.Size = New-Object System.Drawing.Size(330, 245)
$list.Font = New-Object System.Drawing.Font('Segoe UI', 10)
$list.IntegralHeight = $false
$list.DisplayMember = 'Display'
[void]$form.Controls.Add($list)

$group = New-Object System.Windows.Forms.GroupBox
$group.Text = 'Управление профилями'
$group.Location = New-Object System.Drawing.Point(380, 98)
$group.Size = New-Object System.Drawing.Size(300, 273)
[void]$form.Controls.Add($group)

$nameLabel = New-Object System.Windows.Forms.Label
$nameLabel.Text = 'Название профиля'
$nameLabel.Location = New-Object System.Drawing.Point(18, 30)
$nameLabel.Size = New-Object System.Drawing.Size(250, 22)
[void]$group.Controls.Add($nameLabel)

$nameBox = New-Object System.Windows.Forms.TextBox
$nameBox.Location = New-Object System.Drawing.Point(18, 56)
$nameBox.Size = New-Object System.Drawing.Size(260, 27)
$nameBox.Text = 'Новый профиль'
[void]$group.Controls.Add($nameBox)

$newButton = New-Object System.Windows.Forms.Button
$newButton.Text = 'Создать профиль'
$newButton.Location = New-Object System.Drawing.Point(18, 101)
$newButton.Size = New-Object System.Drawing.Size(260, 34)
[void]$group.Controls.Add($newButton)

$renameButton = New-Object System.Windows.Forms.Button
$renameButton.Text = 'Переименовать выбранный'
$renameButton.Location = New-Object System.Drawing.Point(18, 145)
$renameButton.Size = New-Object System.Drawing.Size(260, 34)
[void]$group.Controls.Add($renameButton)

$deleteButton = New-Object System.Windows.Forms.Button
$deleteButton.Text = 'Удалить профиль и его данные'
$deleteButton.Location = New-Object System.Drawing.Point(18, 189)
$deleteButton.Size = New-Object System.Drawing.Size(260, 34)
$deleteButton.ForeColor = [System.Drawing.Color]::FromArgb(170, 45, 55)
[void]$group.Controls.Add($deleteButton)

$launch = New-Object System.Windows.Forms.Button
$launch.Text = 'Запустить RustV Browser'
$launch.Location = New-Object System.Drawing.Point(26, 390)
$launch.Size = New-Object System.Drawing.Size(230, 36)
$launch.BackColor = [System.Drawing.Color]::FromArgb(87, 76, 190)
$launch.ForeColor = [System.Drawing.Color]::White
$launch.FlatStyle = 'Flat'
$launch.Enabled = $false
[void]$form.Controls.Add($launch)

$footer = New-Object System.Windows.Forms.Label
$footer.Text = 'Память: неактивные вкладки может выгружать RustV Memory Saver. Закреплённые вкладки и вкладки со звуком не затрагиваются.'
$footer.Location = New-Object System.Drawing.Point(270, 390)
$footer.Size = New-Object System.Drawing.Size(410, 40)
$footer.ForeColor = [System.Drawing.Color]::FromArgb(90, 98, 112)
$footer.Font = New-Object System.Drawing.Font('Segoe UI', 8.5)
[void]$form.Controls.Add($footer)

$script:SelectedProfilePath = $null

function Refresh-ProfileList {
    $list.Items.Clear()
    foreach ($item in $script:Profiles) {
        [void]$list.Items.Add([pscustomobject]@{
            Id = [string]$item.Id
            Name = [string]$item.Name
            Path = [string]$item.Path
            Display = [string]$item.Name
        })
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
Refresh-ProfileList

$list.add_SelectedIndexChanged({
    $launch.Enabled = ($list.SelectedIndex -ge 0)
    if ($list.SelectedItem) { $nameBox.Text = [string]$list.SelectedItem.Name }
})

$newButton.add_Click({
    $profileName = $nameBox.Text.Trim()
    if (!$profileName) { $profileName = 'Новый профиль' }
    if ($script:Profiles | Where-Object { [string]$_.Name -eq $profileName }) {
        [System.Windows.Forms.MessageBox]::Show('Профиль с таким названием уже существует.', 'RustV Browser', 'OK', 'Warning') | Out-Null
        return
    }
    try {
        $item = New-Profile $profileName
        $lastId = [string]$item.Id
        Refresh-ProfileList
        for ($i = 0; $i -lt $list.Items.Count; $i++) {
            if ($list.Items[$i].Id -eq $lastId) { $list.SelectedIndex = $i; break }
        }
    } catch {
        [System.Windows.Forms.MessageBox]::Show(("Не удалось создать профиль:" + [Environment]::NewLine + $_.Exception.Message), 'RustV Browser', 'OK', 'Error') | Out-Null
    }
})

$renameButton.add_Click({
    if (!$list.SelectedItem) { return }
    $profileName = $nameBox.Text.Trim()
    if (!$profileName) {
        [System.Windows.Forms.MessageBox]::Show('Введите название профиля.', 'RustV Browser', 'OK', 'Warning') | Out-Null
        return
    }
    $selectedId = [string]$list.SelectedItem.Id
    if ($script:Profiles | Where-Object { [string]$_.Id -ne $selectedId -and [string]$_.Name -eq $profileName }) {
        [System.Windows.Forms.MessageBox]::Show('Профиль с таким названием уже существует.', 'RustV Browser', 'OK', 'Warning') | Out-Null
        return
    }
    foreach ($item in $script:Profiles) {
        if ([string]$item.Id -eq $selectedId) { $item.Name = $profileName }
    }
    Save-Profiles
    $lastId = $selectedId
    Refresh-ProfileList
})

$deleteButton.add_Click({
    if (!$list.SelectedItem) { return }
    if ($script:Profiles.Count -le 1) {
        [System.Windows.Forms.MessageBox]::Show('Нельзя удалить последний профиль. Сначала создай другой.', 'RustV Browser', 'OK', 'Warning') | Out-Null
        return
    }
    $selectedId = [string]$list.SelectedItem.Id
    $selected = $script:Profiles | Where-Object { [string]$_.Id -eq $selectedId } | Select-Object -First 1
    $answer = [System.Windows.Forms.MessageBox]::Show(
        ("Удалить профиль '$($selected.Name)' вместе с его закладками, паролями, историей и другими данными?"),
        'RustV Browser', 'YesNo', 'Warning'
    )
    if ($answer -ne [System.Windows.Forms.DialogResult]::Yes) { return }

    $fullRoot = [IO.Path]::GetFullPath($ProfilesRoot).TrimEnd('\') + '\'
    $fullPath = [IO.Path]::GetFullPath([string]$selected.Path)
    if (!$fullPath.StartsWith($fullRoot, [StringComparison]::OrdinalIgnoreCase)) {
        [System.Windows.Forms.MessageBox]::Show('Путь профиля выходит за пределы папки RustV. Удаление отменено.', 'RustV Browser', 'OK', 'Error') | Out-Null
        return
    }
    try {
        Remove-Item -LiteralPath $fullPath -Recurse -Force
        $script:Profiles = @($script:Profiles | Where-Object { [string]$_.Id -ne $selectedId })
        Save-Profiles
        $lastId = [string]$script:Profiles[0].Id
        Refresh-ProfileList
    } catch {
        [System.Windows.Forms.MessageBox]::Show(("Не удалось удалить профиль:" + [Environment]::NewLine + $_.Exception.Message), 'RustV Browser', 'OK', 'Error') | Out-Null
    }
})

$launch.add_Click({
    if ($list.SelectedItem) {
        $selected = $script:Profiles | Where-Object { [string]$_.Id -eq [string]$list.SelectedItem.Id } | Select-Object -First 1
        if ($selected -and (Test-Path -LiteralPath ([string]$selected.Path) -PathType Container)) {
            $script:SelectedProfilePath = [string]$selected.Path
            [pscustomobject]@{ LastProfileId = [string]$selected.Id } |
                ConvertTo-Json | Set-Content -LiteralPath $SettingsFile -Encoding UTF8
            $form.Close()
        }
    }
})
$list.add_DoubleClick({ if ($list.SelectedIndex -ge 0) { $launch.PerformClick() } })
[void]$form.ShowDialog()

if ($script:SelectedProfilePath) {
    [Console]::Out.WriteLine($script:SelectedProfilePath)
    exit 0
}
exit 2
