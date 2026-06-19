import Config

config :agbara_api, AgbaraApi.Repo,
  username: System.get_env("DB_USER") || "postgres",
  password: System.get_env("DB_PASSWORD") || "postgres",
  hostname: System.get_env("DB_HOST") || "localhost",
  database: System.get_env("DB_NAME") || "agbara_api_dev",
  stacktrace: true,
  show_sensitive_data_on_connection_error: true,
  pool_size: 10

config :agbara_api, AgbaraApiWeb.Endpoint,
  http: [ip: {127, 0, 0, 1}, port: 4000],
  check_origin: false,
  code_reloader: true,
  debug_errors: true,
  secret_key_base: "dev_secret_key_base_replace_in_production_32_bytes_long",
  watchers: []

config :agbara_api, :wallet_daemon_url,
  System.get_env("WALLET_DAEMON_URL") || "http://localhost:8081"

config :logger, :console, format: "[$level] $message
"

config :phoenix, :plug_init_mode, :runtime
