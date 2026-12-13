$ErrorActionPreference = 'Stop'
$devToolsRoot = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev'
$executable = Join-Path $devToolsRoot 'target\debug\network-diagnostic.exe'
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw 'Build the debug CLI with tools/dev.ps1 build --workspace --locked first.'
}

$incomplete = $false
foreach ($destination in @('192.0.2.1', '2001:db8::1')) {
    try {
        $reference = @(Find-NetRoute -RemoteIPAddress $destination -WarningAction SilentlyContinue)
        $sources = @($reference | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetIPAddress' })
        $routes = @($reference | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetRoute' })
        if ($sources.Count -ne 1 -or $routes.Count -ne 1) {
            throw 'Expected one source record and one route record.'
        }
    } catch {
        Write-Output "$destination unavailable (Windows reference lookup)"
        $incomplete = $true
        continue
    }

    try {
        $start = [Diagnostics.ProcessStartInfo]::new()
        $start.FileName = $executable
        $start.Arguments = "discover --for-target $destination"
        $start.UseShellExecute = $false
        $start.RedirectStandardOutput = $true
        $start.RedirectStandardError = $true
        $process = [Diagnostics.Process]::Start($start)
        try {
            # Read both streams concurrently; keep adapter records and error details private.
            $stdout = $process.StandardOutput.ReadToEndAsync()
            $stderr = $process.StandardError.ReadToEndAsync()
            $process.WaitForExit()
            $output = $stdout.GetAwaiter().GetResult()
            $null = $stderr.GetAwaiter().GetResult()
            if ($process.ExitCode -ne 0) {
                throw 'CLI discovery failed.'
            }
        } finally {
            $process.Dispose()
        }

        # The route is the final top-level object after the pretty-printed inventory.
        $routeDocument = [regex]::Match($output, '(?ms)^\{.*\}\s*\z')
        if (-not $routeDocument.Success) {
            throw 'CLI route document missing.'
        }
        $route = ConvertFrom-Json -InputObject $routeDocument.Value
        $sourceMatches = [ipaddress]::Parse($route.source).Equals([ipaddress]::Parse($sources[0].IPAddress))
        $nextHopMatches = [ipaddress]::Parse($route.next_hop).Equals([ipaddress]::Parse($routes[0].NextHop))
        $indexMatches = $route.interface_index -gt 0 -and $route.interface_index -eq $routes[0].InterfaceIndex
    } catch {
        Write-Output "$destination unavailable (CLI discovery or route record)"
        $incomplete = $true
        continue
    }

    $routeMatches = $sourceMatches -and $nextHopMatches -and $indexMatches
    $defaultRoute = $routes[0].DestinationPrefix -in @('0.0.0.0/0', '::/0')
    Write-Output ("{0} match={1} source={2} next_hop={3} interface_index={4} default_route={5}" -f
        $destination, $routeMatches, $sourceMatches, $nextHopMatches, $indexMatches, $defaultRoute)
    $incomplete = $incomplete -or -not $routeMatches
}

if ($incomplete) { exit 1 }
exit 0
