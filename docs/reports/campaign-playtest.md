# Campaign playtest · 22 December 2026

All ten missions reached victory with mining enabled. With no mining orders,
the same script won six. The other four runs reached the time limit with a
gold spending objective still open.

| Mission | With mining | Without mining orders |
| --- | --- | --- |
| 1 · Siege of Iron Pass | Won in 3m 55s | Won in 3m 56s |
| 2 · The Long Road | Won in 4m 06s | Won in 4m 07s |
| 3 · Hold the Line | Won in 5m 45s | Won in 12m 49s |
| 4 · Obsidian Spire | Won in 5m 37s | Won in 5m 38s |
| 5 · Last Stand | Won in 7m 34s | Won in 7m 37s |
| 6 · The Brood Basin | Won in 6m 44s | Spent 475 of 600 gold |
| 7 · Shattered Causeway | Won in 7m 58s | Spent 325 of 500 gold |
| 8 · Valley of Three Banners | Won in 10m 54s | Won in 9m 54s |
| 9 · Citadel of Glass | Won in 10m 13s | Spent 890 of 1,000 gold |
| 10 · Crown of Ashvale | Won in 15m 19s | Spent 845 of 1,200 gold |

## How to interpret the results

Times are rounded up to whole simulation seconds. At standard speed, a minute
on the mission clock takes 80 seconds of real time. Each run stops at victory,
defeat or 20m 50s on the mission clock.

The script knows the maps, uses fog of war and issues ordinary player orders.
It checks production and rally points every three seconds and regroups the army
every nine. Both versions can build depots, train troops and send an engineer
to the broken bridges. Only the mining run sends workers to the first gold seam.

These runs establish a route through each mission. They do not measure how
easily a new player can find that route, complete optional rescues or control
the army with a mouse.

## Balance questions for player review

- The opening two chapters take almost the same time with or without mining.
  In Iron Pass the mining run trained 19 units and the other trained four.
  Check whether the opening teaches players to gather before they need it.
- In Valley of Three Banners, the smaller army finished one minute sooner.
  Compare how the two armies move through the crossings before adjusting costs.
- In the finale, check whether the last few holds sustain interest through
  roughly 20 minutes of play at standard speed.

Run both scripts from the repository root with
`cargo test --manifest-path native/Cargo.toml --release --test campaign_orders -- --nocapture`.
