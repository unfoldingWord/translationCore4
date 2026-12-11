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
| French, six tabs, Commentaires cut, the pointer on it | `helps-icons-cut.png` |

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

## Six tabs (BT Servant, #1116)

Estimated first: one more icon tab adds about 30 px, more than the room in French, Russian,
Spanish, Portuguese and Indonesian while Comments or Questions is current. The owner decided
(2026-12-11): "shorten the current tab's name when needed". The current tab gives way and its
name is cut with "…"; its whole name stays its `aria-label` and tooltip. The narrowest panel
stays 280 px.

`six_helps_tabs_fit_one_row_at_280_px_with_the_current_name_cut_in_<lang>` measures it in the
app. A test build (`--test-hooks`, session key `tc4.test.sixthHelpsTab`) adds a sixth tab with
BT Servant's icon and name until #1116 adds the real one. Translate, Titus, 280 px (row 279 px,
251 px inside its padding):

| Language | Questions current | Comments current |
|---|---|---|
| fr | cut | cut |
| ru | whole (248 px) | cut |
| es-419 | cut | cut |
| pt-BR | cut | cut |
| id | cut | whole (251 px) |

Every row is one row, with no tab over another. `helps-icons-cut.png` is the gallery case
`Switcher/helps-icons-cut` (French, Commentaires current, the pointer on it).

With the current tab not allowed to shrink (the `flex: 0 1 auto` rule taken out of
`item_css`), all five fail. The current tab runs over its neighbour, for example
`"Commentaires" does not cover "BT Servant"`.

## Proof the test can fail

With `helps_panel.rs` as on `main` (the row wraps, no icons), `inv_helps_tabs_reachable_es-419_bible`
and `inv_helps_tabs_reachable_ru_bible` fail: `"UST" is in the first row` at 280 px.
