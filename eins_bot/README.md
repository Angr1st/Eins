# Eins bots

Run `cargo run -p eins_bot` from the workspace root alongside `eins_server`.
One process serves any number of tables on the same Eins server. To override
the defaults, pass the server URL, strategy file and local port in that order:

```sh
cargo run -p eins_bot -- http://127.0.0.1:8080 eins_bot/strategies.json 8083
```

## Add a player before the host starts

In the web waiting room, choose a strategy and click **Add bot** as the host.
The game server defaults to port 8083 for bots. For a different port, pass
the same port to `eins_server` after its listen address. `GET /bots` lists
the available strategy names. To add a bot directly instead, run
`curl http://127.0.0.1:8080/game/setup` and copy the desired table's `id`.
Replace the example UUID below. Include `"game_code":"..."` only for a protected table.

```sh
curl --json '{"game_id":"12345678-1234-1234-1234-123456789abc","nick":"Ada","strategy":"adaptive"}' \
  http://127.0.0.1:8083/bots
```

`201` returns the bot's public `id` and `nick`. Repeat with a unique nickname
for each seat. The service listens only on loopback and has no authentication.
It registers each bot as a normal player, so even a failed join can reserve a
nickname until the server expires idle players (about ten minutes).

Each bot polls independently every 750 ms, waits for the host to start, and
leaves after a win by any player. Closing the waiting room stops its bots.
Keep the service running: restarting it loses the active player sessions.

## Define a strategy

Edit [strategies.json](strategies.json). The service reads it on every add,
so existing bots keep their strategy and new bots use the edited file. Copy
an entry under a new name or change any of these fields:

- `priority`: rank card kinds first to last. Valid kinds are `number`, `skip`,
  `reverse`, `draw_two`, `choose_color` and `draw_four`. Unlisted kinds rank
  last. The first card in hand wins ties.
- `when_opponent_has_one`: optional replacement priority list when any opponent
  has one card. Omit or leave empty to keep the normal ranking.
- `wild_color`: `current` keeps the active color. `most_held` picks the most
  common color in hand, breaking ties by current color, then red, blue, orange, green.

The decision uses only the current player's view, their ID and the strategy.
It waits out of turn, considers only server-listed playable cards, draws if
none are playable and calls Eins when playing from a two-card hand.
