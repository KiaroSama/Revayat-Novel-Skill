[CmdletBinding()]
param(
    [switch]$SelfTest,
    [switch]$RepositoryVisible,
    [switch]$VerifiedAbsent,
    [int]$HttpStatus,
    [string]$ExpectedTag,
    [string]$ReturnedTag
)

function Get-ReleaseLookupDecision($visible, $absent, $status, $expected, $returned) {
    if (!$visible -or !$expected) { return 'indeterminate' }
    if ($status -eq 404 -and $absent) { return 'absent' }
    if ($status -ne 200 -or !$returned) { return 'indeterminate' }
    if ($returned -cne $expected) { return 'mismatched' }
    return 'present'
}

if ($SelfTest) {
    $fixtureTag = '9.8.7'
    $fixtures = @(
        @{ Decision = 'present'; Visible = $true; Status = 200; Returned = $fixtureTag }
        @{ Decision = 'absent'; Visible = $true; Absent = $true; Status = 404 }
        @{ Decision = 'indeterminate'; Visible = $true; Status = 403 }
        @{ Decision = 'mismatched'; Visible = $true; Status = 200; Returned = '9.8.6' }
    )
    foreach ($fixture in $fixtures) {
        $decision = Get-ReleaseLookupDecision $fixture.Visible $fixture.Absent $fixture.Status $fixtureTag $fixture.Returned
        if ($decision -cne $fixture.Decision) { throw "Unexpected release lookup decision: $decision" }
    }
    foreach ($status in 0, 401, 404, 429, 500) {
        if ((Get-ReleaseLookupDecision $true $false $status $fixtureTag '') -cne 'indeterminate') {
            throw "Unverified HTTP $status permitted a release decision."
        }
    }
    if ((Get-ReleaseLookupDecision $false $true 404 $fixtureTag '') -cne 'indeterminate') {
        throw 'A hidden repository permitted a release decision.'
    }
    '4 release lookup cases passed.'
    return
}

Get-ReleaseLookupDecision $RepositoryVisible $VerifiedAbsent $HttpStatus $ExpectedTag $ReturnedTag
