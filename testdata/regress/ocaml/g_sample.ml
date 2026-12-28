open Stdlib

module Shapes = struct
  type shape = Circle | Square | Triangle

  let pi = 3.14159

  let area_of radius =
    let squared = radius *. radius in
    pi *. squared

  let describe r =
    let a = area_of r in
    print_float a
end

let main () =
  let a = Shapes.area_of 2.0 in
  print_float a
