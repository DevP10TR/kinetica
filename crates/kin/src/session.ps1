Remove-Item Env:KIN_PS
$global:__k = @{}
$__k.p = New-Object IO.Pipes.NamedPipeServerStream('@NAME@', 'InOut')
$__k.p.WaitForConnection()
$__k.r = New-Object IO.StreamReader($__k.p)
$__k.w = New-Object IO.StreamWriter($__k.p)
$__k.u = New-Object Text.UTF8Encoding($false)
# While nothing runs here, ctrl+c is meant for some other program.
$__k.c = [object].Assembly.GetType('Microsoft.Win32.Win32Native').GetMethod('SetConsoleCtrlHandler', [Reflection.BindingFlags]'NonPublic,Static')
while ($true) {
    [void]$__k.c.Invoke($null, @($null, $true))
    $__k.m = $__k.r.ReadLine()
    [void]$__k.c.Invoke($null, @($null, $false))
    if ($null -eq $__k.m) { break }
    $__k.a = $__k.u.GetString([Convert]::FromBase64String($__k.m)).Split([char]0)
    Set-Location -LiteralPath $__k.a[0]
    [Environment]::CurrentDirectory = $__k.a[0]
    $__k.e = @{}
    foreach ($global:__x in $__k.a[3..($__k.a.Length - 1)]) {
        $__k.i = $__x.IndexOf('=', 1)
        $__k.e[$__x.Substring(0, $__k.i)] = 1
        [Environment]::SetEnvironmentVariable($__x.Substring(0, $__k.i), $__x.Substring($__k.i + 1))
    }
    foreach ($global:__x in @([Environment]::GetEnvironmentVariables().Keys)) {
        if (-not $__k.e[$__x]) { [Environment]::SetEnvironmentVariable($__x, $null) }
    }
    $__k.s = 0
    if ($__k.a[2] -and -not (Get-Command -Name $__k.a[2] -ErrorAction SilentlyContinue)) {
        $__k.s = 'unknown'
    } else {
        # One line for an error, without the place and the category.
        $__k.l = $global:LASTEXITCODE
        if ($__k.a[1] -notlike '*LASTEXITCODE*') { $global:LASTEXITCODE = $null }
        try {
            . ([scriptblock]::Create($__k.a[1])) 2>&1 | ForEach-Object {
                if ($_ -isnot [Management.Automation.ErrorRecord]) { $_ }
                elseif ($_.FullyQualifiedErrorId -like 'NativeCommandError*') { Write-Host $_ }
                else { $__k.s = 1; Write-Host "$_" -ForegroundColor Red }
            } | Out-Default
        } catch { $__k.s = 1; Write-Host "$_" -ForegroundColor Red }
        if ($global:LASTEXITCODE) { $__k.s = $global:LASTEXITCODE } elseif ($null -eq $global:LASTEXITCODE) { $global:LASTEXITCODE = $__k.l }
    }
    if ($error.Count -gt 200) { $error.Clear() }
    $__k.d = (Get-Location -PSProvider FileSystem).ProviderPath
    $__k.o = @($__k.s, $__k.d)
    foreach ($global:__x in [Environment]::GetEnvironmentVariables().GetEnumerator()) { $__k.o += "$($__x.Key)=$($__x.Value)" }
    $__k.w.WriteLine([Convert]::ToBase64String($__k.u.GetBytes($__k.o -join [string][char]0)))
    $__k.w.Flush()
}
