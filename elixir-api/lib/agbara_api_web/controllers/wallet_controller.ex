defmodule AgbaraApiWeb.WalletController do
  use AgbaraApiWeb, :controller

  def create(conn, %{"mnemonic" => mnemonic, "password" => password}) do
    url = Application.get_env(:agbara_api, :wallet_daemon_url)

    case Req.post(url <> "/v1/wallet",
           json: %{mnemonic: mnemonic, password: password},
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

  def create(conn, _params) do
    conn
    |> put_status(400)
    |> json(%{error: "mnemonic and password required"})
  end
end
