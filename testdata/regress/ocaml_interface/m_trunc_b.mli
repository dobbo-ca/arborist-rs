# 3 "sample.mli"
(** Interface. (* nested *) {|in comment *)|} "*)" *)
open Stdlib

type t
type shape = Circle of float | Square
type point = { x : int; mutable y : int }
exception Bad of string

module Shapes : sig
  val pi : float
  val area_of : float -> float
end

module type S = sig
  type 'a t
  val map : ('a -> 'b) -> 'a t -> 'b t
end

module Make (X : S) 