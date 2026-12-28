! constructs
#include "defs.h"
module shapes_mod
  use, intrinsic :: iso_fortran_env, only: int32, dp => real64
  implicit none
  private
  public :: circle_t, area

  integer, parameter :: n = 10_int32
  real(dp), parameter :: pi = 3.14159265358979_dp
  character(len=*), parameter :: fmt = "(a, ""x"", i0)"

  type, abstract :: shape_t
  contains
    procedure(area_i), deferred :: area
  end type shape_t

  type, extends(shape_t) :: circle_t
    real(dp) :: radius = 1.d0
  contains
    procedure :: area => circle_area
  end type circle_t

  interface area
    module procedure circle_area
  end interface

  abstract interface
    pure function area_i(self) result(a)
      import :: shape_t, dp
      class(shape_t), intent(in) :: self
      real(dp) :: a
    end function
  end interface

contains

  pure function circle_area(self) result(a)
    class(circle_t), intent(in) :: self
    real(dp) :: a
    a = pi * self%radius**2
  end function circle_area

  recursive subroutine walk(k, v)
    integer, intent(inout) :: k
    real, allocatable, optional :: v(:,:)
    integer :: i, j, m(3) = [1, 2, 3]
    logical :: ok = .true. .and. .not. .false.
    do i = 1, n, 2
      if (i .eq. 3) cycle
      if (i > 5) exit
    end do
    do while (k < 100)
      k = k + 1
    enddo
    outer: do concurrent (j = 1:3, m(j) /= 0)
      m(j) = m(j) * 2
    end do outer
    select case (k)
    case (:0)
      stop "negative"
    case (1, 3:5)
      print *, 'it''s', k
    case default
      write(*, fmt) "k=", k
    end select
    where (m > 2) m = 0
    forall (i = 1:3) m(i) = i
    associate (s => sum(m))
      call walk(s)
    end associate
    if (present(v)) then
      allocate(v(3, 3), stat=i)
    else if (ok) then
      deallocate(v)
    else
      return
    end if
  end subroutine walk

end module shapes_mod

program main
  use shapes_mod
  implicit none
  type(circle_t) :: c
  complex :: z = (1.0, -2.5e-3)
  character(10) :: s
  s = 'abc' // &
      & 'def'
  if (area(c) > 0) &
    print *, s, &  ! trailing comment
             z
  100 format (1x, a)
  go to 100
end program main
