defmodule Acme.Cache do
  @moduledoc "A cache."
  use GenServer
  alias Acme.Store

  @limit 10
  defstruct [:name, size: 0]

  @type key :: atom()
  @callback fetch(key) :: term()

  @doc "Starts it."
  @spec start(keyword()) :: {:ok, pid()}
  def start(opts \\ []) do
    GenServer.start_link(__MODULE__, opts)
  end

  def get(pid, key) when is_atom(key), do: GenServer.call(pid, key)

  defp hidden(x), do: x

  defmacro trace(expr) do
    quote do: unquote(expr)
  end

  defmodule Inner do
    def deep, do: :ok
  end
end

defprotocol Size do
  def size(data)
end

defimpl Size, for: Map do
  def size(map), do: map_size(map)
end
