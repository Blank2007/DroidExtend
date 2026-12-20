Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$root = [System.Windows.Automation.AutomationElement]::RootElement
$cond = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ClassNameProperty, 'Shell_TrayWnd')
$tray = $root.FindFirst([System.Windows.Automation.TreeScope]::Children, $cond)
$tray.Current.Name
$all = $tray.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
"count=$($all.Count)"
foreach($e in $all){
  $c = $e.Current
  if($c.ControlType.ProgrammaticName -match 'Button' -and $c.Name){
    "BTN name=[$($c.Name)] aid=[$($c.AutomationId)] cls=[$($c.ClassName)] rect=$($c.BoundingRectangle)"
  }
}
