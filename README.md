<p align="center">
  <img src="assets/hero.png" alt="Zephyr: talk to your PC and a second pointer does the work" width="100%">
</p>

<p align="center">
  <b>A voice agent for Windows with its own mouse pointer.</b><br>
  Speech is understood on your PC. Claude Haiku 5.5 does the thinking, on your Claude subscription. No API key needed.
</p>

<p align="center">
  <a href="#get-started">Get started</a> ·
  <a href="#what-you-can-say">What you can say</a> ·
  <a href="#calls">Calls</a> ·
  <a href="#masterminding">Masterminding</a> ·
  <a href="#privacy-and-safety">Privacy</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#limits">Limits</a>
</p>

---

> [!WARNING]
> Zephyr is experimental. It controls your mouse and keyboard and can make mistakes, such as clicking the wrong thing or changing a file. Watch it work, keep backups, and press **Esc** twice to stop it. It comes with no warranty, and you use it at your own risk.

Tap **Right Ctrl** and talk. An orange pointer opens apps, clicks and types while you keep using your own mouse and keyboard.

Zephyr looks for an open window or tab first. For installed apps it can click Windows 10 taskbar Search, type the app name and click an exact app result. If it can't verify a match, it looks for another route. It prefers visible controls for navigation, typing and sending. Keyboard input still handles text and actions without a usable button.

Say “keep scrolling” with the feed in front. Zephyr scrolls every five seconds until you say “stop scrolling”, switch windows or take over. Double-tapping Esc also stops the task.

- **Finishes the job.** Ask it to fill in a long form and it keeps going to the last field.
- **Hears you properly.** Two speech models listen together, and Claude uses the context to fix a misheard word.
- **Knows when you mean it.** It tells a request from talk with other people, on your PC and without tokens. Start with "Zephyr" when you want to be sure.
- **Prepares while you speak.** With Live context on, Zephyr looks for matching windows and tabs during speech. With instant commands and Start while I'm talking enabled, it can also click a single visible Cancel, Skip, Dismiss, Not Now, Pause, Mute or Close Popup button before you finish speaking. The app must expose the button to Windows accessibility. Turn off Start while I'm talking to wait for the full request.
- **Read replies aloud.** Talking pauses the reply timer. Zephyr ignores speech that matches the visible answer. Say “Zephyr” first to give a command that appears in the answer.
- **Stays out of the way.** While you talk you see a small sound wave, never your words. The box opens when Zephyr is working or has something to say.
- **Takes corrections.** Say "no, the other one" while it works and it changes course.
- **Can take things back.** Say "undo what you just did", or use the History page.
- **Guards against tricks.** Pages can hide orders for an AI. A guard on your PC checks every step against what you asked and blocks many of these tricks, but not all. See [the guard](#the-guard).
- **Asks before it matters.** Deleting and buying still need approval. You can opt into Direct sends for individual chat messages and Instagram Reels.
- **Routine actions run directly.** Ask Zephyr to close browser tabs, bookmark a page, search or save a document without approving every shortcut. Careful mode keeps the confirmation prompts. A website or app may still ask about unsaved work.
- **Reads pictures itself.** In games, drawings and other windows with no list of buttons, it finds words and shapes on your PC.
- **Uses few tokens.** Many everyday requests never reach Claude, and pictures show only the part that matters.

## Get started

You need Windows 10 or 11, [Git](https://git-scm.com/), [Claude Code](https://code.claude.com/docs/en/setup) signed in with a paid Claude plan, and [uv](https://docs.astral.sh/uv/). A graphics card with about 2 GB of free memory is best for the more accurate speech setting.

```powershell
git clone https://github.com/Neh2332/Zephyr
cd Zephyr
uv sync
.venv\Scripts\python.exe update.py
```

This builds Zephyr, installs it with a Start menu shortcut and opens it. The first start downloads the speech models, about 2.4 GB. If Claude Code isn't signed in yet, Settings opens and says so.

**You don't need an API key.** Zephyr works with your Claude subscription, through the Claude Code sign-in on your PC. What it does counts toward your plan's limits, and it stops before paid credits would be used.

| Control | What it does |
| --- | --- |
| **Right Ctrl**, or the mic | Turns listening on or off. Minimizing Zephyr turns it off until you open Zephyr and turn it on again. A call you started keeps being noted |
| **Ctrl + Shift + Space** | Opens the bar so you can type |
| **Esc** twice, or say "stop" | Stops the current task |
| The X on the bar | Sends it down into its icon by the clock. Click the icon to bring it back. It also comes out by itself for answers, questions and reminders |
| Drag the bar | Moves it anywhere, on any monitor. Double-click to put it back |
| Right-click the tray icon | Opens the menu |

## What you can say

| | Try |
| --- | --- |
| **Apps and windows** | "Open Notepad" · "Move Spotify to my left monitor" |
| **Whole tasks** | "Fill in the rest of this form" · "Star every email from Sam" |
| **Coding agents** | "Open my coding app and ask it to fix the login bug" · "Tell me when the agent is done" (watching agents works with T3 Code) |
| **Reminders** | "Remind me at 4 to call Sam" · "Set a 10 minute timer" · "Remind me every weekday at 9 to stretch" |
| **Memory** | "Remember that my work browser is Firefox" · "Forget my work browser" |
| **Your ways** | "From now on, open links in Firefox" · "I prefer dark mode" · "What have you learned about me?" |
| **Corrections** | "No, the other one" · "I meant Notepad" |
| **Undo** | "Undo what you just did" · "What did you just do?" · "Show me your history" |
| **Files** | "Find the invoice from March" · "Rename these photos by date" · "Put these PDFs together" |
| **Papers** | "Compare these two contracts" · "Add up the totals in this spreadsheet" |
| **Video and pictures** | "Cut the silence out of my newest video" · "Add captions" · "Make these pictures 1080 wide" |
| **Email and calendar** | "Draft an email to Sam saying I'll be late" · "Put lunch with Sam on my calendar for Friday at 1" (you press Send or Save) |
| **To-dos** | "Add call the bank to my to-do list" · "Turn my last call into to-dos" |
| **Research** | "Look up the three best paper cutters and write a report with sources" |
| **Forms and tables** | "Fill in this form from clients.xlsx" · "Save this table to Excel" (it never submits a form) |
| **Routines** | "Let me show you how to file an invoice" · "Do the invoice routine for every row" |
| **Print, scan and codes** | "Print the quote" · "Read this QR code" |
| **Commands and app scripts** | "Run the command git status" · "Use a script to export every layer in Photoshop" (you see and approve each one) |
| **Drawing** | "Draw me a 3D chessboard in Paint" |
| **Reaction games** | "Do the reaction test" · "Click as soon as it turns green" · "Press space whenever something pops up" · "Do the aim trainer" · "Do the sequence memory test" · "Do the verbal memory test" · "Click the numbers in order" · "Remember each number and type it back" |
| **Puzzles** | "Solve this sudoku" · "Draw a perfect circle" · "Get through the maze" · "Do the word search" · "Keep clicking it 200 times" |

<table>
  <tr>
    <td width="50%"><img src="assets/asking.png" alt="Zephyr showing a prompt and asking before it presses Enter"></td>
    <td width="50%"><img src="assets/reminder.png" alt="A reminder with Done and 10 more minutes buttons"></td>
  </tr>
  <tr>
    <td align="center">You see what will be sent first</td>
    <td align="center">Reminders show up in the bar</td>
  </tr>
</table>

## Calls

Say "start call mode" or press the phone button. Zephyr writes down both sides of the call. When it ends, press **Read notes**, or say "show me my call notes", to read the summary, to-dos and everything that was said.

<table>
  <tr>
    <td width="50%"><img src="assets/call.png" alt="Call mode with separate levels for you and them"></td>
    <td width="50%"><img src="assets/notes.png" alt="The bar saying the notes are ready, with a Read notes button"></td>
  </tr>
</table>

<p align="center"><img src="assets/call-notes.png" alt="Call notes open in Zephyr" width="80%"></p>

Earlier calls are under Settings, Calls. Click one to open it.

Only your microphone can give commands. What other people say is written down and never acted on. During a call, start with "Zephyr" to ask for something.

Tell the people on the call that you're taking notes. Some places require their consent.

## Masterminding

Masterminding is two or more people thinking out loud and building on each other's ideas, with Zephyr in the room learning how you think. Press the brain button or say "let's mastermind".

<p align="center"><img src="assets/masterminding.png" alt="Zephyr answering a question during a masterminding session" width="70%"></p>

- **It listens first.** It speaks up on its own only to say a decision back, point out a clash or ask one question when you're stuck. Replies show in the bar.
- **It keeps a board.** What you decided, what you're still considering, what Zephyr suggested and what's still open stay apart. Its ideas stay suggestions until you say yes. Press **Board** to see it.
- **It's a partner.** Say "Zephyr, what do you think?" for an honest opinion, or type in the bar.
- **It hands the work over.** Press **Copy brief** after a session, or say "make the brief". It writes down everything you want in full detail, adds the whole conversation, and copies it so you can paste it into a stronger AI.
- **It remembers.** Earlier sessions and what it learned about your taste carry over. You can read and remove both under Settings, Masterminding.

People in the room and people on a call are both heard. Only your microphone or keyboard can ask for something to be done on the PC, and only when you say "Zephyr". Everyone should know that you're using it.

## Zephyr-Mem

Zephyr-Mem learns how you like things done while you use Zephyr. There is nothing to set up.

| It notices | So next time |
| --- | --- |
| Rules and likes you say, such as "from now on, open links in Firefox" | It follows them |
| Corrections, such as "no, I meant Outlook" | It gets that request right the first time |
| The steps that finished a task, and what you undid | It takes the short way and skips what you didn't want |
| Which apps you use, for how long and on which monitor | "Open my browser" opens yours |
| Names, apps and available conversation IDs after direct sends | "Text him hello" can use the previous recipient for up to two minutes. A name alone still needs confirmation for a follow-up. |

- **It costs no extra Claude requests.** Plain code on your PC writes and picks the notes.
- **It stays small.** Your rules and the notes that match your request are sent, about 100 tokens at most per request, and each one once per conversation. It keeps 150 notes. Notes you stop using are dropped first.
- **You're in charge.** See, remove or switch it off under Settings, Memory. "Forget the Firefox rule" works too.

**People you message** holds up to 100 contacts locally. You can remove a single entry or use **Forget all**. A conversation ID identifies a chat, and the same person can have several chats. Contact entries contain no message bodies. The activity log and history have separate controls.

## Settings

<table>
  <tr>
    <td width="50%"><img src="assets/settings-voice.png" alt="Voice settings"></td>
    <td width="50%"><img src="assets/settings-memory.png" alt="Memory settings"></td>
  </tr>
</table>

Under **Voice**, pick the language you speak and list names and job words Zephyr should spell right. Zephyr understands English, French, German, Italian, Spanish, Portuguese, Greek, Dutch, Polish, Mandarin, Japanese, Korean, Vietnamese and Arabic. It understands what you say in them. It does not translate.

## Privacy and safety

| Stays on your PC | Goes to Claude |
| --- | --- |
| All sound. It is turned into text and never saved | The text of what you asked |
| Talk it skipped, kept only until Zephyr closes, and how your voice sounds as nine numbers, never the sound |  |
| Settings, reminders, history, and call transcripts | A list of on-screen controls, and a picture when one is needed |
| Which apps you use and for how long. Window titles and what you type in them are never noted | Saved facts and Zephyr-Mem notes that match your request, and how you want it to behave |
| | A masterminding session's text as you talk, with notes from earlier sessions and what it learned about how you think |
| | A call's text, once, for the summary, and its recent lines if you ask for something during it |

- File, video, scan and code work runs on your PC. Claude gets the names, text or numbers it needs to answer you, and still pictures from a video only if you ask what is in it.
- **Direct sends** (Settings, General, Privacy) treats a clear request like "Message Dana: See you Monday" or "Send this Reel to @dana" as permission for one send within 90 seconds. Zephyr checks the visible chat name and message or the Instagram Reel address and single selected recipient. If the app doesn't expose enough information, Zephyr asks. Use unique handles because two people can have the same display name. Careful mode overrides this setting.
- **Live context** in Settings, General samples the active window title, focused control and selected labels locally about every 350 ms while you speak. It keeps up to three distinct states for the request. These text hints can go to Claude with your request. It skips password managers and pauses for Careful mode and call note-taking. It doesn't record a screen video.
- For follow-ups Zephyr can also use the pointer position from the start of speech, a screen summary up to 90 seconds old and the previous request for up to two minutes. Careful mode disables these extra hints. A recent contact can help resolve "send him that one too" when a different Instagram Reel is open. Zephyr checks the destination again before sending.
- **Careful mode** (Settings, General) swaps emails, phone, card and ID numbers for marks such as [email 1] before anything goes to Claude, sends no pictures, always asks before it sends anything, and turns off commands and app scripts. It finds these by their shape, so names, addresses and unusual formats still go through.
- The **activity log** keeps 90 days of what was asked and done, with emails and long numbers left out. You can check it, save a copy, delete it or turn it off.
- It only opens files in your Desktop, Documents, Downloads, Pictures, Videos, Music and OneDrive folders. It makes new files instead of changing yours, and leaves out files that look like sign-ins or keys.
- Usage statistics and crash reports, which Claude's engine normally sends to outside logging services, are turned off.
- It only ever uses Claude Haiku 5.5 at low effort, and stops if another model answers.
- It uses the Claude Code sign-in on your PC. You sign in with Anthropic's own app, and Zephyr never asks for your Claude password. API keys in your environment are ignored, so they can't be billed by accident.
- It won't save passwords, codes or card numbers to memory, and hides requests that mention them in the history.
- The history keeps the last 30 days, up to 200 tasks. You can clear it at any time.
- Everything it keeps is in `%LOCALAPPDATA%\Zephyr`. That folder and the program are locked to your Windows account.

### The guard

A web page, email or document can hide text that tries to give an AI orders. Claude is told to ignore it, but Zephyr doesn't rely on that. Plain code checks every step just before it runs, using what you said and never what a page said.

| It blocks | Unless |
| --- | --- |
| Links, searches and forms that carry your information, even scrambled, to a site you didn't choose | You asked for it to go there |
| Typing, pasting or dragging something from one window into another | You asked for that |
| Sending, pressing risky buttons or typing into a page when you only asked it to read | |
| Commands you didn't ask for, and any command that hides what it does or connects somewhere new | You said the exact command |
| Opening downloaded programs, or turning off Windows protection | You asked for it |
| New memories and tasks for later that came from a page | |
| Private keys, card numbers and folders that hold sign-ins | You said it yourself |

When a page talks to the AI, the guard gets stricter for that task. After three blocks the task stops. You see a short note, never an extra question, and it uses no tokens. If it blocks something you wanted, ask for it in your own words.

No guard catches everything. A broad request such as "do whatever this email says" hands the email more say, and a video playing out loud can be heard as you.

## How it works

```mermaid
flowchart LR
    A[Microphone] --> B[Speech to text<br>on your PC]
    B --> C{Simple request?}
    C -->|Yes| E[Orange pointer<br>and keyboard]
    C -->|No| D[Claude Haiku 5.5]
    D --> E
    E -->|What changed| D
```

With Live context and Start while I'm talking enabled, Zephyr prepares common commands locally. With Live context off, reversible steps like launching an app can start early. Claude is called after you stop. Each step runs as soon as Claude has written it, and Claude then sees what changed on screen.

<details>
<summary><b>Project layout</b></summary>

```text
zephyr/               the app
  app.py              ties everything together
  voice.py            microphone, end of speech, speech to text
  brain.py            Claude, its one tool and which plan pays
  commands.py         requests that run without Claude
  intent.py           tells requests from talk with other people
  tone.py             notes how a voice sounds, as numbers
  shield.py           the guard: decides if a step is safe to run
  flow.py             tracks changes and prepares likely actions during speech
  eyes.py             finds words and shapes in a picture
  pc.py               reads the screen, clicks, types, checks risky actions
  alongside.py        reads the words a typing test shows
  sharing.py          lets you keep typing while Zephyr types
  monitors.py         moves windows between monitors
  puzzles.py          works out puzzles and exact shapes
  reflex.py           clicks targets as they appear
  pictures.py         draws pictures into Paint
  alerts.py           reminders, timers and watching for changes
  calls.py            call mode
  mastermind.py       masterminding: the board, the partner and its notes
  memory.py           saved facts
  mem.py              Zephyr-Mem: how you like things done
  history.py          what Zephyr did and how to take it back
  kit.py tools.py     the file and desk tools, and which hint a request needs
  safe.py             which files may be opened, careful mode, the activity log
  files.py            finds, renames, sorts and converts files
  papers.py           PDF, Word, Excel and PowerPoint
  media.py            video, sound and pictures
  desk.py             drafts, to-dos, research, forms, printing, scanning, codes
  workshop.py         commands and app scripts you approve
  routines.py         learns a job by watching and repeats it
  skills.py           one line of tips about the app in front
  switches.py         play, full screen and mute, checked before and after
  tongues.py          spoken languages, with their yes, no and stop
  store.py            settings and usage on disk
  bar.py              the bar
  settings_window.py  settings
  ui.py glass.py motion.py flight.py   look, blur and animation
tests/                unit tests
tools/bench.py        18 tasks on a simulated PC with the real model
tools/teach_intent.py  teaches intent.py from public recordings and phrases.py
update.py             builds, installs and updates the app
```

</details>

<details>
<summary><b>Develop</b></summary>

| Command | What it does |
| --- | --- |
| `uv run pytest` | Runs the tests |
| `.venv\Scripts\python.exe update.py` | Tests, updates and restarts the installed app. If the new version doesn't start, the old one comes back |
| `uv run --with scikit-learn python tools\teach_intent.py <folder>` | Downloads the public data into the folder, teaches `intent.py` again and prints how well it does. Never uses Claude |
| `.venv\Scripts\python.exe tools\bench.py 2` | Runs the simulated tasks twice and prints times and tokens. Counts toward your Claude plan |

The installed app looks for a new release every half hour without using Claude. When there is one, press **Update** in settings or the tray menu, or say "update yourself". It works in its own copy of the code, so it never touches this folder.

`Start Zephyr.bat` runs it without installing. `Update Zephyr.bat` does the same as `update.py`.

</details>

## Limits

- Zephyr is new and has only been tested on one PC so far.
- While listening is on, Zephyr skips about 6 in 10 things said to other people before they reach Claude. Claude checks the rest, which uses tokens. A request is skipped about 1 time in 100. Say it again, start with "Zephyr", or press **That was for me** under Settings, History.
- Sent messages and saved files can't be taken back. After a restart, undo needs Claude to work out the steps.
- Risky actions are recognized by name, so an icon with no label can get past the check.
- In languages other than English, instant commands are off and everything said while listening is on goes to Claude, so it costs more. The guard reads requests best in English and can block more than it should.
- App scripts for Photoshop, Illustrator, AutoCAD and Blender, printing and scanning have only been tested with stand-ins, not the real apps and machines.
- A routine learned by watching needs the same buttons to be there. It stops and says so when one is missing.
- Some apps and most games ignore its clicks. Windows running as administrator are out of reach.
- Windows has one keyboard focus. When Zephyr has to type, it waits for a gap and holds your keys for a moment.
- Password manager apps are blacked out in screenshots. Browser extension popups are not.
- While listening is on, it plays a tone too low to hear so wireless headsets stay awake.

## Security

Found a hole? Please report it privately. See [SECURITY.md](SECURITY.md).

## Contributing

Bug reports and changes are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and the [changelog](CHANGELOG.md).

## Credits

Video and sound work uses [FFmpeg](https://ffmpeg.org/), which `uv sync` downloads with [imageio-ffmpeg](https://github.com/imageio/imageio-ffmpeg). That FFmpeg build is under the GPL and runs as its own program. It is not in this repository. If you share a built copy of Zephyr, the GPL applies to the FFmpeg inside it.

Speech is understood by these models. Zephyr downloads them from [Hugging Face](https://huggingface.co/handy-computer) on first start, and each keeps its own license:

| Model | By | License |
| --- | --- | --- |
| [Parakeet Unified EN 0.6B](https://huggingface.co/nvidia/parakeet-unified-en-0.6b) | NVIDIA | [NVIDIA Open Model License](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/) |
| [Cohere Transcribe 2.0](https://huggingface.co/CohereLabs/cohere-transcribe-2.0) | Cohere Labs | Apache 2.0 |
| [Smart Turn v3](https://huggingface.co/pipecat-ai/smart-turn-v3) | Pipecat | BSD 2-Clause |
| [Silero VAD](https://github.com/snakers4/silero-vad) | Silero | MIT |

The [Inter](https://github.com/rsms/inter) font is under the [SIL Open Font License](zephyr/fonts/LICENSE.txt).

Zephyr learned to tell requests from talk using parts of these collections, turned into word weights:

- [AMI Meeting Corpus](https://groups.inf.ed.ac.uk/ami/corpus/) and [ICSI Meeting Corpus](https://groups.inf.ed.ac.uk/ami/icsi/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)
- [MASSIVE](https://github.com/alexa/massive) by Amazon, [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/)
- [CLINC150](https://github.com/clinc/oos-eval), [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/)

The [Switchboard Dialog Act Corpus](https://github.com/cgpotts/swda) is used only to test it.

## License

[MIT](LICENSE).

Zephyr is an independent project. It is not made, endorsed or supported by Anthropic. Claude is a trademark of Anthropic. Other product names belong to their owners.
