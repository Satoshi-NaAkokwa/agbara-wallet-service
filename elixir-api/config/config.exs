import Config

config :agbara_api, AgbaraApiWeb.Endpoint,
  url: [host: "localhost"],
  adapter: Bandit.PhoenixAdapter,
  render_errors: [
    formats: [json: AgbaraApiWeb.ErrorJSON],
    layout: false
  ],
  pubsub_server: AgbaraApi.PubSub,
  live_view: [signing_salt: "changeme"]

config :agbara_api, AgbaraApi.Repo,
  adapter: Ecto.Adapters.Postgres

config :logger, :console,
  format: "$time $metadata[$level] $message
",
  metadata: [:request_id]

config :phoenix, :json_library, Jason

import_config "#{config_env()}.exs"
