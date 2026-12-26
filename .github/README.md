# Asmoretto

Asmoretto turns the Windows folder of one particular game **that you own** into an Android app (APK, arm64-v8a) for your own phone. Its scripts read the folder; a new player, written in Rust for this project, shows the content on the phone.

> **You must own the game.** This repository holds no file, picture, sound, text or code of it, and Asmoretto does nothing without your own copy.
>
> **Do not share or publish the finished app.** The APK you make contains the game's files. It is for you alone and only.
>
> THIS PROJECT ONLY EXISTS BECAUSE I WANTED TO PLAY THIS GAME ON MY PHONE. PLEASE SUPPORT INDIE DEVELOPERS BY BUYING THEIR GAMES <3

- **Tested with a single version of the game: Steam build 27430232.** Any other version may be refused or miss parts.
- Not made, supported or approved by the makers of the game. All rights to the game stay with them.
- Encrypted or copy-protected files are never opened; the script stops instead.

## Make the app

You need 64-bit Windows 10 or 11 and about 2.5 GB of free space. Nothing has to be installed, and no internet is needed after the download.

Take **one** of these two from the **Releases** page:

- **`Asmoretto-….zip`** (recommended): unzip it, then drag the game's folder onto **Port to APK.bat**. The app is `out/Asmoretto.apk`.
- **`Asmoretto.exe`**: the same in a small window. Put it in a folder of its own, open it, choose the game's folder and press **Make the app**. `Asmoretto.apk` is saved next to it.

Then copy `Asmoretto.apk` to the phone and open it there (Android 9 or newer, 64-bit). The game's folder is only read, never changed.

Windows may show a warning, because these files are new and not signed. If you trust them, click **More info > Run anyway**. Leave your antivirus on.

"Source code (zip)" and **Code > Download ZIP** hold the code only and do not work on their own. To run from the code, see [docs/BUILDING.md](../docs/BUILDING.md).

**Keep `signing.key` private and safe.** It is made on the first run when there is none, next to `Port to APK.bat` or `Asmoretto.exe`. Apps signed with the same key update each other and keep the saved game, so put it next to a newer version of Asmoretto before you start that one.

## Check the files

`SHA256SUMS` lists the SHA-256 of the two downloads and of the phone part inside them.

- Windows (PowerShell): `Get-FileHash Asmoretto.exe`, then compare
- Linux, macOS, Git Bash: `sha256sum -c --ignore-missing SHA256SUMS`, with the downloaded files next to it

The APK is different for everybody, because it is signed with your own key. Its SHA-256 is shown at the end and written next to it, as `Asmoretto.apk.sha256`.

## What is where

| Folder | What it is |
| --- | --- |
| `port_to_apk.py`, `tools/` | read the game's folder, pack its content, write and sign the APK |
| `src/` | the player (Rust, macroquad) |
| `android/` | the small Android part and the script that builds it |
| `docs/BUILDING.md` | how to build and test the player |

Names in the code that begin with `T_`, `CS_`, `WB_` and the like are the names the player looks its content up by. Some are replaced by neutral words when the content is packed.

## Contact
For bugs and questions, open an issue. 
For private matters, or if you are the developers of the game: deltaintegrale.pardon915@passfwd.com

## Note

This project is a personal experiment, made with Claude. It is not a polished product, and it may break or be abandoned at any time. It is not supported by the makers of the game, and if you're the devs and want me to stop, let me know.

*If an official Android version of the game is released, this project will be discontinued.*

## License

[GPL-3.0-only](../LICENSE). The libraries it uses are listed in [THIRD_PARTY.md](../THIRD_PARTY.md). The license covers this project's code only, not the game.
