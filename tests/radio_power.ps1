# Runs the same embedded radio lifecycle with a fake adapter. No Windows
# radio APIs, HCI commands, or PS5 traffic are involved in these tests.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\src\windows_radio_power.ps1')

function Assert-Condition($condition, [string]$description) {
    if (-not $condition) { throw $description }
}

# Normal Off -> On -> wake -> Off.
$fixture = @{ State = 'Off'; Changes = @(); Ready = ''; DuringWake = '' }
$result = Invoke-Ps5RadioSession {
    $fixture.State
} {
    param($state)
    $fixture.Changes += $state
    $fixture.State = $state
} {
    $fixture.DuringWake = $fixture.State
} {
    param($prior)
    $fixture.Ready = $prior
}
Assert-Condition ($fixture.Ready -eq 'Off' -and $fixture.DuringWake -eq 'On' -and
    $fixture.State -eq 'Off' -and ($fixture.Changes -join ',') -eq 'On,Off' -and $result -eq 'OFF') 'Normal wake lifecycle failed.'
Write-Output 'PASS: initially Off is enabled during the wake and restored afterward.'

# A failure after the radio turns on still restores Off before returning.
$fixture = @{ State = 'Off'; Changes = @(); Ready = $false }
$caught = $false
try {
    Invoke-Ps5RadioSession {
        $fixture.State
    } {
        param($state)
        $fixture.State = $state
        $fixture.Changes += $state
        if ($state -eq 'On') { throw 'simulated mid-enable failure' }
    } {
        throw 'wake should not have run'
    } {
        $fixture.Ready = $true
    }
} catch {
    $caught = ($_.Exception.Message -eq 'simulated mid-enable failure')
}
Assert-Condition ($caught -and -not $fixture.Ready -and $fixture.State -eq 'Off' -and
    ($fixture.Changes -join ',') -eq 'On,Off') 'Failed enable did not restore the initial state.'
Write-Output 'PASS: failure after enabling restores Off and never starts the wake.'
