# Building the player

## Making an app from the code

The repository does not contain the built phone part. Copy the folder `runtime/phone` from the released `Asmoretto-<version>.zip`, or build it as described below. Then, with Python 3.12:

    pip install -r requirements.txt
    python port_to_apk.py "path to the game folder" -o result.apk

`Port to APK.bat` does the same and installs the Python packages by itself.

## On a computer

With [Rust](https://rustup.rs) on Windows: `cargo build`. `cargo run` opens the player in a window. It needs content in `data/`, which this command creates:

    python port_to_apk.py "path to the game folder" --keep

`cargo run -- --self-test result.json` runs an automatic test of the player and writes the result to a file.

## The phone part

`android/build/build_phone_part.sh` (Bash; Git Bash on Windows) builds `runtime/phone`. It needs Java 11 or newer, Python, and a folder with these files. Set `ASMO_TOOLS` to its path:

| File | What it is |
| --- | --- |
| `ecj.jar` | Eclipse compiler for Java, from Maven Central (`org.eclipse.jdt:ecj`) |
| `android-all.jar` | Android's classes, from Maven Central (`org.robolectric:android-all`) |
| `r8.jar` | from Google's Maven repository (`com.android.tools:r8`) |
| `aapt2` or `aapt2.exe` | from Google's Maven repository (`com.android.tools.build:aapt2`), unpacked from its .jar |

Rust needs the phone target: `rustup target add aarch64-linux-android`. The Android SDK and NDK are not needed.

## Asmoretto.exe

`launcher/` (Rust, Windows only) is the window. Build it with `cargo build --release` in that folder. The program reads the release zip from its own end, so the finished .exe is the launcher followed by the zip:

    copy /b asmoretto-launcher.exe + Asmoretto-<version>.zip Asmoretto.exe

The zip holds one folder with `port_to_apk.py`, `Port to APK.bat`, `tools/`, `runtime/phone`, the packages of `requirements.txt` in `tools/pylib`, and Python for Windows (embeddable package) in `runtime/python`.
