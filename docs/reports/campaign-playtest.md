# Six Notes campaign playtest · 27 December 2026

Each chapter reached victory with fog of war, mining and ordinary player orders.
These are the successful runs across the initial pass and targeted retries.
Times are rounded up to whole simulation seconds. The script starts each
chapter separately, without carrying optional rescue rewards into the next one.

| Chapter | Mission clock | Decisive action |
| --- | ---: | --- |
| 1 · Siege of Iron Pass | 3:58 | Escort Six back to the relief station. |
| 2 · The Long Road | 5:32 | Deliver the receiver, take two bearings and transmit. |
| 3 · Hold the Line | 6:07 | Light the ford, meet relief and seal the tunnels. |
| 4 · Obsidian Spire | 5:36 | Drain both coils, stop the Guardian and copy the archive. |
| 5 · Last Stand | 7:37 | Cover the families from farm to rail yard to quay. |
| 6 · The Brood Basin | 7:12 | Stop both pumps and protect the escape channel. |
| 7 · Shattered Causeway | 8:04 | Repair the decks and bring the reactor across. |
| 8 · Valley of Three Banners | 8:41 | Open both roads and signal both banks. |
| 9 · Citadel of Glass | 10:58 | Bring the command key back through the breaches. |
| 10 · Crown of Ashvale | 15:08 | Open the garden road and finish the two-minute broadcast. |

Sending the entire army away cost headquarters on six maps. Building towers
covered Greycrest, the Causeway and the Nexus. Redrock and the Spire also
needed infantry near dispatch. At the Crown, five towers alone fell short at
9:29. The winning run kept a response squad including armor near headquarters
after the five-minute mark. The squad only targeted visible contacts.

Without mining orders, none of chapters 6–10 reached victory. The Basin
and Citadel reached the 1,250-second test limit with spending stuck at
475 of 600 and 890 of 1,000 gold respectively. The Causeway, Nexus and
Crown ended in defeat. The Basin simulation was the slowest check in this
batch, which took 332 seconds of wall time.

The separate field-operation checks cover either pump shutting down first,
either Citadel prerequisite finishing first and independent neutral columns
leaving each Nexus road. The orders script follows one route per map.

## Browser observations

All nine revised chapters loaded into PLAYING in headless Chrome. The release
engine ran on a 960 × 344 WebGL2 canvas with SwiftShader. After 14 warmup
frames, 100 animation-frame intervals at the opening headquarters view gave
these results while the native simulations were also running.

| Chapter | Median interval | 95th percentile | Submissions per second |
| --- | ---: | ---: | ---: |
| Causeway | 17.2 ms | 35.1 ms | 48.0 |
| Crown | 19.0 ms | 39.0 ms | 47.6 |

These measure update and frame submission cadence, not displayed frames or
hardware WebGPU performance. The full battles ran in the native release test.
The tests cannot establish whether a new player recognizes the speakers,
understands Kael's choice or notices the pack changing direction during combat.

Run the orders and economy checks from the repository root with
`cargo test --manifest-path native/Cargo.toml --release --test campaign_orders -- --nocapture`.
