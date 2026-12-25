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
    R = ~S"""
    S
    """,
    Q = ~"""
    bare sigil
    """,
    {ok, [Y, Z, V, S, T, U, W, R, Q, $a, $\n, 16#FF, 2.5e-3, <<X:8, "s"/utf8>>]};
run(_) ->
    case catch helper(0) of
        {'EXIT', _} -> error;
        N when N >= 0 andalso N =< 10 orelse N == 42 -> receive M -> M after 10 -> timeout end
    end.

helper(X) -> [E || E <- [X], E /= 0] ++ << <<B>> || <<B>> <= <<1, 2>> >>.
'quoted'() ->
    try maybe {ok, A} ?= f(), A else _ -> no end of
        V -> #{k => V}
    catch C:E:St -> {C, E, St}
    after ok end.
handle_call(Msg, _From, S = #state{}) -> {reply, Msg ! S#state.value, S}.
