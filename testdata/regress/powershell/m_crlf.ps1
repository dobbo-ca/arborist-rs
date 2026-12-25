using namespace System.Collections.Generic
using module .\Lib.psm1
. $PSScriptRoot\helpers.ps1
Import-Module -Name Az.Accounts
[CmdletBinding()]
param([Parameter(Mandatory)][string]$Name, [int]$Count = 3)

enum Color { Red; Green = 2 }
class Base : IDisposable {
    [string]$Id
    static [int] Next() { return 1 }
    Base([string]$id) { $this.Id = $id }
    [void] Dispose() { }
}
function script:Get-Thing {
    [OutputType([Base])]
    param($a)
    begin { $list = [List[string]]::new() }
    process {
        foreach ($x in $a) { if ($x -eq 1) { continue } elseif ($x) { $list.Add($x) } else { break } }
    }
    end { try { Invoke-Other @args | Where-Object { $_.Id } } catch [System.Exception] { throw } finally { } }
}
filter Get-Even { if ($_ % 2 -eq 0) { $_ } }
$s = @"
here $($Name.ToUpper()) string
"@
$h = @{ a = 1; 'b' = @(1,2,3) }
switch -Regex ($Name) { '^a' { "a" } default { "z" } }
<# block
comment #>
while ($true) { break } ; do { $i++ } until ($i -gt 3); for ($i = 0; $i -lt 3; $i++) { }
& "C:\tool.exe" --flag $Count 2>&1 > out.txt
