import Config

config :agbara_api, AgbaraApi.Repo,
  url: System.get_env("DATABASE_URL"),
  pool_size: String.to_integer(System.get_env("POOL_SIZE") || "10")

config :agbara_api, AgbaraApiWeb.Endpoint,
  url: [host: System.get_env("PHX_HOST") || "wallet.ugogbe.info", port: 443, scheme: "https"],
  http: [ip: {0, 0, 0, 0}, port: String.to_integer(System.get_env("PORT") || "4000")],
  secret_key_base: System.get_env("SECRET_KEY_BASE"),
  server: true,
  live_view: [signing_salt: System.get_env("LIVE_VIEW_SALT")]

config :agbara_api, :wallet_daemon_url, System.get_env("WALLET_DAEMON_URL")

config :logger, level: :info
