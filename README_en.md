[简体中文](README.md) | [**English**](README_en.md) | [繁體中文](README_tc.md)

# Reminder

Reminder is a Windows desktop reminder built with Rust and [fc-gpui](https://crates.io/crates/fc-gpui) for people who spend long hours in front of a computer. It reminds you to take breaks at configurable intervals and also supports one-time and recurring custom message reminders.

## Features

- **Timed break reminders**: Displays a translucent, always-on-top overlay over the work area with the current time.
- **Custom message reminders**: Add, edit, and delete one-time, daily, workday, or specific-weekday messages.
- **Full-screen do not disturb**: Automatically postpones break reminders while a full-screen app is running, avoiding interruptions to presentations, games, or videos.
- **System tray**: Control reminders, open settings, view app information, or exit from the tray menu.
- **Leave mode**: Lock Windows and turn off the display with one click or a global shortcut; break timing resumes automatically after unlocking.
- **Start with Windows**: Optionally launch Reminder when Windows starts.
- **Multilingual interface**: Supports English, Simplified Chinese, and Traditional Chinese, following the system language by default.
- **Portable configuration**: Stores settings and messages in an INI file next to the executable, with no installation required.
- **Lightweight build**: Keeps dependencies to a minimum and enables size optimizations for Release builds.

## Requirements

- A Windows desktop system.
- A Rust toolchain with Rust 2024 edition support. Installing the latest stable version through [rustup](https://rustup.rs/) is recommended.
- MSVC C++ Build Tools and the Windows SDK when using the default MSVC toolchain.

## Build and Run

Run a Release build from the project root:

```console
cargo build --release
```

The executable is generated at `target/release/reminder.exe`; double-click it to start the app. Its display name in the interface is **Reminder**.

You can also run it directly during development:

```console
cargo run --release
```

## Usage

### Tray Menu

After startup, Reminder appears in the Windows notification area with break reminders enabled by default. Right-click the tray icon to access:

| Menu item | Description |
| --- | --- |
| Active | Enable or pause break reminders; select it again to restart the timer. Custom message reminders are not affected by this switch. |
| Messages | Manage custom message reminders. |
| Options | Configure reminders, appearance, shortcuts, language, startup behavior, and more. |
| About | View the app name and version. |
| Leave | Lock Windows and turn off the display. |
| Shut down | Power off the computer. |
| Exit | Quit Reminder. |

> **Warning:** “Shut down” immediately force-closes all applications and powers off the computer without an additional confirmation prompt. Save all your work before selecting it.

### Break Reminder Settings

The Options window provides the following settings:

| Setting | Default |
| --- | --- |
| Activity timeout | 45 minutes |
| Fade duration | 60 seconds |
| Max opacity | 50% |
| Background color | `#2c3e50` |
| Text color | `#ecf0f1` |
| Text size | 56 px |
| Block when a full-screen app is running | Enabled |
| Leave shortcut | `Ctrl+L` |
| Language | Follow system |
| Start with Windows | Disabled |

“Block when a full-screen app is running” only postpones break reminders; it does not prevent due custom messages from appearing.

### Custom Message Reminders

1. Open **Messages** from the tray menu.
2. Click **Add**, select a reminder type, enter the time and message, then confirm.
3. Select an existing message to edit or delete it.

Available reminder types are one-time, daily, workdays, and a specific day from Monday through Sunday.

- One-time reminders use `YYYY-MM-DD` for the date and `HH:MM:SS` for the time.
- Recurring reminders only require a time in `HH:MM:SS` format.
- One-time reminders whose trigger time has passed are treated as expired. Recurring reminders whose trigger time has already passed today are marked as completed for today, so they do not fire immediately after being saved.

### Reminder Overlay and Leave Mode

- Keyboard and mouse input is ignored for the first 3 seconds after the overlay appears to prevent accidental dismissal.
- After 3 seconds, press any key or left-click to dismiss the overlay.
- If a break reminder reaches its configured fade duration without being dismissed, Reminder automatically enters Leave mode, locks Windows, and turns off the display. A custom message reminder simply closes when its duration expires.
- Press `Ctrl+L` by default to enter Leave mode directly. The shortcut can be changed in Options.
- After unlocking, Reminder re-enables Active and restarts the break timer from zero unless you manually paused break reminders.

## Configuration and Logs

- Configuration file: `reminder.ini` in the executable's directory.
- Crash and window error log: `reminder-error.log` in the same directory.
- Make sure the app has write permission for its directory; otherwise, settings and messages may not be saved.

## Technology Stack

- **Rust 2024 edition**
- **fc-gpui 0.13**: Default features disabled, with only `windows-manifest` enabled.
- **windows crate**: Uses Windows APIs for locking, display power, shutdown, the color picker, and other system functions.
- **embed-resource**: Embeds the app icon at build time; `build.rs` generates the icon in pure Rust.
- **Release size optimizations**: Enables LTO, a single codegen unit, symbol stripping, and `panic = "abort"`.
