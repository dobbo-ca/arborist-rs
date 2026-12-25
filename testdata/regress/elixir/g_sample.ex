defmodule App.Accounts do
  def get_user(id) do
    {:user, id}
  end
end

defmodule App.Repo do
  def insert(changeset) do
    {:ok, changeset}
  end
end
