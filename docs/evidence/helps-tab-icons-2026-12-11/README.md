# Helps tabs as icons (#1052), 2026-12-11

Measured on this machine (Linux, the journeys' Chromium) on branch `claude/1052-tab-icons-bf3b45`.

## Gallery

`crates/tc-ui/build-gallery.sh`, cases `Switcher/helps-*`, drawn at 3× for review:

| Case | File |
|---|---|
| Six names fit (480 px frame) | `helps-names.png` |
| Names do not fit (280 px row): icons, Words current | `helps-icons.png` |
| The same, the pointer on Notes | `helps-icons-hover.png` |
| Arabic, names | `helps-names-rtl.png` |
| Arabic, icons | `helps-icons-rtl.png` |

## App, five tabs

`parity/app/journeys/helps-tabs.test.mjs`: 23 of 23 pass (ten languages × Bible and story,
Understand and Translate, 340 px and 280 px, every tab current in turn; names come back when
dragged wider; tooltip; arrows in Arabic).

Widest row of tabs at 280 px in Translate with icons (the current tab's name included), against
the 252 px inside the row's padding:

| Language | px |
|---|---|
| fr | 248.6 |
| ru | 248.5 |
| es-419, pt-BR | 238.0 |
| id | 232.3 |
| uk | 227.6 |
| en | 225.3 |
| vi | 215.9 |
| ar | 212.2 |
| hi | names fit |

Before icon-only tabs took 6 px a side instead of 9, French with Comments current needed
286 px and failed.

## Six tabs (BT Servant, #1116): not measured, estimated

One more icon tab adds about 30 px (28 px tab and a 2 px gap). That gives about 279 px in
French and Russian, 268 px in Spanish and Portuguese and 262 px in Indonesian, more than 252 px.
So at 280 px, with six tabs, the row would not fit in those five languages while Comments or
Questions is the current tab. The owner decides what gives way (#1052 asks for this).

## Proof the test can fail

With `helps_panel.rs` as on `main` (the row wraps, no icons), `inv_helps_tabs_reachable_es-419_bible`
and `inv_helps_tabs_reachable_ru_bible` fail: `"UST" is in the first row` at 280 px.
