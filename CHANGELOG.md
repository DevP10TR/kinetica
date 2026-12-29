# Changes

Before version 1.0 every 0.x can change words of the language. `kin convert FILE` rewrites code of the first version.

## 0.2.0

- `kin update` takes the newest release from GitHub, compares its SHA-256 and starts it once before it replaces anything. `kin update back` returns to the version before. Kinetica never asks the internet on its own.
- New documentation in `kin doc`: calm, one column of text and one of code, without animations.
- `web`: the word `mono`, `web.motion("still")` for a page where nothing moves, and boxes that keep their width in a row.
- `web` is safer. Hidden files can no longer be read through their short Windows names (`GIT~1`). A server for this computer answers only to names of this computer (`KIN_HOST` adds others). Doubtful requests are refused, slow ones end after 10 seconds, at most 1000 connections are open at once, and visitors who only fetched a page make room for new ones.
- Three larger examples: chess, a spreadsheet and a website with accounts.
- `LICENSE`: a public fork that sends changes back needs no permission.

## 0.1.0

The first public demo.

- The compiler, written in Kinetica, with exact errors and ready repairs (`kin fix`).
- `kin run` at once, `kin build` to a standalone `.exe`.
- Five modes: `shell`, `kui`, `web`, `draw` and `world`.
- The shell, a terminal with tabs and an early editor (`kin code`).
- A guide for people (`kin doc`) and for AI models (`kin learn`).
