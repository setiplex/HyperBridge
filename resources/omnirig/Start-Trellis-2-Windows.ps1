$ErrorActionPreference = 'Stop'
$Root = Join-Path $env:LOCALAPPDATA 'HyperBridge\OmniRig\Trellis-2-Windows'
$Runtime = Join-Path $Root 'runtime'
$lanIp = Get-NetIPConfiguration | Where-Object { $_.IPv4DefaultGateway -and $_.IPv4Address } | Sort-Object InterfaceMetric | ForEach-Object { $_.IPv4Address.IPAddress } | Select-Object -First 1
if (-not $lanIp) { $lanIp = '127.0.0.1' }
$launcher = Get-ChildItem -LiteralPath $Runtime -Filter 'run-gradio.bat' -File -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $launcher) {
    Add-Type -AssemblyName PresentationFramework
    [System.Windows.MessageBox]::Show('The Trellis 2 runtime is incomplete. Run the Trellis 2 Windows OmniRig installation again.','Trellis 2 Windows','OK','Error') | Out-Null
    exit 1
}

$env:OPENCV_IO_ENABLE_OPENEXR = '1'
$python = Join-Path $Runtime 'code\venv\Scripts\python.exe'
$forest = Join-Path $Runtime 'code\assets\hdri\forest.exr'
$openExrMarker = Join-Path $Root 'opencv-openexr-ready.txt'
if ((Test-Path -LiteralPath $python) -and (Test-Path -LiteralPath $forest) -and -not (Test-Path -LiteralPath $openExrMarker)) {
    & $python -c "import cv2,sys; raise SystemExit(0 if cv2.imread(sys.argv[1],cv2.IMREAD_UNCHANGED) is not None else 1)" $forest
    if ($LASTEXITCODE -ne 0) {
        & $python -m pip uninstall -y opencv-python-headless
        if ($LASTEXITCODE -ne 0) { throw 'Could not remove the incompatible OpenCV runtime.' }
        & $python -m pip install --no-cache-dir opencv-contrib-python==4.12.0.88
        if ($LASTEXITCODE -ne 0) { throw 'Could not install the OpenEXR-compatible OpenCV runtime.' }
    }
    & $python -c "import cv2,sys; raise SystemExit(0 if cv2.imread(sys.argv[1],cv2.IMREAD_UNCHANGED) is not None else 1)" $forest
    if ($LASTEXITCODE -ne 0) { throw 'OpenCV still cannot load the Trellis 2 OpenEXR environment map.' }
    Set-Content -LiteralPath $openExrMarker -Value 'OpenEXR verified' -Encoding ASCII
}

function Find-TrellisWebAddress {
    foreach ($port in @(8080) + @(7860..7870)) {
        $client = [Net.Sockets.TcpClient]::new()
        try {
            $attempt = $client.BeginConnect('127.0.0.1', $port, $null, $null)
            if ($attempt.AsyncWaitHandle.WaitOne(150)) {
                $client.EndConnect($attempt)
                return "http://${lanIp}:$port"
            }
        } catch {} finally { $client.Dispose() }
    }
    return $null
}

$address = Find-TrellisWebAddress
if (-not $address) {
    $log = Join-Path $Root 'trellis-web.log'
    $arguments = '/d /c ""' + $launcher.FullName + '" --host ' + $lanIp + ' --port 8080 < nul > "' + $log + '" 2>&1"'
    $process = Start-Process -FilePath $env:ComSpec -ArgumentList $arguments -WorkingDirectory $launcher.DirectoryName -WindowStyle Hidden -PassThru
    for ($second = 0; $second -lt 1800; $second++) {
        Start-Sleep -Seconds 1
        $address = Find-TrellisWebAddress
        if ($address) { break }
        if ($process.HasExited) { break }
    }
}

if ($address) {
    Start-Process $address
    exit 0
}

Add-Type -AssemblyName PresentationFramework
$detail = if (Test-Path -LiteralPath $log) { (Get-Content -LiteralPath $log -Tail 12) -join [Environment]::NewLine } else { 'No startup log was created.' }
[System.Windows.MessageBox]::Show("Trellis 2 did not start its web interface.`n`n$detail`n`nLog: $log",'Trellis 2 Windows','OK','Error') | Out-Null
exit 1
