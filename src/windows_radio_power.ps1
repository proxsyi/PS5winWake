# The Rust wake process owns the lifetime of this helper via its stdin pipe.
# Keep the Bluetooth-only restoration logic separate from Windows bindings so
# ordinary and failed wake lifecycles can be tested without touching hardware.
function Invoke-Ps5RadioSession {
    param(
        [scriptblock]$GetState,
        [scriptblock]$SetState,
        [scriptblock]$WaitForRelease,
        [scriptblock]$EmitReady
    )
    $restoreOff = $false
    try {
        $prior = & $GetState
        if ($prior -eq 'Off') {
            # Arm before attempting the change, even if SetState fails midway.
            $restoreOff = $true
            & $SetState 'On'
            if ((& $GetState) -ne 'On') { throw 'Bluetooth did not become enabled.' }
        } elseif ($prior -ne 'On') {
            throw "Bluetooth is unavailable (state: $prior). Nothing was changed."
        }
        & $EmitReady $prior
        & $WaitForRelease
    } finally {
        if ($restoreOff) {
            & $SetState 'Off'
            if ((& $GetState) -ne 'Off') { throw 'Bluetooth could not be restored to Off.' }
        }
    }
    if ($restoreOff) { return 'OFF' }
    return 'UNCHANGED'
}

function Start-Ps5RadioSession {
    $ErrorActionPreference = 'Stop'
    $ProgressPreference = 'SilentlyContinue'
    $mutex = $null
    $ownsMutex = $false
    try {
        # Serialize across Windows sessions, not just one console. Keep the
        # lock until address restoration has finished and power is restored.
        $mutex = [System.Threading.Mutex]::new($false, 'Global\PS5winWake-RadioSession-v1')
        try {
            $ownsMutex = $mutex.WaitOne(0)
        } catch [System.Threading.AbandonedMutexException] {
            $ownsMutex = $true
            throw 'A previous wake helper was terminated unexpectedly; check Bluetooth before retrying.'
        }
        if (-not $ownsMutex) { throw 'Another PS5 wake attempt is already running.' }

        Add-Type -AssemblyName System.Runtime.WindowsRuntime
        $null = [Windows.Devices.Radios.Radio, Windows.System.Devices, ContentType=WindowsRuntime]
        $null = [Windows.Devices.Radios.RadioState, Windows.System.Devices, ContentType=WindowsRuntime]
        $null = [Windows.Devices.Radios.RadioAccessStatus, Windows.System.Devices, ContentType=WindowsRuntime]
        $asTask = [System.WindowsRuntimeSystemExtensions].GetMethods() |
            Where-Object {
                $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and
                $_.GetParameters().Count -eq 1 -and $_.GetGenericArguments().Count -eq 1
            } | Select-Object -First 1
        if (-not $asTask) { throw 'Windows radio API bridge is unavailable.' }
        function Wait-Ps5RadioResult($operation, [type]$resultType) {
            $task = $asTask.MakeGenericMethod($resultType).Invoke($null, @($operation))
            if (-not $task.Wait(10000)) {
                try { $operation.Cancel() } catch {}
                try { $null = $task.Wait(3000) } catch {}
                throw 'Windows radio API timed out.'
            }
            return $task.GetAwaiter().GetResult()
        }
        $all = @(Wait-Ps5RadioResult ([Windows.Devices.Radios.Radio]::GetRadiosAsync()) ([System.Collections.Generic.IReadOnlyList[Windows.Devices.Radios.Radio]]))
        $radios = @($all | Where-Object { $_.Kind -eq 'Bluetooth' })
        if ($radios.Count -ne 1) { throw 'Expected exactly one Bluetooth radio; no power state was changed.' }
        $radio = $radios[0]
        function Set-Ps5RadioState([string]$state) {
            if ($radio.State.ToString() -ne $state) {
                $desired = [System.Enum]::Parse([Windows.Devices.Radios.RadioState], $state)
                $result = Wait-Ps5RadioResult ($radio.SetStateAsync($desired)) ([Windows.Devices.Radios.RadioAccessStatus])
                if ($result.ToString() -ne 'Allowed') { throw "Windows refused to set Bluetooth $state (status: $result)." }
            }
            $deadline = [DateTime]::UtcNow.AddSeconds(5)
            while ($radio.State.ToString() -ne $state -and [DateTime]::UtcNow -lt $deadline) {
                Start-Sleep -Milliseconds 100
            }
            if ($radio.State.ToString() -ne $state) { throw "Bluetooth did not reach $state." }
        }
        $restored = Invoke-Ps5RadioSession {
            $radio.State.ToString()
        } {
            param($state)
            Set-Ps5RadioState $state
        } {
            # A normal release or EOF from a terminated parent closes the
            # session. The hidden helper has no parent-console kill event.
            $null = [Console]::In.ReadLine()
        } {
            param($prior)
            [Console]::WriteLine("READY:$prior")
            [Console]::Out.Flush()
        }
        [Console]::WriteLine("FINISHED:$restored")
        [Console]::Out.Flush()
        return 0
    } catch {
        [Console]::WriteLine("ERROR:$($_.Exception.Message)")
        [Console]::Out.Flush()
        return 1
    } finally {
        if ($ownsMutex) { $mutex.ReleaseMutex() }
        if ($null -ne $mutex) { $mutex.Dispose() }
    }
}
