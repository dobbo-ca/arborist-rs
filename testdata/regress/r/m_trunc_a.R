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
  print("b