Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')
$tray = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
$btnCond = New-Object System.Windows.Automation.AndCondition(
  (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::NameProperty, '显示隐藏的图标')),
  (New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, 'SystemTrayIcon'))
)
$btn = $tray.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $btnCond)
if($btn -eq $null){ 'not found'; exit 2 }
$p = $btn.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern)
$p.Invoke()
'invoked'
Start-Sleep -Milliseconds 900
$root.FindAll([System.Windows.Automation.TreeScope]::Children, [System.Windows.Automation.Condition]::TrueCondition) | ForEach-Object {
  $c=$_.Current
  if($c.ClassName -match 'Overflow|Notify|Tray|TopLevelWindow|Popup'){ "WIN cls=$($c.ClassName) name=[$($c.Name)] rect=$($c.BoundingRectangle)" }
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen(0, 0, 0, 0, $bmp.Size)
$bmp.Save('D:\probe_test\stage15\tray\uia-overflow.png')
'saved'
