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
    Base([string]$id) { $this.Id = $i