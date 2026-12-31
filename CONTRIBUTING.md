# Contributing to Rusty Trucks

Thanks for wanting to help! Bug reports, test results and code are all welcome.

## Reporting a bug

Open an [issue](https://github.com/Hailey-Ross/rusty-trucks/issues/new/choose) and pick **Bug report**. The most useful
things to include are what you did, what happened, and which build you have (the launcher shows it).

## Sending code

1. Fork the repository and make a branch from `hails-additions`.
2. Keep each pull request to one topic.
3. Open the pull request against `hails-additions` and say how you tested it.

A few rules keep the project healthy:

- **Skate 3 is the reference.** Features the original game has should behave like the original. Say where your values
  come from (the disc's data, the game's code or a measurement). Extras that Skate 3 doesn't have are welcome as options
  or mods.
- **No game files.** Never add Skate 3 code, data, models, sounds or textures. Players bring their own disc.
- **Tests.** Add a test for new behavior, and run `cargo test --locked` for the parts you touched.
- **Mods.** New systems should be reachable from mods where it makes sense.
- **Documents.** Bigger changes get a page in [`docs/hails-additions`](docs/hails-additions/README.md).

## License

Code you contribute is licensed under the [GNU GPL version 3 only](LICENSE), like the rest of the project.
