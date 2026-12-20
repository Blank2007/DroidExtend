$ErrorActionPreference='Stop'
$sh=New-Object -ComObject WScript.Shell
$s=$sh.CreateShortcut('C:\Users\Public\Desktop\DroidExtend.lnk')
$s.TargetPath='D:\DroidExtend\DroidExtend.exe'
$s.WorkingDirectory='D:\DroidExtend'
$s.IconLocation='D:\DroidExtend\DroidExtend.ico,0'
$s.Arguments=''
$s.Save()
Write-Output ('args=' + $sh.CreateShortcut('C:\Users\Public\Desktop\DroidExtend.lnk').Arguments)