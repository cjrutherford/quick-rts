# Campaign playtest

The Rust simulation ran each mission twice at 60 ticks per game second with
fog enabled. Both scripts could spend their starting treasury, build supply,
train units, set rallies and give movement or attack orders. One also sent
workers to the first gold mine and built an Aether Refinery in the finale.
Neither script changed health, positions, resources, terrain or objective state.

| Mission | With gathering | Opening treasury only |
| --- | --- | --- |
| 1 · Siege of Iron Pass | Won in 152s | Defeated in 168s |
| 2 · The Long Road | Won in 58s | Won in 58s |
| 3 · Hold the Line | Won in 90s | Won in 90s |
| 4 · Obsidian Spire | Won in 70s | Two enemies left |
| 5 · Last Stand | Won in 121s | Spent 775 of 1,500 gold |
| 6 · The Brood Basin | Won in 86s | Defeated in 107s |
| 7 · Shattered Causeway | Won in 137s | Won in 89s |
| 8 · Valley of Three Banners | Won in 147s | Defeated in 148s |
| 9 · Citadel of Glass | Won in 100s | Defeated in 219s |
| 10 · Crown of Ashvale | Won in 152s | Defeated in 138s |

Times round up to whole simulated seconds. Unfinished runs stopped at 300s.
The scripts know the maps and issue orders every three seconds, regrouping the
army every nine seconds. These results demonstrate a route to victory on each
map. They do not estimate a first-time player's win rate or test mouse accuracy.

## What changed

- Iron Pass now sends flanking raids at 52 and 99 seconds, plus reserves
  for longer battles. A separate run waited 25 seconds before sending
  the Commander and infantry, then won with steady reinforcements.
- Missions 2 and 7 end in defeat if the convoy dies before delivery. The timed
  delivery shows whether the escorts or convoy are missing.
- Elimination waits for the last scheduled wave of each targeted faction.
  Previously a quiet interval could count as permanently clearing that faction.
- Missions 6–10 have stronger counterattacks. In mission 7 a quick escort still
  works with the opening budget. In mission 10 the successful strategy held
  the Crown through the final wave, then cleared the two flanks with tanks,
  Paladins and infantry.

Run from the repository root with
`cargo test --manifest-path native/Cargo.toml --release --test campaign_orders -- --nocapture`.
