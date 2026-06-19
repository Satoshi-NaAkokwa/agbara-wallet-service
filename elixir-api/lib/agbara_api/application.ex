defmodule AgbaraApi.Application do
  @moduledoc false
  use Application

  @impl true
  def start(_type, _args) do
    children = [
      AgbaraApiWeb.Telemetry,
      AgbaraApi.Repo,
      {DNSCluster, query: Application.get_env(:agbara_api, :dns_cluster_query) || :ignore},
      {Phoenix.PubSub, name: AgbaraApi.PubSub},
      AgbaraApiWeb.Endpoint,
      {Finch, name: AgbaraApi.Finch}
    ]

    opts = [strategy: :one_for_one, name: AgbaraApi.Supervisor]
    Supervisor.start_link(children, opts)
  end

  @impl true
  def config_change(changed, _new, removed) do
    AgbaraApiWeb.Endpoint.config_change(changed, removed)
    :ok
  end
end
