# Agbara Wallet Service

Backend for the Agbara cross-platform Liquid wallet.

## Structure
- `rust-daemon/` — Wallet daemon: BIP-39, Liquid RPC, token factory
- `elixir-api/` — Phoenix API gateway: REST, WebSocket telemetry, Postgres

## Local quickstart
```bash
cd rust-daemon
cargo run

# In another shell
cd elixir-api
mix deps.get
mix ecto.setup
mix phx.server
```

## API
- `POST /api/v1/wallet` — create wallet from mnemonic
- `POST /api/v1/factory/assets` — issue Liquid asset
- `GET /api/v1/health`
