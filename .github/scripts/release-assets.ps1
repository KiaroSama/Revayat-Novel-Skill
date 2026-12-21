[CmdletBinding()]
param(
    [switch]$SelfTest,
    [switch]$ReleaseAbsent,
    [hashtable]$VerifiedDigests = @{},
    [object[]]$RemoteAssets = @()
)

function Get-ReleaseAssetDecision($absent, $expected, $actual) {
    if ($absent) {
        if ($actual.Count -eq 0) { return 'create' }
        return 'refuse'
    }
    if (!$expected.Count -or $actual.Count -ne $expected.Count) { return 'refuse' }
    $seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
    foreach ($asset in $actual) {
        if ($asset.name -cnotin $expected.Keys -or !$seen.Add($asset.name) -or $asset.state -cne 'uploaded' -or
            $asset.digest -cnotmatch '^sha256:[a-f0-9]{64}$' -or $asset.digest -cne $expected[$asset.name]) {
            return 'refuse'
        }
    }
    return 'reuse'
}

if ($SelfTest) {
    $checksum = 'sha256:' + ('a' * 64)
    $expected = @{ 'binary.exe' = $checksum; 'SHA256SUMS.txt' = $checksum }
    $binary = @{ name = 'binary.exe'; state = 'uploaded'; digest = $checksum }
    $manifest = @{ name = 'SHA256SUMS.txt'; state = 'uploaded'; digest = $checksum }
    $different = @{ name = 'SHA256SUMS.txt'; state = 'uploaded'; digest = ('sha256:' + ('b' * 64)) }
    $fixtures = @(
        @{ Decision = 'reuse'; Assets = @($binary, $manifest) }
        @{ Decision = 'refuse'; Assets = @($binary) }
        @{ Decision = 'refuse'; Assets = @($binary, $different) }
        @{ Decision = 'create'; Assets = @(); Absent = $true }
    )
    foreach ($fixture in $fixtures) {
        $decision = Get-ReleaseAssetDecision $fixture.Absent $expected $fixture.Assets
        if ($decision -cne $fixture.Decision) { throw "Unexpected release asset decision: $decision" }
    }
    if ((Get-ReleaseAssetDecision $false $expected @($binary, $binary)) -cne 'refuse' -or
        (Get-ReleaseAssetDecision $true $expected @($binary)) -cne 'refuse') {
        throw 'An ambiguous asset inventory permitted publication.'
    }
    '4 release asset cases passed. No replacements permitted.'
    return
}

Get-ReleaseAssetDecision $ReleaseAbsent $VerifiedDigests $RemoteAssets
