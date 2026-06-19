defmodule AgbaraApiWeb.FactoryController do
  use AgbaraApiWeb, :controller

  def issue(conn, params) do
    url = Application.get_env(:agbara_api, :wallet_daemon_url)

    case Req.post(url <> "/v1/factory/assets",
           json: params,
           receive_timeout: 15_000
         ) do
      {:ok, %{status: 200, body: body}} ->
        json(conn, body)

      {:ok, %{status: status, body: body}} ->
        conn
        |> put_status(status)
        |> json(%{error: body})

      {:error, reason} ->
        conn
        |> put_status(503)
        |> json(%{error: "wallet daemon unreachable: #{inspect(reason)}"})
    end
  end

  def index(conn, _params) do
    json(conn, %{assets: []})
  end
end
