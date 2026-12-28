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
 