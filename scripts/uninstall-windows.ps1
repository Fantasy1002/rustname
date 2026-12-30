$runKey = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Run"
Remove-ItemProperty -Path $runKey -Name "rustname" -ErrorAction SilentlyContinue
Remove-Item "HKCU:\Software\Classes\*\shell\rustname" -Recurse -Force -ErrorAction SilentlyContinue
