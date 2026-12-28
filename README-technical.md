# Calypso technical guide

[Quick start](README.md) · [Detailed user guide in French](README.fr.md) · [Scripting reference in French](docs/scripts.md) · [Development notes](TODO.md)

Calypso uses Rust, egui and eframe with OpenGL on Wayland or X11. The English translation and the application icon are embedded in the binary.

## Run the AppImage

Download the AppImage and the matching `.sha256` file from the [same release](https://github.com/Antidote1911/calypso/releases/latest). In a directory containing just that pair, run these commands.

```sh
sha256sum --check Calypso-*.AppImage.sha256
chmod +x Calypso-*.AppImage
./Calypso-*.AppImage --version
./Calypso-*.AppImage
```

If FUSE is unavailable, run `APPIMAGE_EXTRACT_AND_RUN=1 ./Calypso-*.AppImage`. This extracts a temporary copy at each launch. Keep the AppImage at a stable path if you register it as the default file manager or enable autostart.

On systems with the Packarch repository enabled, install the native package with `sudo pacman -Syu calypso`.

## Build and install

Use a recent stable Rust toolchain with Cargo, a C/C++ toolchain, Make, pkg-config and the Wayland development files. The [release workflow](.github/workflows/release.yml) lists the Ubuntu build packages and the tested Rust version. Cargo uses the committed lockfile and writes build products to `target/`.

```sh
make build
./target/release/calypso --version
./target/release/calypso "$HOME/Pictures" "$HOME/Documents"
```

With no paths, Calypso restores the previous session when enabled. The first path sets the source and the second sets the destination. Use `--list-commands` for script command names, shortcuts and IDs, or `--veille` for the optional background service.

- `make install` installs the binary, desktop entry and icon under `~/.local`. Include `~/.local/bin` in the desktop session’s `PATH`.
- `make install DESTDIR="$PWD/target/package" PREFIX=/usr` stages a system package without changing the running desktop.
- `make dist` creates a Linux tarball with the native executable, source and documentation.
- `make appimage` builds an x86_64 AppImage and a SHA-256 file in `target/appimage/`. It requires curl, desktop-file-utils and sha256sum. The [packaging script](packaging/appimage.sh) checks both downloaded tools against pinned hashes, links liblzma statically and runs the packaged executable without FUSE.

## Optional desktop tools

The AppImage uses the host’s graphics drivers and desktop services. Install the relevant tools on the host if a feature is unavailable.

| Feature | Tools |
| --- | --- |
| Open files, terminals and desktop launchers | `xdg-open`, `xdg-terminal-exec`, `gio` |
| Remote folders and volumes | GIO, GVFS with the relevant backends, FUSE, OpenSSH and `timeout` |
| Stored credentials and SSH keys | `secret-tool`, `ssh-add` |
| Video thumbnails, playback and audio | `ffmpeg`, `ffprobe`, `ffplay` |
| PDF and office previews | Poppler’s `pdftoppm` and `pdfinfo`, LibreOffice |
| Additional image formats and metadata | `avifdec`, `heif-convert`, `djxl`, `dcraw_emu`, `magick`, `exiftool` |
| 7z, encrypted ZIP and additional archive formats | `7z`, `bsdtar`, `xorriso`, `unrar`, `rar` |
| Indexed search, properties and printing | `plocate`, `file`, `getent`, `lp` |

## Settings and logs

Preferences and saved sessions live in `$XDG_CONFIG_HOME/calypso/preferences.json`, normally `~/.config/calypso/preferences.json`. The transfer journal is stored alongside it in `transferts.json`. Local translations in `langues/<code>.txt` under that configuration directory can extend or override the built-in dictionary. Restart after changing languages.

## Test and release

- `make check` runs rustfmt, Clippy with warnings treated as errors, and the Rust tests. Some tests exercise optional tools only when installed.
- `make check-network` tests local FTP and SFTP in isolated D-Bus sessions. It needs Python with pyftpdlib and Paramiko, OpenSSH, D-Bus, GVFS and FUSE.
- `cargo test --locked mesure_themes -- --ignored --nocapture` measures icon lookup using the installed themes.

The version in `Cargo.toml` drives both **F1** and `calypso --version`. Update it and `Cargo.lock` together, run the checks, and commit the changes. Push a matching tag of the form `vX.Y.Z` to trigger [Linux AppImage](.github/workflows/release.yml). A mismatched tag stops the build. After testing, GitHub Actions publishes the AppImage and its checksum on the tagged release.
