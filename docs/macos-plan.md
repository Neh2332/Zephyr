# Zephyr for macOS: the plan

Status: planned, not built. Facts were checked on 27 December 2026. Each one is marked **documented**, **reported** (developers say so) or **to prove** (the first test run has to settle it).

## The short version

- One app, two systems. Speech, Claude, the guard, memory, reminders and the settings stay the same code. Only the parts that touch the computer get a Mac version.
- macOS 15 and newer. Apple silicon first. Intel gets its own build while GitHub still offers Intel machines.
- Built and tested on GitHub's Mac machines, with a stand-in for Claude, so no Claude login is ever stored on GitHub.
- It is called a beta until a person with a real Mac has gone through the checklist at the end.

## What was measured before writing this

| Check | Result |
| --- | --- |
| Files that load with every Windows part removed | 6 of 30 today |
| The same, once settings storage and monitors have a Mac version | 18 of 30 |
| Still tied to Windows after that | `pc`, `ui`, `glass`, `bar`, `flight`, `pictures`, `calls`, `app`, `brain`, `launch`, and `mastermind` and `settings_window` only because they load `calls` |
| Test functions that use Windows calls directly | 6 of 187 |
| Turning Mac window positions into Zephyr's and back, 200,000 random boxes on several monitors | no errors |
| Click error from a shrunk picture, 60,000 random points on 5 screen shapes | at most 1.3 points |

## How the code splits

The names used by the rest of the app stay the same. Each system file offers the same functions, and one test fails if either side is missing one.

| Shared part | Windows file | Mac file | Offers |
| --- | --- | --- | --- |
| `pc.py`: steps, lists, risk checks, undo | `win_desk.py` | `mac_desk.py` | windows, controls, click, type, keys, scroll, drag, pictures |
| `store.py` | `win_store.py` | `mac_store.py` | folder, key, start at sign-in, folder lock |
| `ui.py`, `bar.py`, `flight.py`, `glass.py` | `win_glass.py` | `mac_glass.py` | blur, always in front, click-through |
| `calls.py` | `win_sound.py` | `mac_sound.py` | what the computer plays |
| `app.py` | `win_keys.py` | `mac_keys.py` | talk key, shortcut, Esc twice, one copy at a time |
| `eyes.py` | `recognize` | `recognize` | words in a picture |

Windows code is moved first, with no change in what it does. All Windows tests and a real install must pass before any Mac code is added. Then the two files marked `pc` and `ui` are the bulk of the work.

## Every feature, on both systems

### Hearing and talking

| Feature | Windows now | Mac way | Confidence |
| --- | --- | --- | --- |
| Microphone | WASAPI through `sounddevice` | Core Audio through `sounddevice`, needs Microphone permission | documented |
| Speech to text (`voice.py`), both models, Smart Turn, Silero | graphics card or processor | same models, Mac builds exist for both chips. Speed on Apple graphics | to prove |
| Headphones kept awake | quiet tone | same code, Mac device names | to prove |
| Starting while you talk (`flow.py`) | shared | shared, no change | tested on Windows |
| Telling requests from talk (`intent.py`, `tone.py`) | shared | shared, no change | tested on Windows |
| Right Ctrl to talk | key state check | listen-only event tap on modifier changes. Default is **Right Option**, because Mac laptops have no right Control key. Needs Input Monitoring | reported |
| Ctrl+Shift+Space for the bar | `RegisterHotKey` | `RegisterEventHotKey`, no permission | reported |
| Esc twice to stop | keyboard watch | same event tap | reported |

### Seeing

| Feature | Windows now | Mac way | Confidence |
| --- | --- | --- | --- |
| List of controls | UI Automation, read in one go | Accessibility tree, several attributes per call, only what is visible, half a second at most | documented, speed to prove |
| Chrome and Electron apps | page window | set `AXManualAccessibility` on the app | documented |
| Password managers stay hidden | list of programs | list of bundle names, and any field marked secure is never read | documented |
| Picture of a window, also when covered | `PrintWindow` | ScreenCaptureKit for one window | documented, covered windows to prove |
| Picture of the screen without Zephyr in it | hide, take, show | leave Zephyr's windows out, so nothing has to hide | documented |
| Words and shapes in a picture (`eyes.py`) | Windows text reader | Vision text reader, shapes are shared | documented, speed to prove |
| Typing tests (`alongside.py`) | text ranges | text ranges in the Accessibility tree, Vision when there are none | to prove |
| Aim trainer and memory games (`reflex.py`) | fast screen grabs | ScreenCaptureKit stream, 60 pictures a second | documented, speed to prove |

### Files, papers and other jobs

| Feature | Windows now | Mac way | Confidence |
| --- | --- | --- | --- |
| Files, papers, video, pictures, codes, routines, to-dos | shared Python, ffmpeg | shared, with the Mac's own folder names and Trash | to prove |
| Printing and scanning | Windows printing and WIA | `lp` and Image Capture | documented |
| Approved commands | PowerShell | zsh, with its own list of refused commands | to prove |
| Scripts for creative apps | COM | AppleScript, and Blender the same way | documented |
| Languages, careful mode, activity log | shared | shared, no change | tested on Windows |

### Acting

Zephyr's orange pointer is a drawing on both systems. On a Mac the click takes the first of these that works, and checks the screen after each one:

Whichever way is used, the pointer always sweeps to the spot first, so you can see where it goes.

1. Press the control directly. Nothing moves and no window comes forward.
2. Send the click to that app only. The real pointer stays still.
3. Bring the window forward, click, and put your window and pointer back.

Apple's private calls are not used. They work today, but any update can break them.

| Step Claude can use | Mac way | Confidence |
| --- | --- | --- |
| `open` | `NSWorkspace` for apps, pages and settings pages | documented |
| `send` | Enter in the message box, a check that it left, then the Send button | shared logic |
| `bar` | moves Zephyr's own box, with the pointer carrying it | shared |
| `focus` | activate the app and raise the window | documented |
| `move` | set the window's position and size on the other monitor | documented |
| `click` | the three ways above | way 1 documented, way 2 reported with conflicts in Chrome |
| `fill` | set the value directly, otherwise select all and type | documented |
| `type` | keys sent to that app only, so your own typing is not held back | reported |
| `key` | translated, see the table below | documented |
| `typealong` | shared, on top of `type` | to prove |
| `chase` and `echo` | shared, on top of the screen stream. The game has to be in front | to prove |
| `scroll` | scroll events sent to that app | reported |
| `drag` | mouse events. The real pointer is borrowed when the app needs it | to prove |
| `picture` | the drawing is pasted into Freeform, or opened in Preview if Freeform is missing. A Mac has no Paint | to prove |
| `read`, `find`, `shot` | shared, on top of the list and pictures | documented |
| `wait`, `at`, `when`, `remember`, `forget` | shared | tested on Windows |
| `circle`, `box`, `arrow`, `note` | shared drawing in a click-through window | documented |

Claude and the instant commands keep saying keys the Windows way, and the Mac file translates them. That keeps one set of instructions and one set of tests.

| Windows key | Mac key |
| --- | --- |
| `ctrl+a` `ctrl+c` `ctrl+v` `ctrl+x` `ctrl+z` `ctrl+s` `ctrl+n` `ctrl+t` `ctrl+w` `ctrl+shift+t` `ctrl+plus` `ctrl+minus` | the same letter with Command |
| `ctrl+y` | Command+Shift+Z |
| `ctrl+tab` `ctrl+shift+tab` | the same, with Control |
| `ctrl+c` in a terminal | stays Control+C. Copy there is Command+C |
| `ctrl+home` `ctrl+end` | Command+Up, Command+Down |
| `alt+left` `alt+right` | Command+[ and Command+] |
| `alt+f4` | Command+W for a window, Command+Q for "close this app" |
| `f5` `f11` | Command+R, Control+Command+F |
| `win+left` `win+right` `win+up` | set the window's size directly |
| `win+d` | hide the other apps, and bring them back the second time |
| `win+a` `win+shift+s` `win` | Notification Center, Shift+Command+5, Spotlight |
| `delete` | forward delete, except on files, where it is Command+Delete and asks first |
| volume, mute, play, next, previous | the Mac's own media keys |

### Safety

| Feature | Mac way |
| --- | --- |
| The guard (`shield.py`) | same rules. New word lists: Gatekeeper, FileVault, System Integrity Protection, "Open Anyway", Full Disk Access, Screen Sharing |
| Yes or no before sending, deleting or buying | shared. New lists of chat apps, terminals and editors by bundle name |
| Zephyr never clicks a macOS permission window | new rule, blocked by the window's owner |
| Undo and history (`history.py`) | shared. Closing an app it opened uses the close button and never forces it |
| Files locked to your account | folder rights for the owner only |
| Claude sign-in | shared, through Claude Code |
| Only Haiku 5.5 at low effort (`brain.py`) | shared, no change |

### Everything around it

| Feature | Mac way | Confidence |
| --- | --- | --- |
| Bar, orb, answers, alarms (`bar.py`, `ui.py`, `motion.py`) | same drawing. Qt runs on Macs | documented |
| Glass (`glass.py`) | real Liquid Glass on macOS 26 and newer, the older system blur on 15 | documented, inside Qt to prove |
| Always in front, over full-screen apps | a panel that joins every space and never takes the keyboard | reported |
| The X that flies into the icon by the clock (`flight.py`) | flies up to the menu bar icon | to prove |
| Instant commands (`commands.py`) | shared. Settings page names and app names get a Mac list | checked in code |
| Settings window (`settings_window.py`) | shared drawing, with Mac names for keys and permissions | documented |
| You typing while Zephyr works (`sharing.py`) | mostly not needed, since keys go to one app only. When Zephyr has to come forward it waits for you to pause | to prove |
| Monitors (`monitors.py`) | `NSScreen`, flipped into Zephyr's positions | checked in code |
| Call mode: both sides written down (`calls.py`) | a Core Audio process tap, macOS 14.2 and newer, with its own permission | documented |
| Masterminding (`mastermind.py`) | shared, on top of call mode | tested on Windows |
| Memory and Zephyr-Mem (`memory.py`, `mem.py`) | shared. Which app is in front comes from `NSWorkspace` | documented |
| Reminders, timers, watching a window (`alerts.py`) | shared | tested on Windows |
| Telling you when a coding agent is done | reads T3 Code's controls | to prove |
| Clipboard put back after pasting a drawing (`pictures.py`) | `NSPasteboard`, same rule | documented |
| Chime | `NSSound` | documented |
| Start at sign-in | `SMAppService` | documented |
| Updates (`updates.py`, `launch.py`, `update.py`) | see below | to prove |
| Reduce motion and reduce transparency | read from the Mac's own settings | documented |

Every setting carries over: `speed`, `theme`, `shortcut`, `talk_key`, `instructions`, `place`, `microphone`, `silence`, `tidy_speech`, `instant`, `flow`, `screenshots`, `chime`, `hearing`, `learn`, `only_mine`, `claude`, `language`, `words`, `mail`, `careful`, `log`. Only `talk_key` has a different default.

### Not the same on a Mac

These can't be hidden, so the app says them plainly:

- Drawings go to Freeform, since there is no Paint.
- The first start asks for up to five permissions. Windows asks for none.
- A click in some Chrome and Electron pages may bring that window forward for a moment.
- macOS may ask again about screen recording from time to time.
- macOS shows its own sign while Zephyr controls another app.

## Permissions

| Permission | For | Without it |
| --- | --- | --- |
| Microphone | talking | type instead |
| Accessibility, called **System & App Protection Override** since macOS 27.3 | reading and clicking | Zephyr can only answer and open apps |
| Screen Recording | pictures | works from lists only |
| Input Monitoring | the talk key and Esc | use the mic button |
| System audio | call mode | only your own side is written down |

macOS 27.3 came out on 14 December 2026. It asks people to choose which apps Zephyr may control, with a stern warning for "all". Zephyr's first start explains each one in a sentence, opens the right page and carries on when it is granted. Permissions nobody needs yet, such as system audio, are asked for on first use. If one is missing for an app, Zephyr names that app instead of failing silently.

## The maths

**Positions.** Zephyr measures from the top left of the main screen, and so do Mac clicks and controls. Only screens and windows measure from the bottom left: `top = main height - bottom - height`. Vision boxes run from 0 to 1 from the bottom left: `top = (1 - y - h) × height`. Both were run through code with no errors.

**Retina.** A Retina screen has twice the dots of its measurements. If pictures were taken at full dots, one full picture of a 14-inch MacBook Pro would cost 7,668 tokens. So pictures are asked for at measured size, one dot per point:

| Screen | Tokens for a full picture |
| --- | --- |
| Windows, 1920 × 1080, today | 1,196 |
| MacBook Air 13, MacBook Pro 14 and 16 | 1,040 |
| 27-inch 5K | 1,196 |
| A close-up, any screen | 299 |

So a Mac never costs more than Windows does now. Words are read from the full-dot picture on the Mac itself, which costs nothing.

**Time.** Goals per step, each measured by a test and failed when it is twice over:

| Part | Goal |
| --- | --- |
| Speech to text after you stop | 150 ms on Apple silicon |
| Reading a window with 500 controls | 250 ms, stops at 500 ms |
| Picture and its words | 200 ms |
| Pointer | 60 frames a second |

**Memory.** Speech files are 2.4 GB for Best and 0.8 GB for Light. A Mac with 8 GB starts on Light. GitHub's Mac has 7 GB, so tests use Light.

**Test time.** About 12 minutes per run: 3 to set up, 1 for the shared tests, 3 to build, 5 for real apps. The limit is 6 hours per job and 5 Mac jobs at once. Standard Mac machines are free for public repositories.

## Testing with no Mac and no Claude login

| Layer | What runs on GitHub's Mac |
| --- | --- |
| Shared tests | all 536 of today's checks, minus the few that are only about Windows |
| Sides match | every function in a Windows file exists in its Mac file |
| Real apps | TextEdit, Calculator, Finder, System Settings, Safari and Chrome on a local page, and a small window of our own with every kind of control. Each step is checked by reading the app afterwards |
| Speech | a made-up voice from the Mac's `say` command, fed straight to the speech model, and once through a pretend microphone |
| Calls | a tone played by another app must arrive through the tap |
| The bar | screenshots over a normal and a full-screen app, kept with each run so they can be looked at |
| Claude | the real Claude program that ships with Zephyr, pointed at a small pretend server on the same machine with a made-up key. It gives scripted answers, so the whole path is tested and nothing is billed |
| The built app | the finished download is installed and started, and its log must be empty |

No secret is stored on GitHub, and tests from other people's pull requests need approval before they run.

GitHub's Macs already allow control and screen pictures for the test shell, and a job may use `sudo`. Two things they can't show: how it feels to be asked for permission, and macOS 27.3, because GitHub's newest is 27.0.1.

The same scripted answers run on Windows too. If a Claude reply works there and the steps give the same result on the Mac, only the wording of Mac window lists is new to Claude. That last part is checked with real replies on the Windows PC, by feeding Mac lists saved from GitHub to the normal test tool, which costs about the same as one short test run.

## Shipping it

- Each download is a `.app` in a `.dmg`, one for Apple silicon and one for Intel. The Claude and speech parts come separately for each chip, so a single file for both is not possible.
- Zephyr's own code sits outside the app, in its locked data folder, as it already does on Windows. The app itself then rarely changes, and macOS ties permissions to that unchanged app. Permissions should survive normal updates. This is to prove.
- Without a paid Apple Developer account, people must allow Zephyr by hand in Privacy & Security the first time, and grant permissions again when the app itself changes. With an account, Apple checks the download and both problems go away. That is the owner's choice and is not needed to build or test.
- As on Windows, each person uses their own Claude subscription through Claude Code.

## Order of work

Each stage ends with everything passing on both systems, a commit and a push.

1. **Prove the unknowns.** One small test job, before anything else: screen size, Vision, the audio tap, clicks sent to TextEdit and Chrome in the background, a glass panel over a full-screen app, and permission after a code change. Its results can change this plan.
2. **Split.** Move Windows code into its own files. Nothing changes for Windows.
3. **Hear and answer.** Speech, Claude, settings, key and the bar. Zephyr talks but can't click yet.
4. **See.** Windows, controls, pictures, words and shapes.
5. **Act.** Every step in the table, the pointer, keys, undo and the guard's Mac lists.
6. **The rest.** Glass, flight, calls, masterminding, games, drawings, watching agents.
7. **Ship.** First start, builds, updates, screenshots, README.
8. **Real Mac.** The checklist below, then the beta label comes off.

## What could go wrong

| Risk | If it happens |
| --- | --- |
| Background clicks are dropped in Chrome | way 3, and more use of the keyboard and page addresses |
| Reading controls is slow | read the visible part first, use Vision for the rest |
| macOS 27.3 permissions confuse people | clear first start, ask per app, and look into Apple's assistive entitlement |
| Qt and real glass don't mix | the bar's window is made natively and Qt draws inside it |
| Tests pass on GitHub but a real Mac behaves differently | this is why stage 8 exists |
| Vision or the audio tap don't work on GitHub's Macs | they are tested in stage 8, and marked as untested until then |

## Checklist for a person with a Mac

About 20 minutes, on macOS 27.3 or newer, with Claude Code signed in:

1. Install, and go through every permission. Note anything confusing.
2. Talk normally from half a metre away, with and without headphones.
3. Say "open Notes and then write a list" and see Notes open before you finish.
4. Keep typing in one app while Zephyr works in another. Your pointer must not move.
5. Ask for something in Chrome, Safari, Mail and System Settings.
6. Ask it to send a message, and say no.
7. Try "undo what you just did".
8. Join a call and read the notes after.
9. Look at the bar on a normal desktop, over a full-screen video and on a second monitor.
10. Update, and see that nothing asks for permission again.

## Sources

- Apple: [macOS 27.3 release notes](https://developer.apple.com/documentation/macos-release-notes/macos-27_3-release-notes), [permissions in 27.3](https://support.apple.com/en-us/148830), [code signing requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements), [ScreenCaptureKit screenshots](https://developer.apple.com/documentation/screencapturekit/scscreenshotmanager), [audio taps](https://developer.apple.com/documentation/coreaudio/capturing-system-audio-with-core-audio-taps), [sending events to one app](https://developer.apple.com/documentation/coregraphics/cgevent/posttopid(_:)), [glass](https://developer.apple.com/documentation/appkit/nsglasseffectview), [Vision boxes](https://developer.apple.com/documentation/vision/vndetectedobjectobservation/boundingbox)
- GitHub: [runner machines](https://docs.github.com/en/actions/reference/runners/github-hosted-runners), [limits](https://docs.github.com/en/actions/reference/limits), [permissions already granted on the Mac images](https://github.com/actions/runner-images/blob/main/images/macos/scripts/build/configure-tccdb-macos.sh)
- Others: [Electron accessibility](https://www.electronjs.org/docs/latest/tutorial/accessibility), [background clicks, tested by Cua](https://cua.ai/blog/inside-macos-window-internals), [Claude Code sign-in rules](https://code.claude.com/docs/en/legal-and-compliance)
