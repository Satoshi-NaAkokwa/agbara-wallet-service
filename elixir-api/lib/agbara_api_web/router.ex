defmodule AgbaraApiWeb.Router do
  use AgbaraApiWeb, :router

  pipeline :api do
    plug :accepts, ["json"]
  end

  scope "/api/v1", AgbaraApiWeb do
    pipe_through :api

    get "/health", HealthController, :index
    post "/wallet", WalletController, :create
    post "/factory/assets", FactoryController, :issue
    get "/factory/assets", FactoryController, :index
  end

  scope "/" do
    pipe_through :api
    get "/health", AgbaraApiWeb.HealthController, :index
  end
end
