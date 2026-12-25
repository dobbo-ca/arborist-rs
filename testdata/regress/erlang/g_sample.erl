#!/usr/bin/env escript
-module('worker').
-behaviour(gen_server).
-include("worker.hrl").
-include_lib("stdlib/include/assert.hrl").
-export([run/1, 'quoted'/0]).
-record(state, {value}).
-type result() :: ok | error.
-define(DEFAULT, 1).
run(X) -> helper(X), other:go(X), io:format("x").
helper(X) -> X.
'quoted'() -> ok.
