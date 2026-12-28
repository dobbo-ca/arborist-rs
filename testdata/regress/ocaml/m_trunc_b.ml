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
  type shape = Circle of float | Square | Triangle

  let pi = 3.14159
  let area_of radius =
    let squared = radius *. radius in
    pi *. squared

  let describe r = let a = area_of r in print_float a
end

module Make (X : S) : S with type t = X.t = struct include X end

type 'a tree = Leaf | Node of 'a tree * 'a * 'a tree
type point = { x : int; mutable y : int }
exception Bad of string
external identity : 'a -> 'a = "%identity"

let s = "escape \n \" \
         continued"
let q = {|raw "string" \n|}
let q2 = {sql|select |} from|