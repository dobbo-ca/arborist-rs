Imports System
Imports System.Collections.Generic

Namespace Demo.Shapes

    Public Interface IShape
        Function Area() As Double
    End Interface

    Public MustInherit Class Base
        Implements IShape
        Public Property Name As String
        Public MustOverride Function Area() As Double Implements IShape.Area
    End Class

    Public Class Circle
        Inherits Base

        Private ReadOnly _radius As Double

        Public Sub New(radius As Double)
            _radius = radius
        End Sub

        Public Overrides Function Area() As Double
            Return Math.PI * _radius * _radius
        End Function
    End Class

    Module Program
        Sub Main(args As String())
            Dim shapes As New List(Of IShape) From {New Circle(2.0)}
            For Each s In shapes
                Console.WriteLine($"area = {s.Area():F2}")
            Next
        End Sub
    End Module
End Namespace
