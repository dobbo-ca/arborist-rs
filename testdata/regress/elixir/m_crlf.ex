defmodule App.Sample do
  @moduledoc """
  Heredoc with #{interpolation} and an \"escape\".
  """
  use GenServer
  alias App.{Repo, Accounts}
  import Enum, only: [map: 2]
  @type t :: %__MODULE__{id: integer()}
  defstruct [:id, name: "x", tags: ~w(a b c)a]

  def quoted do
    [~s(par #{1}), ~s{cur}, ~s[squ], ~s<ang>, ~s|bar|, ~s/sla/, ~s'sq', ~s"dq"]
    [~S(par #{1}), ~S{cur}, ~S[squ], ~S<ang>, ~S|bar|, ~S/sla\//, ~S'sq', ~S"dq"]
    ~S'''
    raw #{x} \
    '''
    ~s"""
    cooked #{x}
    """
    {'charlist #{2}', :"atom #{3}", :'other', ~r/re\/x/iu, ?a, ?\n}
  end

  def ops(a, b) when is_integer(a)
      and a > 0 or b in [1, 2] do
    a
    # comment before the operator
    |> Kernel.+(b)
    && a
    &&& b
    || a
    ||| b
    == a
    === b
    =~ "x"
    != a
    !== b
    <= a
    <- b
    <> a
    <~ b
    <~> a
    <|> b
    <<< a
    <<~ b
    >= a
    >>> b
    ^^^ a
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
