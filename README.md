# Temp Folder Manager

A fast, self-hosted web app for a temporary folder. Add files in the browser or drop them into the folder directly. Each file gets a countdown from the time it entered the folder, then moves to the system trash or is deleted permanently.

The server is a native Rust binary. The UI is static HTML, CSS, and Web Awesome. Node, Docker, and Tailwind are not required to run it.

## Requirements

- Windows 10 or later, or Linux
- Rust toolchain if you are building from source

## Build and run

```powershell
cargo build --release
copy .env.example .env
.\target\release\temp-folder.exe
```

On Linux:

```bash
cargo build --release
cp .env.example .env
./target/release/temp-folder
```

Open `http://127.0.0.1:8787`.

## Configuration

Copy `.env.example` to `.env`, or copy `settings.config.example` to `settings.config`. If both files set the same key, `.env` wins.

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

## Public hosting

Bind `HOST=0.0.0.0`, set a `PASSWORD`, and put the binary behind your firewall or a reverse proxy if you need HTTPS. Docker is not used.

## Tests

```powershell
cargo test
```

Unit tests cover program logic such as config, timers, path safety, and deletion decisions. They do not cover HTTP traffic or operating-system libraries.
