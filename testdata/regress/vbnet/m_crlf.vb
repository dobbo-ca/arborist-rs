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

    Public Shared Operator +(a As Worker(Of T), b As Worker(Of T)) As Worker(Of T)
        Return a
    End Operator

    Public Async Function RunAsync(Optional n As Integer = 3, ParamArray rest As String()) As Task(Of Integer)
        Dim total% = 0
        Dim d As Date = #12/31/2026 11:59:00 PM#
        Dim c As Char = "a"c
        Dim s = "say ""hi""" & _
            "continued"
        For i As Integer = 0 To n Step 1
            If i Mod 2 = 0 Then Continue For
            total += i
        Next i
        While total < 10
            total += 1
        End While
        Do
            total -= 1
        Loop Until total <= 0
        Select Case total
            Case 0, 1 To 3
                Exit Select
            Case Is > 4
                total = 4
            Case Else
                total = -1
        End Select
        Try
            Using r As New IO.StreamReader("x")
                Await r.ReadToEndAsync()
            End Using
        Catch ex As Exception When ex.Message IsNot Nothing
            Throw
        Finally
            RaiseEvent Done(Me, Nothing)
        End Try
        With items
            Console.WriteLine(.Length)
        End With
        SyncLock Me
            AddHandler Done, AddressOf OnDone
            RemoveHandler Done, Sub(o, e) Console.WriteLine(o)
        End SyncLock
        Dim q = From x In items Where x IsNot Nothing Order By x.ToString() Select x
        Dim xml = <root a="1"><item><%= total %></item></root>
        Dim anon = New With {.A = 1, Key .B = If(total > 0, "y", "n")}
        ReDim Preserve items(10)
#If DEBUGGING Then
        Return CType(total, Integer)
#Else
        Return DirectCast(total, Integer)
#End If
    End Function

    Private Sub OnDone(sender As Object, e As EventArgs) Handles Me.Done
        If TypeOf sender Is String AndAlso e IsNot Nothing Then
            GoTo finish
        ElseIf sender Is Nothing OrElse Not True Then
            Return
        Else
        End If
finish:
    End Sub

    Public Sub Dispose() Implements IDisposable.Dispose
    End Sub
End Class
