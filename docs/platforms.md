# Windows, Mac and Linux

One Rust program with a part for each system in `src/os`. Speech, Claude, the guard, memory and the instant commands are the same code everywhere.

## What has been tested

| System | State |
| --- | --- |
| Windows 10 and 11 | Unit tests, a live run in the real app and 18 tasks with the real model |
| Linux with X11 | The whole test suite and a live run in a container |
| Linux with GNOME on Wayland | The window, click and picture tests in a container |
| Linux with another Wayland desktop | Untested. Only apps that run through XWayland can be seen and clicked |
| macOS 15 and newer | Compiles and passes the linter. Nobody has run it on a real Mac yet, so treat it as a beta |

## How each one works

| | Windows | macOS | Linux X11 | Linux GNOME Wayland |
| --- | --- | --- | --- | --- |
| Read controls | UI Automation | Accessibility | AT-SPI | AT-SPI |
| Click and type | Posted messages, then real input | Accessibility, then events sent to the app | XTest | GNOME extension |
| Takes its own voice out of the microphone | Yes | Only while reading aloud | Yes | Yes |
| Pictures | Window capture | ScreenCaptureKit | XComposite | GNOME extension |
| Words in pictures | Windows text reader | Vision | Downloaded text models | Downloaded text models |
| Esc twice to stop | Yes | Yes | Yes | Say "stop" or press the button |

On GNOME with Wayland, Zephyr adds a small extension to your own account on first start. Sign out and in once so GNOME loads it.

On a Mac, the first start asks for Microphone, Accessibility, Screen Recording and Input Monitoring. The talk key is Right Option, because Mac laptops have no Right Control key.

## Where things are kept

| | Settings, history and models | Program |
| --- | --- | --- |
| Windows | `%LOCALAPPDATA%\Zephyr` | `%LOCALAPPDATA%\Programs\Zephyr` |
| macOS | `~/Library/Application Support/Zephyr` | `~/Applications/Zephyr.app` |
| Linux | `~/.local/share/Zephyr` | `~/.local/lib/Zephyr` |

Set `ZEPHYR_DATA` to use another data folder.
