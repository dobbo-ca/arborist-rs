# 3 "sample.mli"
(** Interface. (* nested *) {|in comment *)|} "*)" *)
open Stdlib

type t
type shape = Circle of float | Square
type point = { x : int;