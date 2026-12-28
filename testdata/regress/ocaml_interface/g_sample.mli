open Base

module type Store = sig
  type t
  val make : int -> t
  val size : t -> int
end

type color = Red | Green | Blue

val hello : string -> unit
