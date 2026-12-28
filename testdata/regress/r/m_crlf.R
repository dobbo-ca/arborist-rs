#!/usr/bin/env Rscript

library(stats)
require("methods")
source("helpers.R")

helper <- function(x, ...) x + 1
run <- function(x = c(1, 2)) helper(x[1])
assign("z", 3)
y = 2; 4 -> w
g <<- \(v) v |> helper()

if (y > 1) {
  print("big")
}
# a comment before else
else {
  print("small")
}

if (y) 1 else 2
f <- function(a,
              b) {
  if (a) {
    b
  }


  else a
}

x[[a[1]]]
x[a[[1]]]
lst$field@slot
pkg::fn(1); pkg:::hidden
raw <- c(r"(a)b)", R'[x]y]', r"---{ }--" }---", r"{}")
for (i in seq_len(10)) { next }
while (TRUE) break
repeat {
  break
}
setClass("Person", representation(name = "character"))
setGeneric("greet", function(obj) standardGeneric("greet"))
setMethod("greet", "Person", function(obj) cat(obj@name, "\n"))
Account <- R6::R6Class("Account", public = list(total = 0, add = function(x) { self$total <- self$total + x }))
formula <- y ~ x + z
`odd name` <- -1.5e-3i
NULL; NA_integer_; Inf; -0x1FL
