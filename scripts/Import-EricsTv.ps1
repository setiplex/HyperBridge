param([Parameter(Mandatory=$true)][string]$Adb,[Parameter(Mandatory=$true)][string]$Target,[Parameter(Mandatory=$true)][string]$Preset,[Parameter(Mandatory=$true)][string]$Backup)
$ErrorActionPreference = 'Stop'
$serial = "$($Target):5555"
$package = 'com.spocky.projengmenu'
function Run-Adb([string[]]$Arguments) {
    $ErrorActionPreference = 'Continue'
    $output = & $Adb -s $serial @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { throw "ADB failed: $($output -join ' ')" }
    return ($output -join "`n")
}
function Read-Screen {
    $result = Run-Adb @('shell','uiautomator','dump','/sdcard/hyperbridge-import.xml')
    if ($result -notmatch 'dumped to:') { throw 'Projectivy did not provide a readable screen. No success was reported.' }
    [xml]$doc = Run-Adb @('shell','cat','/sdcard/hyperbridge-import.xml')
    return ,$doc
}
function Get-Bounds($Node) {
    return ,@([regex]::Matches($Node.bounds,'\d+') | ForEach-Object { [int]$_.Value })
}
try {
    $config = Get-Content -LiteralPath $Preset -Raw | ConvertFrom-Json
    if (-not (Test-Path -LiteralPath $Backup -PathType Leaf)) { throw 'The bundled Projectivy preset is missing.' }
    Write-Output 'Checking the native Projectivy preset requirements.'
    if ((Run-Adb @('get-state')).Trim() -ne 'device') { throw 'Authorize the Fire TV ADB connection first.' }
    if ((Run-Adb @('shell','getprop','ro.product.manufacturer')).Trim() -ne 'Amazon') { throw 'The target is not an Amazon Fire TV.' }
    if ((Run-Adb @('shell','dumpsys','package',$package)) -notmatch 'versionName=4\.74(?:\s|$)') { throw 'This exported preset is tested with Projectivy 4.74. No settings were changed.' }
    $packages = (Run-Adb @('shell','pm','list','packages')) -split '\r?\n'
    $missing = @($config.tiles | Where-Object { "package:$($_.package)" -notin $packages } | ForEach-Object {$_.name})
    if ($missing.Count) { throw "Install these apps from the Fire TV Appstore first: $($missing -join ', '). No settings were changed." }
    $remote = '/sdcard/Download/hyperbridge-erics-tv.plbackup'
    Write-Output 'Sending the saved Eric''s TV preset to Projectivy.'
    $null = Run-Adb @('push',$Backup,$remote)
    $launch = Run-Adb @('shell','am','start','-W','-a','android.intent.action.VIEW','-d',"file://$remote",'-n',"$package/.ui.launcherActivities.ImportSettingsActivity")
    if ($launch -match '(?im)^Error') { throw $launch }
    # Only the documented native restore confirmation is acknowledged; no settings menus are navigated.
    $doc = Read-Screen
    if (-not $doc.SelectSingleNode("//node[@package='$package']") -or -not $doc.SelectSingleNode("//node[@text='Restore backup']")) {
        throw 'Projectivy did not open its native Restore backup confirmation. The update has not been marked successful.'
    }
    $confirm = $doc.SelectSingleNode("//node[@text='OK' and @enabled='true']")
    if (-not $confirm) { throw 'The native restore confirmation has no enabled OK control.' }
    $b = Get-Bounds $confirm
    if ($b.Count -ne 4) { throw 'The native confirmation has invalid bounds.' }
    Write-Output 'Applying the saved layout and minimum focus zoom.'
    $null = Run-Adb @('shell','input','tap',"$([int](($b[0]+$b[2])/2))","$([int](($b[1]+$b[3])/2))")
    Start-Sleep -Milliseconds 1500
    $null = Run-Adb @('shell','am','start','-n',"$package/.ui.home.MainActivity")
    $verified = $false
    for ($attempt=0; $attempt -lt 5; $attempt++) {
        $doc = Read-Screen
        $nodes = @($doc.SelectNodes('//node'))
        $first = $nodes | Where-Object { $_.'content-desc' -ceq 'YouTube' -and $_.focused -eq 'true' } | Select-Object -First 1
        $heading = $nodes | Where-Object { $_.text -ceq $config.title } | Select-Object -First 1
        if ($first -and $heading) {
            $cards = @($first.ParentNode.SelectNodes('.//node') | Where-Object { $_.'content-desc' -in @($config.tiles.labels) })
            $expected = @($config.tiles)
            if ($cards.Count -eq $expected.Count) {
                $valid = $true
                $reference = Get-Bounds $first
                for ($i=0; $i -lt $cards.Count; $i++) {
                    $bounds = Get-Bounds $cards[$i]
                    if ($cards[$i].'content-desc' -notin $expected[$i].labels -or $bounds.Count -ne 4 -or
                        [Math]::Abs(($bounds[2]-$bounds[0])-($reference[2]-$reference[0])) -gt 2) { $valid=$false }
                    if ($i -gt 0 -and $bounds[0] -lt (Get-Bounds $cards[$i-1])[2]) { $valid=$false }
                }
                if ($valid) { $verified=$true; break }
            }
        }
        Start-Sleep -Milliseconds 700
    }
    if (-not $verified) { throw 'Native import was requested, but the five-tile order and reduced zoom could not be verified. No success was reported.' }
    Write-Output ('RESULT:' + (@{applied=$true; title=$config.title; revision=$config.revision; installed=@($config.tiles.name); missing=@(); method='native-import'; focusedCardSize='minimum'} | ConvertTo-Json -Compress))
} catch {
    Write-Output ('ERROR:' + $_.Exception.Message)
    exit 1
}
