# Design

## Mode
Operate. The visitor completes a task; precision and plain language outrank expression. The home page leads with the developer/buyer flow, the audit board sits beneath it.

## World
Dark console, kept from the incumbent: navy ground, Solana green accent, purple as a rare second accent. Calm, not neon. One accent per view.

## Tokens
- `--bg #060a12`, `--surface #0c1322`, `--surface-2 #111a2d`
- `--line #1d2942`, `--line-soft #151f33`
- `--text #f1f5ff`, `--text-2 #b9c5dd`, `--text-3 #8b9ab8` (all ≥4.5:1 on surface)
- `--green #14f195` (primary action), `--red #ff647f` (leak), `--amber #ffb86b` (pending)
- Radius 14px cards, 9px controls.

## Type
System UI stack for app chrome; monospace only for keys, ids and raw JSON. Display 40px/1.1, tracking -0.02em. Body 15–16px, measure 65–75ch. Tabular numerals in tables.

## Components
Full borders, no one-sided accent bars. Trust shown as a number plus a thin bar. Status as a dot plus a word. Errors are banners with the fix and a retry. Empty states name the next action.

## Motion
One entrance on the intro and one reveal on a fresh result; exponential ease-out, disabled under `prefers-reduced-motion`.
