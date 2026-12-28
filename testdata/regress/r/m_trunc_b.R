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
  br