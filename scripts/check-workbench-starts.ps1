# Starts the built Workbench and waits for its page to render. The window is a WPF
# host around WebView2: a wrong target framework or a component that throws builds
# cleanly and fails only here.
#   powershell -File scripts/check-workbench-starts.ps1 [-Configuration Release]
#
# The page is read through WebView2's debugging port. WebView2 ignores the environment
# variable that opens it when the process is elevated, as a CI runner's is, and reads
# machine policy instead -- set here on GitHub's throwaway runners only. On your own
# machine run this from an ordinary (not elevated) shell.
param([string]$Configuration = 'Debug', [int]$TimeoutSeconds = 60)
$ErrorActionPreference = 'Stop'

$bin = Join-Path $PSScriptRoot "../sdk/UAPS.Workbench/bin/$Configuration"
$exe = Get-ChildItem $bin -Recurse -Filter UAPS.Workbench.exe | Select-Object -First 1
if (-not $exe) { throw "UAPS.Workbench.exe is not under $bin -- build it first." }

$listener = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 0)
$listener.Start(); $port = $listener.LocalEndpoint.Port; $listener.Stop()
$arguments = "--remote-debugging-port=$port"
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $arguments
if ($env:GITHUB_ACTIONS -eq 'true') {
    $key = 'HKLM:\Software\Policies\Microsoft\Edge\WebView2\AdditionalBrowserArguments'
    New-Item $key -Force | Out-Null
    New-ItemProperty $key -Name UAPS.Workbench.exe -Value $arguments -Force | Out-Null
}

$app = Start-Process $exe.FullName -WorkingDirectory $exe.DirectoryName -PassThru
try {
    $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
    $text = ''
    while ((Get-Date) -lt $deadline) {
        if ($app.HasExited) { throw "The Workbench exited with code $($app.ExitCode) before its page rendered." }
        try {
            $page = (Invoke-RestMethod "http://127.0.0.1:$port/json") | Where-Object type -eq 'page' | Select-Object -First 1
            $socket = [Net.WebSockets.ClientWebSocket]::new()
            $none = [Threading.CancellationToken]::None
            [void]$socket.ConnectAsync($page.webSocketDebuggerUrl, $none).Wait(5000)
            # The main toolbar is rendered by the app's own page; the error bar is in the
            # document from the start and shown only when a component throws.
            $js = "document.querySelector('.header-actions button') ? (getComputedStyle(document.getElementById('blazor-error-ui')).display === 'none' ? 'ready' : 'error') : 'loading'"
            $ask = @{ id = 1; method = 'Runtime.evaluate'; params = @{ expression = $js } } | ConvertTo-Json -Compress -Depth 4
            [void]$socket.SendAsync([ArraySegment[byte]][Text.Encoding]::UTF8.GetBytes($ask), 'Text', $true, $none).Wait(5000)
            $buffer = [byte[]]::new(65536)
            $reply = $socket.ReceiveAsync([ArraySegment[byte]]$buffer, $none)
            if ($reply.Wait(5000)) {
                $text = ([Text.Encoding]::UTF8.GetString($buffer, 0, $reply.Result.Count) | ConvertFrom-Json).result.result.value
            }
            $socket.Dispose()
        } catch { $text = "no page yet: $($_.Exception.Message)" }
        if ($text -eq 'ready') { Write-Host 'The Workbench started and rendered its page.'; exit 0 }
        if ($text -eq 'error') { throw 'The Workbench shows its unhandled-error bar.' }
        Start-Sleep -Milliseconds 500
    }
    throw "The Workbench did not render its page in $TimeoutSeconds s (last: $text)."
} finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id }
}
