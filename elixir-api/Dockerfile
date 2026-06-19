FROM hexpm/elixir:1.16.2-erlang-26.2.5-debian-bookworm-20240513 AS builder
ENV MIX_ENV=prod
WORKDIR /app
COPY . .
RUN mix local.hex --force && mix local.rebar --force
RUN mix deps.get && mix deps.compile
RUN mix release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y libstdc++6 openssl ca-certificates && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /app/_build/prod/rel/agbara_api .
EXPOSE 4000
CMD ["bin/agbara_api", "start"]
