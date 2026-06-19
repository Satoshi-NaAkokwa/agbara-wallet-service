defmodule AgbaraApi.Repo do
  use Ecto.Repo,
    otp_app: :agbara_api,
    adapter: Ecto.Adapters.Postgres
end
