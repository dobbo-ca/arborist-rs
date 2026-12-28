Option Strict On
Option Explicit On
Imports IO = System.IO

<Assembly: CLSCompliant(True)>

#Const DEBUGGING = True

Public Structure Point
    Public X, Y As Integer
End Structure

Public Enum Color As Byte
    Red = 1
    Green
End Enum

Public Delegate Sub Handler(sender As Object, e As EventArgs)

Partial Friend NotInheritable Class Worker(Of T As {Class, New})
    Implements IDisposable

    Public Event Done As Handler
    Public Shared Count As Integer = &HFF + &O17 + &B1010
    Private items() As T
    Private WithEvents timer As Object

    Public Default ReadOnly Property Item(i As Integer) As T
        Get
            Return items(i)
        End Get
    End Property

    P