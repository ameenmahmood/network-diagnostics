param([string] $AlternateIPv4)

$ErrorActionPreference = 'Stop'
$destinations = @('192.0.2.1', '2001:db8::1')
$alternateAddress = $null
if ($PSBoundParameters.ContainsKey('AlternateIPv4')) {
    if (-not [ipaddress]::TryParse($AlternateIPv4, [ref]$alternateAddress) -or
        $alternateAddress.AddressFamily -ne [Net.Sockets.AddressFamily]::InterNetwork -or
        $alternateAddress.IPAddressToString -ne $AlternateIPv4 -or
        [ipaddress]::IsLoopback($alternateAddress) -or
        $alternateAddress.GetAddressBytes()[0] -eq 0 -or
        $alternateAddress.GetAddressBytes()[0] -ge 224 -or
        $AlternateIPv4 -in $destinations) {
        throw 'AlternateIPv4 must be a distinct, non-loopback unicast IPv4 literal.'
    }
    $destinations += $AlternateIPv4
}

$devToolsRoot = Join-Path $env:LOCALAPPDATA 'NetworkDiagnosticDev'
$executable = Join-Path $devToolsRoot 'target\debug\network-diagnostic.exe'
if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
    throw 'Build the debug CLI with tools/dev.ps1 build --workspace --locked first.'
}

$incomplete = $false
$ipv4DefaultIndex = $null
foreach ($destination in $destinations) {
    $isAlternate = $null -ne $alternateAddress -and $destination -eq $AlternateIPv4
    $label = if ($isAlternate) { 'alternate-ipv4' } else { $destination }
    try {
        $reference = @(Find-NetRoute -RemoteIPAddress $destination -WarningAction SilentlyContinue)
        $sources = @($reference | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetIPAddress' })
        $routes = @($reference | Where-Object { $_.CimClass.CimClassName -eq 'MSFT_NetRoute' })
        if ($sources.Count -ne 1 -or $routes.Count -ne 1) {
            throw 'Expected one source record and one route record.'
        }
    } catch {
        Write-Output "$label unavailable (Windows reference lookup)"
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
        $referenceSource = [ipaddress]::Parse($sources[0].IPAddress)
        $referenceHop = [ipaddress]::Parse($routes[0].NextHop)
        $referenceIndex = $routes[0].InterfaceIndex
        $referencePrefix = $routes[0].DestinationPrefix
        $sourceMatches = [ipaddress]::Parse($route.source).Equals($referenceSource)
        $nextHopMatches = [ipaddress]::Parse($route.next_hop).Equals($referenceHop)
        $indexMatches = $route.interface_index -gt 0 -and $route.interface_index -eq $referenceIndex
    } catch {
        Write-Output "$label unavailable (CLI discovery or route record)"
        $incomplete = $true
        continue
    }

    $routeMatches = $sourceMatches -and $nextHopMatches -and $indexMatches
    $defaultRoute = $referencePrefix -in @('0.0.0.0/0', '::/0')
    Write-Output ("{0} match={1} source={2} next_hop={3} interface_index={4} default_route={5}" -f
        $label, $routeMatches, $sourceMatches, $nextHopMatches, $indexMatches, $defaultRoute)
    $incomplete = $incomplete -or -not $routeMatches
    if ($destination -eq $destinations[0] -and $routeMatches -and $defaultRoute) {
        $ipv4DefaultIndex = $referenceIndex
    }
    if ($isAlternate) {
        $prefixParts = $referencePrefix -split '/', 2
        $prefixLength = 0
        $onLinkSubnet = [ipaddress]::Any.Equals($referenceHop) -and
            -not [ipaddress]::IsLoopback($referenceSource) -and
            -not $referenceSource.Equals($alternateAddress) -and
            [int]::TryParse($prefixParts[1], [ref]$prefixLength) -and
            $prefixLength -ge 1 -and $prefixLength -le 31
        $distinctInterface = $null -ne $ipv4DefaultIndex -and $referenceIndex -ne $ipv4DefaultIndex
        Write-Output ("{0} on_link_subnet={1} distinct_from_ipv4_default={2}" -f
            $label, $onLinkSubnet, $distinctInterface)
        $incomplete = $incomplete -or -not ($onLinkSubnet -and $distinctInterface)
    }
}

if ($incomplete) { exit 1 }
exit 0
