defmodule AgbaraApiWeb.HealthController do
  use AgbaraApiWeb, :controller

  def index(conn, _params) do
    json(conn, %{status: "ok", service: "agbara-api", version: "0.1.0"})
  end
end
