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
    [~S(par #{1}), ~S{cur}, ~S[squ], ~S<ang>