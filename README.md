# Temp Folder Manager

A fast, self-hosted web app for a temporary folder. Add files in the browser or drop them into the folder directly. Each file gets a countdown from the time it entered the folder, then moves to the system trash or is deleted permanently.

The server is a native Rust binary. The UI is static HTML, CSS, and Web Awesome. Node, Docker, and Tailwind are not required to run it.

## Requirements

Install these before the first local run:

- Git
- [Rust](https://rustup.rs/) 1.85 or later, including Cargo. This project uses the 2024 edition.
- A current web browser

On Windows, also install the MSVC C++ build tools. The default Windows Rust toolchain needs that linker:

1. Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/).
2. Select the **Desktop development with C++** workload, or the MSVC and Windows SDK components.
3. Open a new terminal after the install so `cargo` can find the linker.

On Linux, install a C compiler such as `gcc`.

Node.js, npm, Docker, and Tailwind are not part of the local setup.

## Local setup

Run these commands from the project folder. The app reads `.env` and `settings.config` from the current directory.

### 1. Get the source

```powershell
git clone https://github.com/alfred-delacosta/temp-folder.git
cd temp-folder
```

If you already have the repository, open a terminal in that folder.

### 2. Create the `.env` file

Copy the example file:

```powershell
copy .env.example .env
```

On Linux:

```bash
cp .env.example .env
```

Edit `.env` and set the values you want. The example file looks like this:

```env
HOST=127.0.0.1
PORT=8787
TEMP_DIR=./temp
DATA_DIR=./data
PASSWORD=
```

| Key | What to set | Default |
|---|---|---|
| `HOST` | `127.0.0.1` keeps the app on this computer. Use `0.0.0.0` if other devices on the LAN should reach it. | `127.0.0.1` |
| `PORT` | Listen port, from 1 to 65535. | `8787` |
| `TEMP_DIR` | Folder the app manages. A relative path is resolved from the folder you start the app in. | `./temp` |
| `DATA_DIR` | Folder for the file index and saved Settings. Keep this outside the temp folder. | `./data` |
| `PASSWORD` | Optional login password. Leave it empty to open the app with no login. | empty |

Rules for the file:

- Use one `KEY=value` pair per line.
- Lines that start with `#` are comments.
- Quotes around a value are optional.
- Keys are not case-sensitive.
- Restart the app after you change `.env`.
- `.env` and `settings.config` are local files and are not committed.

You can use `settings.config` instead of `.env`. Copy `settings.config.example` to `settings.config` and edit it the same way. If both files set the same key, `.env` wins. If neither file exists, the defaults in the table above are used.

The app creates `TEMP_DIR` and `DATA_DIR` on startup if they are missing.

### 3. Run the app

For local development:

```powershell
cargo run
```

That command builds a debug binary and starts the server. Keep this terminal open while you use the app. Stop it with `Ctrl+C`.

For a release build:

```powershell
cargo build --release
.\target\release\temp-folder.exe
```

On Linux, the release binary is `./target/release/temp-folder`.

Start the release binary from the folder that contains your `.env` file. The release build includes the web UI. The debug `cargo run` build reads the UI from the `web` folder, so run that command from the repository root.

### 4. Open the app

When the server starts, the terminal prints a line like:

```text
Temp Folder Manager listening on http://127.0.0.1:8787
```

Open that address in a browser. With the default settings, it is `http://127.0.0.1:8787`.

On first run, the timer is on, files expire after 24 hours, and expired files go to the system trash. Change the timer, deletion mode, password, and temp folder on the Settings screen. Use **Browse** to choose the folder. Those Settings values are saved in `DATA_DIR`. A folder or password saved in Settings overrides the matching `.env` value. Host and port always come from `.env` or `settings.config`.

## Configuration

| Key | Purpose | Default |
|---|---|---|
| `HOST` | Bind address. Use `0.0.0.0` on a LAN or VPS. | `127.0.0.1` |
| `PORT` | Listen port | `8787` |
| `TEMP_DIR` | Folder the app manages | `./temp` |
| `DATA_DIR` | Index and saved settings, kept outside the temp folder | `./data` |
| `PASSWORD` | Optional. Empty means no login. | empty |

Timer length, trash versus permanent delete, and the managed folder are set on the Settings screen. Use Browse to choose the folder.

## Screens

- **Upload.** Drop files or choose them. They land in the temp folder and start their timer.
- **Explorer.** See every file, its countdown, and the actions Delete, Open, Open in folder, and Download.
- **Settings.** Set the timer, deletion mode, optional password, and temp folder with Browse.

Open and Open in folder run on the computer hosting the app. From a phone, use Download to get the file.

## Icons and install

The app icon is the paper shredder mark. The same icon is used for the browser tab, the header, the sign-in screen, Android home screens, and iOS home screens.

On Android Chrome, open the app and use **Install app** or **Add to Home screen**. On iPhone or iPad, open the app in Safari, tap Share, then **Add to Home Screen**. A Progressive Web App install needs the app to be served from `localhost` or HTTPS.

The icon files live in `web/` and `web/icons/`. To rebuild them from the master logo, run `python assets/logo/generate_icons.py` with Pillow installed.

## Public hosting

Bind `HOST=0.0.0.0`, set a `PASSWORD`, and put the binary behind your firewall or a reverse proxy if you need HTTPS. Docker is not used.

## Tests

```powershell
cargo test
```

Unit tests cover program logic such as config, timers, path safety, and deletion decisions. They do not cover HTTP traffic or operating-system libraries.
