param([Parameter(Mandatory=$true)][string]$Adb, [Parameter(Mandatory=$true)][string]$Target, [Parameter(Mandatory=$true)][string]$Preset)
$ErrorActionPreference = 'Stop'
$serial = "$($Target):5555"
$config = Get-Content -LiteralPath $Preset -Raw | ConvertFrom-Json
$package = 'com.spocky.projengmenu'
$dump = '/sdcard/hyperbridge-projectivy.xml'
function Adb-Run([string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'
    $result = & $Adb -s $serial @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "ADB failed: $($result -join ' ')" }
    return ($result -join "`n")
}
function Key([int]$Code) { $null = Adb-Run @('shell','input','keyevent',"$Code") }
function Snapshot {
    for ($attempt=0; $attempt -lt 3; $attempt++) {
        $result = Adb-Run @('shell','uiautomator','dump',$dump)
        if ($result -notmatch 'dumped to:') { continue }
        [xml]$doc = Adb-Run @('shell','cat',$dump)
        if ($doc.SelectNodes('//node').Count -gt 0) {
            if (-not $doc.SelectSingleNode("//node[@package='$package']")) { throw 'Projectivy is no longer on screen. Apply stopped without pressing buttons in another app.' }
            return ,$doc
        }
    }
    throw 'Projectivy did not provide a readable screen. Apply again after its current dialog closes.'
}
function Bounds($Node) {
    $values = [regex]::Matches($Node.bounds,'\d+') | ForEach-Object { [int]$_.Value }
    if ($values.Count -ne 4) { throw 'Projectivy returned invalid screen bounds.' }
    return ,$values
}
function Tap($Node) {
    $b = Bounds $Node
    if (($b[2]-$b[0]) -lt 1 -or ($b[3]-$b[1]) -lt 10) { throw 'The requested control is not fully visible.' }
    $null = Adb-Run @('shell','input','tap',"$([int](($b[0]+$b[2])/2))","$([int](($b[1]+$b[3])/2))")
}
function Row($Node) {
    while ($Node -and $Node.Name -eq 'node') {
        if ($Node.clickable -eq 'true') { return $Node }
        $Node = $Node.ParentNode
    }
    return $null
}
function Find-Label($Doc,[string]$Label) {
    foreach ($node in $Doc.SelectNodes('//node')) {
        # Projectivy appends an object-replacement icon to hidden category titles.
        $text = ([string]$node.text).Replace([string][char]0xfffc, '').Trim()
        if (($text -ceq $Label -or $node.'content-desc' -ceq $Label) -and (Row $node)) { return $node }
    }
    return $null
}
function Scroll($Doc,[bool]$Down) {
    $menu = @($Doc.SelectNodes("//node[@scrollable='true']")) | Select-Object -Last 1
    if (-not $menu) { return $false }
    $b = Bounds $menu
    $x = [int](($b[0]+$b[2])/2); $top = [int]($b[1]+($b[3]-$b[1])*0.2); $bottom = [int]($b[1]+($b[3]-$b[1])*0.8)
    if ($Down) { $from=$bottom; $to=$top } else { $from=$top; $to=$bottom }
    $null = Adb-Run @('shell','input','swipe',"$x","$from","$x","$to",'350')
    return $true
}
function Locate([string]$Label,[switch]$Optional) {
    foreach ($down in @($true,$false)) {
        $previous = ''
        for ($i=0; $i -lt 15; $i++) {
            $doc = Snapshot
            $node = Find-Label $doc $Label
            if ($node) { return $node }
            $signature = ($doc.SelectNodes('//node') | ForEach-Object { $_.text }) -join '|'
            if ($signature -eq $previous) { break }
            $previous = $signature
            if (-not (Scroll $doc $down)) { break }
        }
    }
    if ($Optional) { return $null }
    throw "Projectivy control '$Label' was not found. No guessed button was pressed."
}
function Choose([string]$Label) { Tap (Locate $Label) }
function Toggle([string]$Label,[bool]$Enabled) {
    $node = Locate $Label
    $check = (Row $node).SelectSingleNode(".//node[@checkable='true']")
    if (-not $check) { throw "Projectivy '$Label' is not a toggle." }
    if (($check.checked -eq 'true') -ne $Enabled) { Tap $node }
}
function Back-ToHome {
    for ($i=0; $i -lt 8; $i++) {
        $doc = Snapshot
        if ($doc.SelectSingleNode("//node[@content-desc='Navigation menu']") -and -not $doc.SelectSingleNode("//node[contains(@resource-id,'guidedactions_item')]")) { return }
        Key 4
    }
    throw 'Could not return to the Projectivy home screen.'
}
function Categories {
    Back-ToHome
    Choose 'Settings'
    Choose 'Edit categories'
}
function Set-MinimumFocus {
    Back-ToHome
    Choose 'Settings'
    Choose 'Projectivy settings'
    Choose 'Appearance'
    Choose 'Cards'
    Choose 'Focused card'
    Choose 'Focused card size'
    # Four positions in the supported 4.74 slider. Repeated left is idempotent.
    Key 21
    Key 21
    Key 21
    Key 21
    Back-ToHome
}
function App-Rows($Doc) {
    foreach ($checkbox in $Doc.SelectNodes("//node[@checkable='true']")) {
        $row = Row $checkbox
        if (-not $row) { continue }
        $label = $row.SelectSingleNode(".//node[@resource-id='android:id/title']")
        if ($label -and $label.text) { [pscustomobject]@{Label=[string]$label.text; Node=$label; Checked=($checkbox.checked -eq 'true')} }
    }
}
function Scan-Apps([bool]$Clear) {
    $found = @{}
    foreach ($down in @($false,$true)) {
        $previous = ''
        for ($i=0; $i -lt 30; $i++) {
            $doc = Snapshot
            $rows = @(App-Rows $doc)
            foreach ($item in $rows) { $found[$item.Label] = $item.Label }
            if ($Clear) {
                $selected = $rows | Where-Object Checked | Select-Object -First 1
                if ($selected) { Tap $selected.Node; $i--; continue }
            }
            $signature = ($rows.Label -join '|')
            if ($signature -eq $previous) { break }
            $previous = $signature
            if (-not (Scroll $doc $down)) { break }
        }
    }
    return $found
}
try {
    Write-Output 'Checking Fire TV and Projectivy.'
    if ((Adb-Run @('get-state')).Trim() -ne 'device') { throw 'Authorize the Fire TV ADB connection first.' }
    if ((Adb-Run @('shell','getprop','ro.product.manufacturer')).Trim() -ne 'Amazon') { throw 'The target is not an Amazon Fire TV.' }
    $version = Adb-Run @('shell','dumpsys','package',$package)
    if ($version -notmatch 'versionName=4\.74(?:\s|$)') { throw 'This preset currently supports Projectivy 4.74. Install that version before applying it.' }
    $null = Adb-Run @('shell','am','start','-n',"$package/.ui.home.MainActivity")
    $doc = Snapshot
    if ($doc.SelectSingleNode("//node[@resource-id='com.spocky.projengmenu:id/onboarding_fragment']")) { throw 'Finish Projectivy first-run welcome screens once, then Apply Eric''s TV again. No app selection is required.' }
    Categories
    if (-not (Locate $config.title -Optional)) {
        # Fire TV's IME does not expose its Next button to UIAutomator.
        # Limit creation to the verified keyboard/display combination; never guess on other devices.
        $sizes = [regex]::Matches((Adb-Run @('shell','wm','size')), '(?:Physical|Override) size: (\d+x\d+)')
        if ($sizes.Count -eq 0 -or $sizes[$sizes.Count-1].Groups[1].Value -ne '1920x1080' -or (Adb-Run @('shell','ime','list','-s')) -notmatch 'com.amazon.tv.ime/.FireTVIME') {
            throw 'Automatic category creation requires the supported 1080p Fire TV keyboard. No category was created.'
        }
        Write-Output 'Creating the Eric''s TV category.'
        Choose 'New category'
        Choose 'Title'
        $doc = Snapshot
        $edit = $doc.SelectSingleNode("//node[@class='android.widget.EditText' and @focused='true']")
        if (-not $edit) { throw 'Projectivy did not open its category title field.' }
        Key 123
        foreach ($char in ([string]$edit.text).ToCharArray()) { Key 67 }
        $null = Adb-Run @('shell','input','text','Eric')
        Key 75
        $null = Adb-Run @('shell','input','text','s%sTV')
        $doc = Snapshot
        if (-not $doc.SelectSingleNode("//node[@class='android.widget.EditText']").text.Equals($config.title)) { throw 'The category title could not be entered.' }
        $null = Adb-Run @('shell','input','tap','995','678')
        $doc = Snapshot
        if (-not (Find-Label $doc 'Title')) { throw 'Projectivy did not save the category title.' }
        Key 4
    }
    Write-Output 'Configuring the native Projectivy row.'
    Choose $config.title
    Toggle 'Visible' $true
    Toggle 'Grid' $false
    Toggle 'Sliding row' $false
    Toggle 'Show title' $true
    Choose 'Size'
    for ($i=0; $i -lt 8; $i++) {
        $node = Locate 'Size'
        $value = (Row $node).SelectSingleNode(".//node[@resource-id='android:id/summary']").text
        if ($value -eq 'M') { break }
        if ($value -in @('XS','S')) { Key 22 } else { Key 21 }
    }
    Choose 'Sort'
    Choose 'Custom'
    Choose 'Set as default'
    Choose 'Manage apps'
    Write-Output 'Reading installed apps and applying the predetermined order.'
    $available = Scan-Apps $false
    $chosen = @(); $missing = @()
    foreach ($tile in $config.tiles) {
        $label = @($tile.labels | Where-Object { $available.ContainsKey($_) }) | Select-Object -First 1
        if ($label) { $chosen += $available[$label] } else { $missing += $tile.name }
    }
    if ($chosen.Count -eq 0) { throw 'None of the preset streaming apps are installed. The existing category apps were left unchanged.' }
    $null = Scan-Apps $true
    foreach ($label in $chosen) {
        Write-Output "Adding $label."
        Toggle $label $true
    }
    Key 4
    Back-ToHome
    # Verify the native row, rather than treating successful key delivery as success.
    $doc = Snapshot
    $heading = $doc.SelectNodes('//node') | Where-Object { $_.text -ceq $config.title } | Select-Object -First 1
    if (-not $heading) { throw 'The Eric''s TV row is not visible after applying it.' }
    $first = $doc.SelectNodes('//node') | Where-Object { $_.'content-desc' -ceq $chosen[0] } | Select-Object -First 1
    if (-not $first) { throw 'The first streaming tile could not be verified.' }
    $row = $first.ParentNode
    $order = @($row.SelectNodes('.//node') | Where-Object { $_.'content-desc' -in $chosen } | ForEach-Object { $_.'content-desc' })
    if (($order -join '|') -ne ($chosen -join '|')) { throw 'Projectivy did not show the expected app order. Existing categories were not hidden.' }
    Write-Output 'Verified streaming app order. Hiding the stock utility rows.'
    Categories
    foreach ($name in @('TV Apps','Mobile Apps','Settings','Display','Applications','System','About')) {
        Choose $name
        Toggle 'Visible' $false
        Key 4
    }
    Back-ToHome
    Choose 'Settings'
    Choose 'Edit channels'
    Choose 'Watch Next'
    Toggle 'Visible' $false
    Back-ToHome
    Write-Output 'Applying minimum focus zoom.'
    Set-MinimumFocus
    $doc = Snapshot
    $focused = $doc.SelectNodes('//node') | Where-Object { $_.'content-desc' -eq $chosen[0] -and $_.focused -eq 'true' } | Select-Object -First 1
    if ($chosen.Count -gt 1) {
        $neighbor = $doc.SelectNodes('//node') | Where-Object { $_.'content-desc' -eq $chosen[1] } | Select-Object -First 1
        if (-not $focused -or -not $neighbor) { throw 'Could not verify minimum focus zoom on the home screen.' }
        $a = Bounds $focused; $b = Bounds $neighbor
        if ([Math]::Abs(($a[2]-$a[0])-($b[2]-$b[0])) -gt 2 -or $a[2] -gt $b[0]) { throw 'The selected tile is still enlarged or overlapping. No success was reported.' }
    }
    $result = @{ applied=$true; title=$config.title; installed=$chosen; missing=$missing; settings='Projectivy native Settings control'; revision=$config.revision }
    Write-Output ('RESULT:' + ($result | ConvertTo-Json -Compress))
} catch {
    Write-Output ('ERROR:' + $_.Exception.Message)
    exit 1
}
