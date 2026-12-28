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
  