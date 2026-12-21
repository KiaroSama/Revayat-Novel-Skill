[CmdletBinding()]
param(
    [switch]$SelfTest,
    [switch]$RepositoryVisible,
    [switch]$VerifiedAbsent,
    [int]$HttpStatus,
    [string]$ExpectedTag,
    [object]$Release
)

function Get-ReleaseLookupDecision($visible, $absent, $status, $expected, $returned) {
    if (!$visible -or !$expected) { return 'indeterminate' }
    if ($status -eq 404 -and $absent) { return 'absent' }
    if ($status -ne 200 -or !$returned.tag_name) { return 'indeterminate' }
    if ($returned.tag_name -cne $expected) { return 'mismatched' }
    if ($returned.id -lt 1 -or $returned.draft -isnot [bool] -or $returned.draft -or
        $returned.prerelease -isnot [bool] -or $returned.prerelease) {
        return 'indeterminate'
    }
    return 'present'
}

if ($SelfTest) {
    $fixtureTag = '9.8.7'
    $stable = @{ tag_name = $fixtureTag; id = 1; draft = $false; prerelease = $false }
    $fixtures = @(
        @{ Decision = 'present'; Visible = $true; Status = 200; Returned = $stable }
        @{ Decision = 'absent'; Visible = $true; Absent = $true; Status = 404 }
        @{ Decision = 'indeterminate'; Visible = $true; Status = 403 }
        @{ Decision = 'mismatched'; Visible = $true; Status = 200; Returned = @{ tag_name = '9.8.6' } }
    )
    foreach ($fixture in $fixtures) {
        $decision = Get-ReleaseLookupDecision $fixture.Visible $fixture.Absent $fixture.Status $fixtureTag $fixture.Returned
        if ($decision -cne $fixture.Decision) { throw "Unexpected release lookup decision: $decision" }
    }
    foreach ($property in 'draft', 'prerelease') {
        foreach ($value in $true, $null, 'false') {
            $other = $stable.Clone()
            $other[$property] = $value
            if ((Get-ReleaseLookupDecision $true $false 200 $fixtureTag $other) -cne 'indeterminate') {
                throw "Unverified release flag accepted: $property"
            }
        }
    }
    foreach ($status in 0, 401, 404, 429, 500) {
        if ((Get-ReleaseLookupDecision $true $false $status $fixtureTag '') -cne 'indeterminate') {
            throw "Unverified HTTP $status permitted a release decision."
        }
    }
    if ((Get-ReleaseLookupDecision $false $true 404 $fixtureTag '') -cne 'indeterminate') {
        throw 'A hidden repository permitted a release decision.'
    }
    'Release lookup checks passed, including draft and prerelease refusal.'
    return
}

Get-ReleaseLookupDecision $RepositoryVisible $VerifiedAbsent $HttpStatus $ExpectedTag $Release
