# Contributing

Thanks for your interest. Asmoretto is a personal experiment, maintained in spare time, so answers can take a while and not every idea will be accepted.

## Rules

- **Never post files of the game**: no archives, images, sounds, texts, extracted data or saved games, and no finished APK. This applies to issues, comments and pull requests.
- **Never post your `signing.key`.**
- Do not ask for a copy of the game, and do not share one.
- Do not write the game's name in the code, in issues or in pull requests.
- Asmoretto does not open encrypted or copy-protected files. Changes that bypass a protection are refused.

## Report a problem

Search the existing issues first. If yours is new, open one with:

- the version of Asmoretto, and which download you used (zip or `Asmoretto.exe`),
- the Steam build of your game (Steam > right-click the game > Properties > Updates),
- your Windows version, or the phone model and Android version if the problem is in the app,
- what you did, what you expected and what happened instead,
- the complete message shown by Asmoretto. Remove your user name or private folders from the paths.

Only Steam build 27430232 has been tested. Problems with other builds can be reported, but may not be fixed.

## Suggest a change

Open an issue before starting anything large, so that nobody works for nothing. Small fixes can go directly into a pull request.

The player should behave like the original game. Changes to its rules, images or sounds are out of scope.

## Change the code

1. Fork the repository and create a branch for your change.
2. Set up the tools as described in [docs/BUILDING.md](docs/BUILDING.md).
3. Make one change per pull request, and keep it small.
4. Test it (see below).
5. Open a pull request that says what changed, why, and how you tested it.

Code style:

- Follow the style of the file you are editing.
- Write comments in plain English. Explain why something is done when the code does not show it.
- Start every new source file with `SPDX-License-Identifier: GPL-3.0-only` in a comment.
- Do not commit built files. `.gitignore` only lets listed files and folders through.
- Avoid new dependencies. If one is needed, its license must be compatible with GPL-3.0.

## Test

| You changed | Run |
| --- | --- |
| `src/` | `cargo build`, then `cargo run -- --self-test result.json` |
| `port_to_apk.py`, `tools/` | `python port_to_apk.py "path to the game folder" -o result.apk` |
| `launcher/` | `cargo build --release` in `launcher/`, then a full run of the finished `Asmoretto.exe` |
| `android/` | `android/build/build_phone_part.sh`, then install a new APK on a phone |

The tests need your own copy of the game. If you could not run one of them, say so in the pull request.

## License

Asmoretto is licensed under [GPL-3.0-only](LICENSE). By contributing, you agree that your contribution is published under the same license, and you confirm that you have the right to submit it.
