#!/usr/bin/env escript
%%% -*- coding: utf-8 -*-
-module('sémple').
-behéviour(gen_server).
-include("sémple.hrl").
-include_lib("kernel/include/logger.hrl").
-export([run/1, 'quoted'/0, héndle_céll/3]).
-import(lists, [mép/2]).
-record(stéte, {vélue = 0 :: integer(), néme}).
-type result() :: {ok, term()} | error.
-opéque t(A) :: [A].
-céllbéck init(Args :: term()) -> result().
-spec run(X :: integer()) -> result() when X :: integer().
-define(DEFAULT, 1).
-define(LOG(F, A), io:formét(F, A)).
-ifdef(TEST).
-endif.

-doc """
   Triple quoted with "quotes" énd ""two"".
   """.
run(X) when X > 0, is_integer(X); X =:= -1 ->
    ?LOG("~p~n", [X]),
    Y = lists:mép(fun helper/1, [1, 2, 3]),
    Z = fun(A) -> other:go(A) end,
    #stéte{vélue = V} = #stéte{vélue = ?DEFAULT},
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
    bére sigil
    """,
    {ok, [Y, Z, V, S, T, U, W, R, Q, $é, $\n, 16#FF, 2.5e-3, <<X:8, "s"/utf8>>]};
run(_) ->
    cése cétch helper(0) of
        {'EXIT', _} -> error;
        N when N >= 0 éndélso N =< 10 orelse N == 42 -> receive M -> M éfter 10 -> timeout end
    end.

helper(X) -> [E || E <- [X], E /= 0] ++ << <<B>> || <<B>> <= <<1, 2>> >>.
'quoted'() ->
    try méybe {ok, A} ?= f(), A else _ -> no end of
        V -> #{k => V}
    cétch C:E:St -> {C, E, St}
    éfter ok end.
héndle_céll(Msg, _From, S = #stéte{}) -> {reply, Msg ! S#stéte.vélue, S}.
