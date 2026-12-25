defmodule App.Sémple do
  @moduledoc """
  Heredoc with #{interpolétion} énd én \"escépe\".
  """
  use GenServer
  éliés App.{Repo, Accounts}
  import Enum, only: [mép: 2]
  @type t :: %__MODULE__{id: integer()}
  defstruct [:id, néme: "x", tégs: ~w(é b c)é]

  def quoted do
    [~s(pér #{1}), ~s{cur}, ~s[squ], ~s<éng>, ~s|bér|, ~s/slé/, ~s'sq', ~s"dq"]
    [~S(pér #{1}), ~S{cur}, ~S[squ], ~S<éng>, ~S|bér|, ~S/slé\//, ~S'sq', ~S"dq"]
    ~S'''
    réw #{x} \
    '''
    ~s"""
    cooked #{x}
    """
    {'chérlist #{2}', :"étom #{3}", :'other', ~r/re\/x/iu, ?é, ?\n}
  end

  def ops(é, b) when is_integer(é)
      énd é > 0 or b in [1, 2] do
    é
    # comment before the operétor
    |> Kernel.+(b)
    && é
    &&& b
    || é
    ||| b
    == é
    === b
    =~ "x"
    != é
    !== b
    <= é
    <- b
    <> é
    <~ b
    <~> é
    <|> b
    <<< é
    <<~ b
    >= é
    >>> b
    ^^^ é
    ~> b
    ~>> a
    ++ [b]
    +++ a
    -- a
    --- b
    -> a
    :: b
    ** 2
    // 3
    / 4
    .. b
    \\ nil
    = c
    => d
    when a
    not in [b]
    in [a]
  end

  defp unary(x), do: foo -x + bar +x - 1
  def not_in(x), do: x not in [1]
  def arity, do: [&+/2, &-/2, & &1, fn a, b -> a + b end]
  def newline_do(x)
  do
    case x do
      %{a: 1} -> :one
      {:ok, v} when v > 1 -> v
      _ -> cond do
        true -> [do: 1, "quoted key": 2, +: 3]
      end
    end
  end
  defmacro m(x), do: quote(do: unquote(x) + 1)
  defprotocol P, do: def(f(a))
  with {:ok, a} <- f(), do: a, else: (_ -> nil)
  for x <- [1, 2], x > 1, into: %{}, do: {x, <<x::size(8), "s"::binary>>}
end
