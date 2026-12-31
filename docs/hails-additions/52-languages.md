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
  `settings/language.json` (`{"language": "french"}`), else the system's first preferred locale (SDL
  `SDL_GetPreferredLocales` through `sdl3::sys`), mapped like retail's console language (82D08010: de, fr, es, it, nl;
  anything else English), else English. An unknown name, or a language whose file is missing, is English (with a
  warning).
- The movie audio track follows the language (`language::movie_track`: French FR, German GE, the rest EN; the disc
  has those three tracks), with French and German forced subtitles as before; `SKATE_MOVIE_LANG` still overrides it.
- `TextAssets::load` (`apt_text.rs`) lays the chosen language over each movie's English table. An id the language
  leaves empty keeps its English text; DLC-only labels stay English (the packs' tables are English only here).
- `FELanguage.GetLanguage` in `hud_central.rs`, `hud_challenge.rs` and `hud_runtime.rs` returns the chosen language's
  retail name.
- <a id="voices"></a>Voices (2026-12-30): the disc has French and German speech beside the English (`data/audio/<language>`, five archives each: pedestrians, main cast, coach and career lines, announcer, filmer). The names match the English clips (2,906 of 3,011 pedestrian clips, 925 of 927 coach lines), with about 40% of the takes. Setup exports ONE language, the game's (`SKATE_SETUP_SPEECH_LANGUAGE`, passed by the game from the same choice as the text; Italian, Spanish and Dutch have English voices), into the same folders, so the engine plays it without a change; English decodes to 4.6 GB. The language joins the audio group's version (`+speech:french`), so Refresh Game Files redoes the speech after a change of language, and the PC overlay offers it when the game's language and the voices differ (`setup::check_voices`). A setup started outside the game keeps the installed language (English on a first setup). Fixed on the way: a release copy with DLC packs called its files out of date at every start, because the start check compared the pack suffix as a converter change.
- Number separators [code + data, 2026-12-29]: retail's language setup 8290E680 (called at boot and by SetLanguage,
  b1165) reads the string `ID_COMMON_NUMBER_FORMAT` (the hash at 0x830BC110 or a cached copy at 0x830BC114) and parses
  it into the table at 0x82FDE250 (decimal point, group separator, group size): '.', ',', space and 0xA0 are
  separators, the first one is the group separator and its position the group size, a later one the decimal point;
  both start as '-' and the size as -1. With no string it uses its built-in "XXX,XXX.XX". The disc's patterns:
  English "XXX,XXX.XX", Dutch / German / Italian / Spanish "XXX.XXX,XX", French "XXX XXX,XX" (no-break space).
  Ours: `NumberFormat::from_pattern` / `NumberFormat::current` (`fe_language.rs`), used by the HUD, contest, end
  dialog, crossbar (poster, career stats) and challenge map hosts. A mod's `text/<language>.json` can set its own
  pattern. Fixed on the way: `NumberFormat::float` now groups the integer digits like retail's 8290E370 (1234567.5 at
  2 decimals is "1,234,567.50", was "1234567.50"); `fe_language::tests` cover the patterns.

Mods: the setting file and `SKATE_LANGUAGE` pick the language; the files under `menu-movies/languages/` are plain
label -> text JSON. A running mod adds or replaces strings with `text/all.json` (every language) and
`text/<language>.json` (`text/french.json`...), label -> text, read by `modding/text.rs`: the language file over the
all-languages file, mods in id order (a later id wins), over the disc language and the engine strings. The set is
read again when a mod starts, stops or changes its files, so a disabled mod's text goes with it; a movie already
loaded keeps its text until it loads again. A bad file is skipped with a warning naming it. Lua (2026-12-29): `sdk.text.get(id)` returns the text shown for a string id (the chosen language, running mods' text over it; a native lookup the game installs, `skate_mods::text`), `sdk.text.set(id, text)` puts this mod's text over its files (nil removes it; dropped when the mod stops, `modding/text.rs` `set` / `merge`), `sdk.text.language()` gives the language id; capability `text`. Movies and screens built after a set pick it up. Open: a mod language that is not on the disc (the setting only offers the disc's six).

## Verification

- `tools/test_language_charset.py`: records paired by hash with extra separators in the pool; values through the
  character table.
- Scan of the disc (2026-12-26): French 13,536 filled strings, German / Italian / Spanish / Dutch 13,534; samples
  `ID_COMMON_YES` "Oui", "Ja", "Sì", "Sí", "Ja".
- `language::tests`: the choice order (env, setting, system, English) and fallback, the locale map; the overlay keeps English where a language is empty and falls
  back to English without its file.
- In game (DownTown, ots_dwtn_01, SKATE_LANGUAGE=french, install 3c90f7f0, 2026-12-26): the challenge HUD reads
  "Score cible", "Record personnel", "Prends le spot" with the retail menus on (178 movies, stage ready). Two bugs
  found on the way and fixed: the menu set's reader stayed at version 15 while setup writes 16 (menus off after a
  refresh; `test_the_game_reads_the_manifest_version_setup_writes` now ties them), and the menu set's early load read
  its text before the language was chosen, which fixed English (`language::init` now runs before
  `retail_menu_movies::begin_early`, and an early read no longer fixes the choice).

## NOT RETAIL YET / open

- The system language comes from the OS's preferred locales, the nearest thing to retail's console language; which
  locale retail prefers when the console language and region disagree is not checked.
- FE 47 LanguageSelect is ported (`language_select.rs`, wired in `retail_menu_stage.rs`): it opens once at start,
  preselected to the start language (the system language when no setting or `SKATE_LANGUAGE` names one); Up / Down
  wrap through the rows and set the row as the screen state, A sets the row's language, and 10 s without a key closes
  it keeping the language (any key restarts the timer). A change takes effect at once: `language::set` swaps the
  table and bumps `language::revision`, and every loaded movie's text (`TextAssets::sync_language`, run each
  advance) and the menus' text table rebuild from their English base with the new language and the mods' strings
  over it. Like retail the choice is not saved; `settings/language.json` still sets the start language.
  The start waits on it as retail's boot flow does (826FDD70 language, 826FDE48 ESRB, 826FDEF0 logo movie): black
  behind it, the world step held, then FE 5, the `ea_intro` movie and a new career's screens. A screen that cannot show within 5 s is skipped.
  FE 5 ESRB (`bootflow/esrb`, init 82608E00) shows the rating and copyright texts on black; its update 82608E38 adds
  the frame time and lets the boot flow go on at 4000 ms [code]. Ours counts from when the screen is up
  (`EsrbScreen`). NOT RETAIL YET: whether a button closes it early (its input slot is not read), and the movie's
  `PALMode` layout for European discs (ours always shows the `esrb` one).
  `SKATE_LANGUAGE_SELECT=0` and `SKATE_AUTOPILOT=1` skip both screens (ours, for test runs). NOT RETAIL YET: the
  row the screen starts on (its enter is not read; ours starts on the current language), and its look is not
  checked against retail. Its row table (0x821FC8D4, dumped 2026-12-29) lists rows 0..5 as language ids 0, 1, 3, 2, 4, 5 (English,
  French, Italian, German, Spanish, Dutch); confirm (button 2) maps the row through it and calls SetLanguage 82D08330.
  When retail opens the screen (research b1198, checked the store, the 560-byte test, the 10000 ms timeout and
  the magic): on every cold boot. The flag's only writer, the boot handler 826FDAF8 (`stb r11,56(r3)`), copies byte +12
  of a type 19 flow message posted once at startup by 826D5788; that byte starts at 1 and changes only when the
  title's launch data is exactly 560 bytes, which the game itself writes before relaunching (826D61F0: magic
  0x536B3820 "Sk8 ", byte +4 = 0, the current language at +552). So the screen is skipped only on a self-relaunch; it
  does not depend on the console language, region or a save. The screen closes itself after 10000 ms without input
  (82639400), keeping the boot-time language (82D08010, the console language); rows move with buttons 12 / 13, button
  2 sets the row's language. The choice lives in RAM only (no save write found). No options-menu route to screen 47
  was found [code]; how it looked in retail is not confirmed by a video or play report.
- Glyphs (checked 2026-12-29 against the exported fonts, install 8827983e): every accented letter the five tables use is in the fonts (182 to 183 codepoints each). They add only three characters the fonts lack, 6 uses in all: U+2009 thin space (Dutch 1, Italian 1, Spanish 3), U+2002 en space (Spanish 1), U+00B4 acute accent (Dutch 1). The English table already uses 70 characters the fonts lack, in 3 strings. A missing character draws the font's U+FFFF glyph (apt_text.rs); what retail draws there is not checked.
- Number separators: 8290E680 uses its built-in pattern when the language entry's w2 (0x82FDE28C) is 2; the entries'
  w2 values were not dumped, so which language that is is not checked (ours always reads the language's pattern).
  That the hash at 0x830BC110 is `ID_COMMON_NUMBER_FORMAT` is from the data (the only number pattern string in every
  table), not read from the image.
- Not following the setting yet: the memcard texts (`LOCALE_*.loc`, the Xbox storage-device prompts; no PC screen uses them). Subtitles exist only in
  English on the disc.
