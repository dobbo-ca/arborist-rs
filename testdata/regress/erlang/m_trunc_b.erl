#!/usr/bin/env escript
%%% -*- coding: utf-8 -*-
-module('sample').
-behaviour(gen_server).
-include("sample.hrl").
-include_lib("kernel/include/logger.hrl").
-export([run/1, 'quoted'/0, handle_call/3]).
-import(lists, [map/2]).
-record(state, {value = 0 :: integer(), name}).
-type result() :: {ok, term()} | error.
-opaque t(A) :: [A].
-callback init(Args :: term()) -> result().
-spec run(X :: integer()) -> result() when X :: integer().
-define(DEFAULT, 1).
-define(LOG(F, A), io:format(F, A)).
-ifdef(TEST).
-endif.

-doc """
   Triple quoted with "quotes" and ""two"".
   """.
run(X) when X > 0, is_integer(X); X =:= -1 ->
    ?LOG("~p~n", [X]),
    Y = lists:map(fun helper/1, [1, 2, 3]),
    Z = fun(A) -> other:go(A) end,
    #state{value = V} = #state{value = ?DEFAULT},
    S = ~"sigil", T = ~s"""
    sigil triple $ \
    """,
    U = ~B""""
    """
    """",
    W = ~b"""
    b
    """,
   