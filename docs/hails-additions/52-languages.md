# 52. Languages: the disc's other text tables

## Problem

The game showed English only. The disc carries the full front-end text in five more languages (French, German,
Italian, Spanish, Dutch), and the HUD and menu movies ask `FELanguage.GetLanguage()` for the language, which our
hosts answered with a fixed `"english"`.

## Evidence

- Research `.local/research/b1165-language-tables.md` [data, code].
- `miscboot.big` holds `data/fe/languages/<lang>/language_<lang>_global_skate3ng.bin` and a `_histogram_` character
  table per language for english, french, german, italian, spanish, dutch, japanese and largest [data, listed
  2026-12-26]. Japanese is an empty stub (0 non-empty strings). "largest" is a layout test table (per id the longest
  translation), not a language.
- Every table has 13,606 `{hash, offset}` records in the same hash order as the labels file, no duplicate hashes
  (labels, english, french checked) [data].
- The pools of five tables carry extra NUL separators, so the old reader (split the pool on NUL, expect count + 2
  pieces) refuses them. Reading each string through its record's offset works on all of them.
- Retail looks strings up by hash (`guess_Loc_FindTableEntryA/B` 8290C2A8 / 8290C3F0) [code]. The record reading
  matches that: English through records gives 13,605 labels; the pool split gave two more, an empty label and
  `ID_TAG_ONLINEMODE`, an orphan string pair no record points to, so retail never finds it either [data].
- Retail picks the language at boot from the console language and locale (82D08010), and the FE 47 LanguageSelect
  screen calls SetLanguage (82D08330) [code]. `FELanguage.GetLanguage` (825AA7F0) returns the entry's name,
  `"English"`, `"French"`... [code]. Movies use it as a frame label, matched without case (`apt_movie.rs`
  gotoAndStop) [our code].

## Change

Export (menu movie group):
- `tools/vendor/skate3_ui/language.py`: `language_records` (hash -> text through the records, each language through
  its own character table) and `language_by_label` (label -> text, paired by hash).
- `tools/vendor/skate3_ui/project.py`: the UI cache also extracts the five languages' tables and writes
  `metadata/languages/<lang>_global.json` (cache version 5). English is untouched: same reader, same output.
- `tools/prepare_menu_movies.py`: writes `languages/<lang>.json` (label -> text) next to `shared.json` in
  `assets/private/menu-movies/` (manifest version 16).

Engine:
- `crates/skate-game/src/language.rs`: the language is chosen once at start: `SKATE_LANGUAGE`, else the user setting
  `settings/language.json` (`{"language": "french"}`), else English. An unknown name, or a language whose file is
  missing, is English (with a warning).
- `TextAssets::load` (`apt_text.rs`) lays the chosen language over each movie's English table. An id the language
  leaves empty keeps its English text; DLC-only labels stay English (the packs' tables are English only here).
- `FELanguage.GetLanguage` in `hud_central.rs`, `hud_challenge.rs` and `hud_runtime.rs` returns the chosen language's
  retail name.

Mods: the setting file and `SKATE_LANGUAGE` pick the language; the files under `menu-movies/languages/` are plain
label -> text JSON.

## Verification

- `tools/test_language_charset.py`: records paired by hash with extra separators in the pool; values through the
  character table.
- Scan of the disc (2026-12-26): French 13,536 filled strings, German / Italian / Spanish / Dutch 13,534; samples
  `ID_COMMON_YES` "Oui", "Ja", "Sì", "Sí", "Ja".
- `language::tests`: the choice order and fallback; the overlay keeps English where a language is empty and falls
  back to English without its file.
- In game (DownTown, ots_dwtn_01, SKATE_LANGUAGE=french, install 3c90f7f0, 2026-12-26): the challenge HUD reads
  "Score cible", "Record personnel", "Prends le spot" with the retail menus on (178 movies, stage ready). Two bugs
  found on the way and fixed: the menu set's reader stayed at version 15 while setup writes 16 (menus off after a
  refresh; `test_the_game_reads_the_manifest_version_setup_writes` now ties them), and the menu set's early load read
  its text before the language was chosen, which fixed English (`language::init` now runs before
  `retail_menu_movies::begin_early`, and an early read no longer fixes the choice).

## NOT RETAIL YET / open

- The default is English, not the OS language (retail reads the console language). Mapping the OS language needs
  SDL's preferred-locale call, which our `sdl3` crate does not wrap (only the raw `sdl3-sys` binding has it).
- No in-game way to change it yet: retail's FE 47 LanguageSelect screen is not hooked up, and a change needs a
  restart.
- Not checked: whether every accented glyph the five tables use is in the exported fonts.
- Not following the setting yet: number separators (`fe_language.rs` `NumberFormat::default()`), the memcard texts
  (`LOCALE_*.loc`), the movie audio track (`SKATE_MOVIE_LANG`) and the announcer group. Subtitles exist only in
  English on the disc.
