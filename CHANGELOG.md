# Changelog

## Unreleased

- Zephyr stops if any model other than Claude Haiku 5.5 answers
- The first part of a longer request starts while you are still talking, and is taken back if you change your mind
- Several simple things in one request, such as "open Notepad and open Calculator", run without Claude
- Words and shapes in games, canvases and other bare windows are read on your PC, so Claude can click them by number
- Pictures show only the part that matters, and a picture that has not changed is not sent again
- You can talk a question over in your own words, instead of only picking one of its choices
- Say where Zephyr's box should go, such as the middle of the screen, and watch the pointer carry it there
- "Okay send" sends. Zephyr presses enter, checks that the message left, and clicks Send if it didn't
- "Move Zephyr to the left" stays on the same monitor and uses the left side of the window. Say "left monitor" to change monitors
- Play, pause, full screen, mute and show desktop check how things are first, press only if needed, and check again. Asking twice no longer undoes it, and Zephyr says a video is playing only when it is

## 1.0.0

The first public version.

- Talk to your PC, and a second pointer clicks and types while you keep using yours
- Speech is understood on your PC
- Calls, masterminding, reminders, memory, history and undo
- A guard that checks each step against what you asked
- Uses your own Claude API key
- Updates only from releases
