<img style="vertical-align: middle;" src="data/icons/cz.junction_rs.Junction_Rs.svg" width="120" height="120" align="left">

# Junction Rust

Junction Rust (`junction-rs`, version 1.13.2) lets you choose the application to open files and links.

![screenshot](data/screenshot.png)

<a href='https://flathub.org/apps/re.sonny.Junction'><img width='240' height='80' alt='Download on Flathub' src='https://flathub.org/api/badge?svg&locale=en'/></a>

> **Junction Rust** is a port of Junction to Rust with an [egui](https://github.com/emilk/egui) user interface.
> It is a single native binary (`junction-rs`) without GTK, GJS or D-Bus activation, it detects browser profiles
> and installed web apps, and it can be built for Linux (deb, Arch, Flatpak, AppImage), Windows, macOS and
> [Android](#android) with [`build.py`](#building). Its application ID is `cz.junction_rs.Junction_Rs`
> (`cz.junction-rs.Junction-Rs` on macOS), so it installs next to the original Junction (`re.sonny.Junction`), with its own settings. The original GJS sources are kept for reference in
> [`legacy/`](legacy) until the port reaches feature parity.

## Usage

Set Junction as the default application for a resource and let it do the rest. Junction will pop up and offer multiple options to handle it.

<details>
  <summary>Set Junction as default browser</summary>
  <code>
  xdg-settings set default-web-browser cz.junction_rs.Junction_Rs.desktop
  </code>

Or use the **Set Junction Rust as default for Web** button of the welcome window. Junction Rust checks whether it handles
`http` and `https` links (`xdg-mime query default x-scheme-handler/https`; on Windows the *Default apps* choice):
when it does, the welcome window shows *Junction Rust is default for opening links* instead of the button, and
starting Junction Rust without a link opens the browser chooser right away with an empty location: type or paste a
link and pick a browser, or pick a browser to start it without a link.

</details>

<details>
  <summary>Set Junction as default for all files</summary>
  <code>
   xdg-mime default cz.junction_rs.Junction_Rs.desktop x-scheme-handler/file
  </code>

Please note that this may not be respected by all applications but the command `xdg-open` will.

</details>

<details>
  <summary>Set Junction as default for png</summary>
  <code>
  xdg-mime default cz.junction_rs.Junction_Rs.desktop image/png
  </code>
</details>

<details>
  <summary>Set Junction as default email composer</summary>
  <code>
  xdg-settings set default-url-scheme-handler mailto cz.junction_rs.Junction_Rs.desktop
  </code>
</details>

<details>
  <summary>Set Junction as default folder opener</summary>
  <code>
  xdg-mime default cz.junction_rs.Junction_Rs.desktop inode/directory
  </code>
</details>

<details>
  <summary>API</summary>

Junction has a very simple API that doesn't require any programming. To open any resource with Junction, even if it's not configured as the default application, simply use the following URI format `x-junction://$RESOURCE`. For examples

- `x-junction://https://github.com`
- `x-junction://~`
- `x-junction://file:///etc/os-release`
- `x-junction:///etc/os-release`

You can use this in web pages, the terminal, native applications and anything that is able to open URIs.

If Junction is installed - you can test this in the terminal with `xdg-open "x-junction://file:///etc/os-release"` and in the browser with `<a href="x-junction://file:///etc/os-release">Test Junction URI</a>`.

</details>

## Tips and tricks

<details>
  <summary>Keyboard navigation</summary>

Use the menu or `<Ctrl>?` to learn about Keyboard usage. In the chooser window:

- <kbd>←</kbd> <kbd>→</kbd> move the focus between the applications, or between the window elements
  (menu, location, close button), wrapping around. In the location, they move the text cursor and leave it at its start/end.
- <kbd>↑</kbd> <kbd>↓</kbd> move the focus from the applications to the window elements and back
  (and between rows when there are several).
- <kbd>Tab</kbd> / <kbd>Shift</kbd>+<kbd>Tab</kbd> go through all the elements, forwards / backwards.
- <kbd>Enter</kbd> or <kbd>Space</kbd> opens the focused application or presses the focused button.

The element that has the focus gets a thick ring, in every window, once the keyboard is used; applications out of
view are scrolled to. Clicking with the mouse hides the ring of buttons and fields again.

Preferences, About Junction Rust and Keyboard Shortcuts open in their own windows: close them with <kbd>Esc</kbd>
(also from the chooser window), <kbd>Ctrl</kbd>+<kbd>W</kbd> or the window's close button.

</details>

<details>
  <summary>Open with multiple applications</summary>

Use Middle-click, Ctrl+Click, Ctrl+Enter or Ctrl+Space to keep Junction open - allowing you to open the resource in multiple applications.

</details>

<details>
  <summary>Make Junction appear in the center of the screen</summary>

On GNOME you can make all new windows open in the center using

```sh
gsettings set org.gnome.mutter center-new-windows true
```

See https://gitlab.gnome.org/GNOME/mutter/-/issues/246

</details>

<details>
  <summary>Use Junction from the terminal</summary>

Create a permant alias, for example `alias open="flatpak run cz.junction_rs.Junction_Rs"`.

Then you can use `open my-file`.

See [How To Create Permanent Aliases In Linux?](https://fossbytes.com/alias-in-linux-how-to-use-create-permanent-aliases/)

</details>

<details>
  <summary>Add custom scripts to Junction</summary>

You can add your own script to Junction by creating a `.desktop` file for it in `~/.local/share/applications`.

See https://wiki.archlinux.org/title/desktop_entries (distro agnostic).

</details>

<details>
  <summary>Browser integration</summary>

<!-- Drag the following [bookmarklet](https://en.wikipedia.org/wiki/Bookmarklet) to your browser bookmarks toolbar to create a button to open the current page in Junction.

Bookmarklet: <a herf="javascript:window.location='x-junction://'+window.location">Junction</a> -->

Create a bookmark with the following URL

```
javascript:window.location='x-junction://'+window.location
```

</details>

<details>
  <summary>Browser profiles</summary>

Junction detects the profiles of installed browsers and offers one option per profile:

- **Firefox** and forks (LibreWolf, Floorp, Zen, Waterfox): the profiles of `about:profiles` (`profiles.ini`)
  and the profiles created in a window with Firefox's new profile manager (the toolbar profile menu, stored in
  `Profile Groups/*.sqlite`), also while Firefox is running and when Junction itself is a Flatpak.
- **Chromium** family (Chrome, Chromium, Brave, Edge, Vivaldi): the profiles listed in `Local State`.

Profiles are looked up where the installed package keeps them (`$XDG_CONFIG_HOME` is respected):

| Browser            | Native package                                    | Snap                                             | Flatpak (below `~/.var/app/<id>/`)                |
| ------------------ | ------------------------------------------------- | ------------------------------------------------ | ------------------------------------------------- |
| Firefox            | `~/.mozilla/firefox`, `~/.config/mozilla/firefox` | `~/snap/firefox/common/` + the same              | `.mozilla/firefox`, `config/mozilla/firefox`      |
| Chrome             | `~/.config/google-chrome` (also `-beta`, `-unstable`) |                                              | `config/google-chrome`                            |
| Chromium           | `~/.config/chromium`                              | `~/snap/chromium/common/chromium`                | `config/chromium`                                 |
| Brave              | `~/.config/BraveSoftware/Brave-Browser` (also `-Beta`, `-Nightly`) | `~/snap/brave/current/.config/BraveSoftware/Brave-Browser` | `config/BraveSoftware/Brave-Browser` |

`junction-rs --list https://example.com` prints what was found.

A browser with a single profile is shown as usual. In **Preferences** (main menu) you can, per browser,
ask which profile to use, show the browser only (it picks the profile itself) or hide it, and hide single profiles.

</details>

<details>
  <summary>Always open web links in a browser or profile</summary>

In **Preferences → Web links**, choose a browser or a browser profile instead of *Ask every time*:
`http` and `https` links then open there directly, without showing Junction.
Links opened through `x-junction://…` always ask, so you can still choose when you need to.

</details>

<details>
  <summary>Installed web apps (PWAs)</summary>

Enable **Preferences → Offer installed web apps** to get installed web apps as options for web links:
Chromium web apps (`--app-id=` desktop files) and [Firefox PWAs](https://pwasforfirefox.filips.si/)
(offered only for links inside the web app's scope).

</details>

<details>
  <summary>Settings and debugging</summary>

Settings are stored in `~/.config/cz.junction_rs.Junction_Rs/settings.json` (Flatpak: `~/.var/app/cz.junction_rs.Junction_Rs/config/cz.junction_rs.Junction_Rs/settings.json`).

`junction-rs --list URI…` prints what Junction would offer for each URI (applications, profiles, command lines, icons)
without opening a window. Set `JUNCTION_DEBUG=1` for debug messages.

</details>

<details>
  <summary>Browser profiles with custom desktop files</summary>

See [Profile Manager - Create, remove or switch Firefox profiles](https://support.mozilla.org/en-US/kb/profile-manager-create-remove-switch-firefox-profiles)

If you want to be able to choose the Firefox profile to open the resource with, you can make desktop files for your Firefox profiles in `~/.local/share/applications`.

Here is an example `~/.local/share/applications/firefox-work.desktop`

```ini
[Desktop Entry]
Version=1.0
Name=Firefox work
Exec=firefox -P work --class=firefox-work %u
Icon=firefox
Terminal=false
Type=Application
StartupWMClass=firefox-work
MimeType=text/html;text/xml;application/xhtml+xml;application/vnd.mozilla.xul+xml;text/mml;x-scheme-handler/http;x-scheme-handler/https;
StartupNotify=true
```

Save, run `update-desktop-database ~/.local/share/applications`, enjoy.

[Reference](https://github.com/sonnyp/Junction/issues/9)

</details>

<details>
  <summary>Environment variables in desktop files</summary>

```
# Before
Exec=firefox %u
# After
Exec=env MOZ_USE_XINPUT2=1 firefox %u
```

</details>

## Troubleshooting

<details>
  <summary>I can't distinguish between options with the same icon</summary>

Junction shows the name of each application, browser, browser profile and web app under its icon. You can toggle
`Show App Names` in the menu (or in Preferences), and hover the application with the mouse to display a tooltip.

Otherwise, you can edit the desktop files to use distinctive icons, here are a some tools

- [MenuLibre](https://flathub.org/apps/details/org.bluesabre.MenuLibre) GUI
- [AppEditor](https://flathub.org/apps/details/com.github.donadigo.appeditor) GUI
- [ArchWiki](https://wiki.archlinux.org/title/desktop_entries) advanced

</details>

<details>
  <summary>My app doesn't show up</summary>

If the application was installed via Flatpak, the package manager or an other conventional way, feel free to [open an issue](https://github.com/sonnyp/Junction/issues/new/choose).

Make sure the application desktop file has a `MimeType` key that matches the type of resource you want it to handle. For example if you want the application `~/.local/share/applications/my-custom-browser.desktop` to handle web content; add the following `MimeType=text/html;text/xml;application/xhtml+xml;text/mml;x-scheme-handler/http;x-scheme-handler/https;`.

The `[Desktop Entry]` of the `.desktop` file must be the first section as mandated by the specification.

The desktop filename should be unique. Junction can't display both `/usr/share/applicatins/firefox.desktop` and `~/.local/share/applications/firefox.desktop`. The second overrides the first.

Finally - make sure to run `update-desktop-database ~/.local/share/applications` after installing a desktop file.

</details>

<details>
  <summary>Where are desktop files located ?</summary>

- System `/usr/share/applications/`
- User `~/.local/share/applications/`
- Flatpak system `/var/lib/flatpak/exports/share/applications/`
- Flatpak user `~/.local/share/flatpak/exports/share/applications/`
- Snap `/var/lib/snapd/desktop/applications/`

</details>

## In the media

[linuxlinks.com - Junction – application/browser chooser](https://www.linuxlinks.com/junction-application-browser-chooser/) - 04/2024

[softpedia.com - Nifty and useful app switcher called Junction](https://linux.softpedia.com/get/Desktop-Environment/Gnome/Junction-104196.shtml) - 05/2022

[itsfoss.com](https://itsfoss.com/junction/) - 03/2022

[youtube.com - Junction 1.4 | Choose the application to open files and links](https://www.youtube.com/watch?v=rfVd9bhRWxs) - 12/2021

[linuxunplugged.com - Episode 433 The Lessons of Jellyfin](https://linuxunplugged.com/433?t=3183) - 11/2021

## Translation

If you'd like to help translating Junction into your language, please head over to [Weblate](https://hosted.weblate.org/engage/junction/).

<a href="https://hosted.weblate.org/engage/junction/">
  <img src="https://hosted.weblate.org/widgets/junction/-/junction/multi-auto.svg" alt="Translation status" />
</a>

Thank you for your help!

## Development

Junction Rust needs [Rust](https://rustup.rs) 1.95 or newer. No GTK or other system development packages are needed.

```sh
git clone https://github.com/sonnyp/Junction.git
cd Junction
cargo run -- https://example.com   # the chooser for a link
cargo run                          # the welcome window
cargo run -- --list ~/Documents    # print the options, no window
cargo test --workspace
cargo clippy --workspace --all-targets
```

`junction-rs --version` prints `Junction Rust 1.13.2`; the version is set once, in `[workspace.package]` of
`Cargo.toml`, and used by the program, `--help`, the packages, the Windows installer and the Android app.

Code layout (a Cargo workspace):

- `core/` (`junction-core`): platform independent logic shared by the desktop and Android apps: name and
  version, URI helpers, finding the link in typed or shared text, ordering the offered applications
- `android/`: the [Android app](#android) (`app/`: Java, native Android widgets; `rust/`: the JNI library;
  `test/`: a JVM test of the JNI library and the keyboard navigation)
- `src/`: the desktop app
  - `main.rs`, `cli.rs`: start, command line arguments, `--help` and `--list`
  - `resource.rs`: what is being opened (`x-junction://` unwrapping, URI/path parsing, content type)
  - `settings.rs`: settings stored as JSON
  - `platform/`: finding and launching applications
    - `app.rs`: the options offered (application, browser profile, web app), the same on every system
    - `desktop_entry.rs`: desktop files and `Exec` command lines
    - `linux/`: `applications.rs` (what can open a resource), `browsers/` (known browsers; `firefox.rs` and
      `chromium.rs` read their profiles), `web_apps.rs`, `mime.rs` (`mimeapps.list`), `icons.rs`, `xdg.rs`
      (folders), `process.rs` (launching, also from the Flatpak sandbox), `system.rs`, `default_browser.rs`
    - `fallback.rs`: Windows and macOS (installed browsers, system default application)
  - `ui/`: the egui interface
    - `app.rs`: the application window and its screens; `menu.rs`, `welcome.rs`
    - `chooser/`: the application chooser (`mod.rs`: state, `keyboard.rs`: keys, `view.rs`: drawing), `tile.rs`
    - `nav.rs`: how the keys move the focus; `focus_ring.rs`: showing it
    - `dialogs/`: preferences, about, shortcuts
- `data/`, `packaging/`, `build.py`: desktop files, icons and packages
- `legacy/`: the original GJS app, for reference only

## Building

`build.py` detects the operating system and available tools (Python 3.9+, standard library only):

```sh
./build.py                  # build packages compatible with this operating system
./build.py all              # build every target that can be built here
./build.py --all             # same as 'all'
./build.py deb appimage     # build selected targets
./build.py all --keep-going # don't stop at the first failure
./build.py help              # show help
```

| Target      | Output                     | Needs                                                              |
| ----------- | -------------------------- | ------------------------------------------------------------------ |
| `binary`    | executable for this OS     | cargo                                                              |
| `deb`       | `.deb`                     | Linux, `dpkg-deb`                                                  |
| `arch`      | `.pkg.tar.zst`             | `makepkg`, or Docker with `--docker`                               |
| `flatpak`   | `.flatpak` bundle          | `flatpak-builder` or `org.flatpak.Builder`, freedesktop 26.08 SDK + rust-stable extension |
| `appimage`  | `.AppImage`                | `appimagetool` (`--download-tools` downloads it)                   |
| `exe`       | Windows `.exe`             | Windows, or Linux with `rustup target add x86_64-pc-windows-gnu` and mingw-w64 |
| `installer` | Windows setup `.exe`       | the above and Inno Setup (`ISCC.exe`, on Linux under Wine)         |
| `macos-app` | `Junction Rust.app`        | macOS                                                              |
| `dmg`       | `.dmg`                     | macOS (`hdiutil`)                                                  |
| `pkg`       | `.pkg` installer           | macOS (`pkgbuild`)                                                 |
| `apk`       | Android `.apk`             | Docker (the image brings the JDK, Android SDK + NDK, Gradle and Rust) |
| `android-test` | (runs a test)           | a JDK 17+: runs the Android app's Rust core through JNI in this machine's JVM |

Packages are written to `dist/` as `junction-rs-<version>…` (`--out` to change). Other options: `--debug`, `--target-dir`, `--download-tools`, `--docker`, `--jobs`.

A release build with link-time optimization needs about 1.1 GiB of memory per compiler job. `build.py` therefore
limits the parallel cargo jobs to the available memory (about 1.5 GiB per job, `--jobs N` or `CARGO_BUILD_JOBS`
to override) and, with less than 6 GiB available, uses thin LTO with 16 codegen units; with less than 2.5 GiB
available it builds with a single job and without LTO. A single-job build peaks at about 0.85 GiB (measured), so
it fits on a machine with about 1 GiB available and no free swap. This also applies inside
the Flatpak build, which `build.py` runs with a generated copy of `packaging/flatpak/cz.junction_rs.Junction_Rs.yml`: on a
small machine the Flatpak build was otherwise killed by the kernel's out-of-memory killer
(`Error: module junction: Child process exited with code 137`). Files named `plan.txt` (private notes) are left out
of the sources copied into the Flatpak build. Tests of `build.py`:
`python3 -m unittest discover -s packaging -p 'test_*.py'`.
The packaging templates live in `packaging/`.

The Windows installer registers Junction Rust as a web browser (choose it in *Settings → Apps → Default apps*) and as handler of `x-junction://` links.
On Windows and macOS, Junction currently offers the installed browsers for web links and the system default application for other files.

## Android

`android/` holds Junction Rust for Android. The user interface uses Android's own widgets (Java, no Kotlin or
AndroidX); what it shows comes from the Rust core (`android/rust`, `libjunction_android.so`, built
on `junction-core`) through JNI.

- Opening a `http`/`https` link (or an `x-junction://` link) with Junction Rust, or sharing text that contains a
  link, opens the browser-select window: the link in an editable field, **Copy** and **✕** (close), and the apps
  that can open the link, recently used first. Tap an app (or focus it and press <kbd>Enter</kbd>) to open the
  link in it.
- With a keyboard: <kbd>←</kbd> / <kbd>→</kbd> cycle through the apps or through the window elements,
  <kbd>↑</kbd> / <kbd>↓</kbd> move between the apps and the window elements, <kbd>Tab</kbd> /
  <kbd>Shift</kbd>+<kbd>Tab</kbd> go through everything, <kbd>Esc</kbd> closes the window.
- The launcher icon opens a welcome screen: *Junction Rust is default for opening links* when it is the default
  browser (it then opens the browser-select window right away, with an empty location), otherwise a button that
  asks Android to make it the default browser.

Build it with `./build.py apk` (Android 7.0, API 24, or newer; arm64-v8a, armeabi-v7a and x86_64), which writes
`dist/junction-rs-<version>.apk`. As in Luminance-rs, the APK is built with Gradle in a Docker container:
`android/docker/Dockerfile` (JDK 21, Android SDK 35 + NDK 27, Gradle 8.11, Rust with the Android targets; building
the image accepts the Android SDK licenses) runs `android/docker/build-apk.sh`, which tests the Rust core, runs the
JNI test in the container's JVM, builds `libjunction_android.so` for each ABI (16 KiB page aligned) and then
`gradle assembleRelease`. `build.py` copies the needed sources to `~/.cache/junction-build/android/` first, so it
also works from a network mount that Docker can't see. Caches (cargo, Gradle, the debug signing key) live in the
Docker volume `junction-rs-target-junction-rs-build-android`, so new builds install over old ones.

The APK is signed with that debug key; for a release key set `JUNCTION_KEYSTORE` (a file path),
`JUNCTION_KEYSTORE_PASSWORD`, `JUNCTION_KEY_ALIAS` and `JUNCTION_KEY_PASSWORD`. To open the project in Android
Studio, build the native libraries first (see `build-apk.sh`) into `android/app/src/main/jniLibs/<abi>/`.
`./build.py android-test` runs the JNI test with a JDK on this machine, without Docker.

## Maintainer

<details>
  <summary>Bookmarks</summary>

- [Flathub](https://flathub.org/apps/re.sonny.Junction)
- [Flathub repo](https://github.com/flathub/re.sonny.Junction)
- [Flathub builds](https://flathub.org/builds/#/apps/re.sonny.Junction)
- [Flathub stats](https://klausenbusk.github.io/flathub-stats/#ref=re.sonny.Junction)
- [Flathub API](https://flathub.org/api/v1/apps/re.sonny.Junction)
</details>

<details>

<summary>Publish new version</summary>

- update metainfo and screenshot
- Update version in `[workspace.package]` of `Cargo.toml`, and the release notes in `data/cz.junction_rs.Junction_Rs.metainfo.xml`
- git tag
- flathub

</details>

## Copyright

© 2021 [Sonny Piers](https://github.com/sonnyp)

## License

Junction Rust is free software: you can redistribute it and/or modify it under the terms of the GNU General Public
License as published by the Free Software Foundation, either version 3 of the License, or (at your option) any
later version (`GPL-3.0-or-later`). Please see the [COPYING](COPYING) file.
