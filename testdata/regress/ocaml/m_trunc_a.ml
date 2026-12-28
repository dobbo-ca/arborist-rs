# 1 "sample.ml"
(** A doc comment with "a string *)" and (* nested (* twice *) *) '*' '\'' '"' *)
(* {|quoted *) in a comment|} {id|x|id} {%ext|y *)|} {%%a.b id|z|id} don't a' '\x41' '\o101' '\123' *)
open Stdlib
include List

module type S = sig
  type t
  val compare : t -> t -> int
end

module Shapes = struct
  type shape = Circle of float | Square | 