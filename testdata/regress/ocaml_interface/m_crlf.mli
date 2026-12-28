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

module Make (X : S) : S with type 'a t = 'a X.t
external identity : 'a -> 'a = "%identity"
val name : string [@@deprecated {|use "other"|}]
val opt : ?step:int -> label:string -> unit -> int

class type counter = object
  method incr : unit
  method get : int
end
