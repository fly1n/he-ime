$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
[Windows.Forms.Application]::EnableVisualStyles()

$directory = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'HeIME'
$extraPath = Join-Path $directory 'custom.dict.yaml'
$legacyPath = Join-Path $directory 'extra-codes.tsv'
$utf8 = [Text.UTF8Encoding]::new($false, $true)
$byteLimit = 256KB

function Read-CodeText([string]$Path) {
    if ((Get-Item -LiteralPath $Path).Length -gt $byteLimit) { throw '词库文件不能超过 256 KB。' }
    [IO.File]::ReadAllText($Path, $utf8)
}

function Read-CurrentCodes {
    if (Test-Path -LiteralPath $extraPath -PathType Leaf) {
        $rows = foreach ($line in ((Read-CodeText $extraPath) -split '\r\n|\n|\r')) {
            if ($line -match '^[^#\t]+\t[a-z;]{1,4}(\t.*)?$') { $line }
        }
        return (($rows -join "`n") + $(if ($rows) { "`n" } else { '' }))
    }
    if (Test-Path -LiteralPath $legacyPath -PathType Leaf) { return Read-CodeText $legacyPath }
    return ''
}

function ConvertTo-Codes([string]$Text) {
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    $rows = [Collections.Generic.List[string]]::new()
    $lineNumber = 0
    foreach ($raw in ($Text -split '\r\n|\n|\r')) {
        $lineNumber++
        $line = $raw.Trim().TrimStart([char]0xFEFF)
        if (!$line -or $line.StartsWith('#')) { continue }
        if ($line -cnotmatch '^(?<word>[^\t\p{Cc}]+?)[\t ]+(?<code>[a-z;]{1,4})$') {
            throw "第 $lineNumber 行格式有误。每行输入一个词和 1–4 位编码，用空格或 Tab 隔开。"
        }
        $word = $Matches.word.Trim()
        if (!$word -or $word.StartsWith('#')) { throw "第 $lineNumber 行没有有效词语。" }
        $row = "$word`t$($Matches.code)"
        if ($seen.Add($row)) { $rows.Add($row) }
    }
    if ($rows.Count -eq 0) { return '' }
    $result = ($rows -join "`n") + "`n"
    if ($utf8.GetByteCount($result) -gt $byteLimit) { throw '词库文件不能超过 256 KB。' }
    return $result
}

function Save-Codes([string]$Text) {
    [void][IO.Directory]::CreateDirectory($directory)
    # Only one editor may check for concurrent changes and replace the file at a time.
    $lockPath = Join-Path $directory 'editor.lock'
    $lock = [IO.File]::Open($lockPath, 'OpenOrCreate', 'ReadWrite', 'None')
    $temporary = Join-Path $directory ('.extra-codes-' + [Guid]::NewGuid() + '.tmp')
    try {
        if ((Read-CurrentCodes) -cne $script:loadedText) {
            throw '词库已在别处更新。请复制当前未保存的内容，再点「重新读取」后合并。'
        }
        $header = @('# Rime dictionary', '# encoding: utf-8', '# format: table', '---', 'name: heime-custom', 'version: "1.0"', 'sort: by_weight', '...') -join "`n"
        $rimeText = $header + "`n" + $Text
        [IO.File]::WriteAllText($temporary, $rimeText, $utf8)
        if ([IO.File]::Exists($extraPath)) {
            [IO.File]::Replace($temporary, $extraPath, [NullString]::Value)
        } else {
            [IO.File]::Move($temporary, $extraPath)
        }
        $script:loadedText = $Text
    } finally {
        $lock.Dispose()
        if ([IO.File]::Exists($temporary)) { [IO.File]::Delete($temporary) }
    }
}

$form = [Windows.Forms.Form]::new()
$form.Text = '鹤提示 · 自定义词库'
$form.StartPosition = 'CenterScreen'
$form.Size = [Drawing.Size]::new(610, 425)
$form.MinimumSize = [Drawing.Size]::new(500, 315)
$form.Font = [Drawing.Font]::new('Microsoft YaHei UI', 10)

$layout = [Windows.Forms.TableLayoutPanel]::new()
$layout.Dock = 'Fill'
$layout.Padding = [Windows.Forms.Padding]::new(14)
$layout.ColumnCount = 1
$layout.RowCount = 4
[void]$layout.RowStyles.Add([Windows.Forms.RowStyle]::new('AutoSize'))
[void]$layout.RowStyles.Add([Windows.Forms.RowStyle]::new('Percent', 100))
[void]$layout.RowStyles.Add([Windows.Forms.RowStyle]::new('AutoSize'))
[void]$layout.RowStyles.Add([Windows.Forms.RowStyle]::new('AutoSize'))
$form.Controls.Add($layout)

$instruction = [Windows.Forms.Label]::new()
$instruction.AutoSize = $true
$instruction.Text = '每行一个词和编码，用空格或 Tab 隔开，例如：升本 ugbf'
$instruction.Margin = [Windows.Forms.Padding]::new(3, 2, 3, 9)
$layout.Controls.Add($instruction, 0, 0)

$editor = [Windows.Forms.TextBox]::new()
$editor.Multiline = $true
$editor.AcceptsTab = $true
$editor.ScrollBars = 'Both'
$editor.WordWrap = $false
$editor.Dock = 'Fill'
$layout.Controls.Add($editor, 0, 1)

$buttons = [Windows.Forms.FlowLayoutPanel]::new()
$buttons.AutoSize = $true
$buttons.WrapContents = $false
$buttons.Dock = 'Fill'
$buttons.Margin = [Windows.Forms.Padding]::new(0, 6, 0, 3)
$layout.Controls.Add($buttons, 0, 2)

$save = [Windows.Forms.Button]::new()
$save.Text = '保存并加载'
$save.AutoSize = $true
$buttons.Controls.Add($save)
$import = [Windows.Forms.Button]::new()
$import.Text = '导入词库…'
$import.AutoSize = $true
$buttons.Controls.Add($import)
$reload = [Windows.Forms.Button]::new()
$reload.Text = '重新读取'
$reload.AutoSize = $true
$buttons.Controls.Add($reload)

$status = [Windows.Forms.Label]::new()
$status.AutoSize = $true
$status.Text = '自定义词会追加到内置词库，重码时按原来的方式选词。'
$layout.Controls.Add($status, 0, 3)

function Show-Codes([string]$Text) { $editor.Text = $Text -replace '(?<!\r)\n', "`r`n" }

$script:loadedText = Read-CurrentCodes
Show-Codes $script:loadedText
$save.Add_Click({
    try {
        $text = ConvertTo-Codes $editor.Text
        Save-Codes $text
        Show-Codes $text
        $status.Text = '已保存。切回要打字的应用，下一轮输入就会加载。'
    } catch { [void][Windows.Forms.MessageBox]::Show($form, $_.Exception.Message, '保存失败') }
})
$import.Add_Click({
    $dialog = [Windows.Forms.OpenFileDialog]::new()
    try {
        $dialog.Filter = '词库文件 (*.dict.yaml;*.yaml;*.txt;*.tsv)|*.dict.yaml;*.yaml;*.txt;*.tsv|所有文件 (*.*)|*.*'
        if ($dialog.ShowDialog($form) -eq 'OK') {
            $data = Read-CodeText $dialog.FileName
            Show-Codes (ConvertTo-Codes ($editor.Text + "`n" + $data))
            $status.Text = '导入内容已加入编辑区。点「保存并加载」后生效。'
        }
    } catch { [void][Windows.Forms.MessageBox]::Show($form, $_.Exception.Message, '导入失败') }
    finally { $dialog.Dispose() }
})
$reload.Add_Click({
    try {
        if ($editor.Text -cne ($script:loadedText -replace '(?<!\r)\n', "`r`n") -and
            [Windows.Forms.MessageBox]::Show($form, '要放弃未保存的修改吗？', '重新读取', 'YesNo', 'Question') -ne 'Yes') { return }
        $script:loadedText = Read-CurrentCodes
        Show-Codes $script:loadedText
        $status.Text = '已重新读取已保存的自定义词库。'
    } catch { [void][Windows.Forms.MessageBox]::Show($form, $_.Exception.Message, '读取失败') }
})
$form.Add_FormClosing({
    param($sender, $eventArgs)
    if ($editor.Text -cne ($script:loadedText -replace '(?<!\r)\n', "`r`n") -and
        [Windows.Forms.MessageBox]::Show($form, '要放弃未保存的修改吗？', '关闭词库', 'YesNo', 'Question') -ne 'Yes') {
        $eventArgs.Cancel = $true
    }
})

try { [void]$form.ShowDialog() } finally { $form.Dispose() }
