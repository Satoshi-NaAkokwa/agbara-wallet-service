defmodule AgbaraApiWeb.Endpoint do
  use AgbaraApiWeb, :endpoint

  @session_options [
    store: :cookie,
    key: "_agbara_api_key",
    signing_salt: "changeme",
    same_site: "Lax"
  ]

  socket "/live", Phoenix.LiveView.Socket,
    websocket: [connect_info: [session: @session_options]]

  plug Plug.Static, from: {:agbara_api, "priv/static"}, at: "/"

  if code_reloading? do
    socket "/phoenix/live_reload/socket", Phoenix.LiveReloader.Socket
    plug Phoenix.LiveReloader
    plug Phoenix.CodeReloader
    plug Phoenix.Ecto.CheckPendingStatus, otp_app: :agbara_api
  end

  plug Plug.Session, @session_options
  plug AgbaraApiWeb.Router
end
