# Puts Kinetica into the menu of Windows Terminal (the arrow next to +).
# Remove it again by deleting the folder that is printed below.
$root = Split-Path $PSScriptRoot
$dir = "$env:LOCALAPPDATA\Microsoft\Windows Terminal\Fragments\Kinetica"
New-Item -ItemType Directory -Force $dir | Out-Null
$p = [ordered]@{
    name = 'Kinetica'
    commandline = "`"$root\bin\kin.exe`""
    icon = "$root\crates\kin\icon\kinetica.ico"
    startingDirectory = '%USERPROFILE%'
    tabTitle = 'Kinetica'
}
$json = ConvertTo-Json @{ profiles = @($p) } -Depth 5
[IO.File]::WriteAllText("$dir\kinetica.json", $json)
"added: $dir\kinetica.json"
$json
