defmodule App.Short do
  def a(x), do: b(x)

  def b(x) do
    x
  end

  defp c(x), do: d(x) |> e(x)

  def g(x) when is_list(x), do: b(x)
end
