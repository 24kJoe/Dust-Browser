# Presses a notification of Windows that shows the given words, or a button on it, as a person would. For tests/drive.mjs.
param([string]$Words, [string]$Button = "", [int]$Seconds = 12)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
$auto = [System.Windows.Automation.AutomationElement]; $scope = [System.Windows.Automation.TreeScope]; $all = [System.Windows.Automation.Condition]::TrueCondition
$end = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $end) {
  foreach ($window in $auto::RootElement.FindAll($scope::Children, (New-Object System.Windows.Automation.PropertyCondition($auto::ClassNameProperty, "Windows.UI.Core.CoreWindow")))) {
    $parts = @($window.FindAll($scope::Descendants, $all))
    if (-not ($parts | Where-Object { $_.Current.Name -eq $Words })) { continue }
    $target = if ($Button) { $parts | Where-Object { $_.Current.Name -eq $Button } | Select-Object -First 1 } else { $parts | Where-Object { $_.Current.AutomationId -match "ToastView" } | Select-Object -First 1 }
    $press = $null
    if ($target -and $target.TryGetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern, [ref]$press)) { $press.Invoke(); "pressed"; exit }
    "no way to press: " + (($parts | ForEach-Object { "$($_.Current.ControlType.ProgrammaticName)/$($_.Current.AutomationId)/$($_.Current.Name)" }) -join "; "); exit
  }
  Start-Sleep -Milliseconds 200
}
"not seen"
