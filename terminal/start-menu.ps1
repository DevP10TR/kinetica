# Puts the terminal into the Start menu. Its page with the settings (ctrl+,) can do the same.
$s = (New-Object -ComObject WScript.Shell).CreateShortcut("$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Kinetica Terminal.lnk")
$s.TargetPath = "$PSScriptRoot\terminal.exe"
$s.WorkingDirectory = $env:USERPROFILE
$s.Description = 'Kinetica Terminal'
$s.Save()
"added: $($s.FullName)"
