# Changelog

## Unreleased

- Zephyr is written in Rust now. The program is 89 MB instead of 665 MB, uses about half the memory and its bar shows in 1.6 seconds instead of 5.9 after a cold start. Settings, memory and history carry over
- Copies from before version 2 can't update themselves to it. Install it once from the release
- Works on Linux, with X11 and with GNOME on Wayland. A Mac version is there as an untested beta
- Plays Minecraft Java 26.3 in worlds you host, through a small mod
- Watches what moves. It can film a few seconds of any window and tell you what happened, follow a moving thing with the mouse or keys, and draw a picture line by line
- Works out its own route to a goal. Ask for the end result and it finds the steps, does them and keeps going until it is done or stuck
- Plays games from the screen with real held keys, held clicks and camera turns, with no mod
- Changes Minecraft's music and other sound sliders without Claude
- Thinks harder on puzzles and hard questions, and stays quick on the rest
- "Send it" always sends the draft that is waiting, however you put it, and works with buttons called Steer or Queue
- "Click Save" and "close Notepad" run at once without Claude when only one thing matches
- Asking to close a window no longer asks again
- A setting to stop asking before risky steps. What you ask for is done straight away. The guard against tricks stays on
- Reads its answers aloud in five voices that run on your PC, starting in about a tenth of a second. Talk over it and it stops, and it never takes its own voice for yours. "Read this to me" reads the text you selected
- Follows both sides of a voice call or game chat on your PC, and only takes what you mean for it
- Tells requests from other talk with a small language model that ships with the app
- Dictation: say "start dictating" and it types what you say in any app
- Does more without Claude: any key by voice, "type ...", "again", "a bit more", "too far", and windows in halves, thirds, corners and side by side
- Copies lyrics, articles and other long text from a page on your PC, so Claude never has to write them out
- Copies a whole page, the words in a picture or paused video, a page's link or a whole file. It can change copied text (capitals, bullets, numbering, sorting, swapping words), save it as a file, or type it where pasting is blocked. All of it happens on your PC
- Sets the volume to an exact level
- The pointer and the bar move in step with the screen's refresh, so they stay smooth at 144 Hz. The pointer bends to a new target without stopping, and scrolling is smoother
- Moving a maximized window to another monitor works the first time, and Zephyr says so if a window won't move
- Finds people on Discord without opening a server with a similar name
- The shortcut brings the bar forward every time, and folders in the File Explorer sidebar open when clicked

- Zephyr prefers visible search results, tabs, message fields and Send buttons. It can keep scrolling a feed until stopped by voice.

- Zephyr can click a visible Cancel, Skip Ad or similar button during speech and keeps replies visible while you read aloud.

- Explicit browser tab closures, bookmarks, searches and routine saves skip redundant confirmations. Asking why Zephyr prompted no longer repeats the action.

- Live context tracks focus and selection changes during speech and prepares matching commands before the final transcript arrives.
- Zephyr-Mem remembers people after direct sends. Follow-ups can reuse the previous conversation when its ID matches. Review or remove contacts under Settings, Memory.

- Zephyr uses focus, selection, pointer location and recent screen context for follow-ups. It checks for existing tabs before opening common sites and distinguishes Discord DMs from channels.

- Direct sends can skip the second confirmation for one explicitly requested chat message or Instagram Reel when Zephyr can match the recipient and content

- A power button at the end of the bar quits Zephyr completely. Nothing keeps running, even when a task or Claude is stuck
- Fixed the screen freezing for almost two seconds while Zephyr starts. Speech also loads and answers about a third faster
- Starts sooner after you stop talking. Simple commands such as "open Notepad" and "scroll down" no longer wait for the full pause, and the pointer moves faster
- Works out where to type when you don't say. Zephyr knows which app each open window belongs to, goes back to the one it last typed in, and puts the cursor in the message box
- Draws exact circles, ovals and lines by hand on any canvas, and finds its way through a maze from the picture
- Presses one button or key as many times as you ask, and stops when something else takes its place
- Works out sudokus, word searches, sliding tiles, noughts and crosses and exact text rules on your PC instead of guessing
- Leaves real "prove you're human" checks to you
- Fixed speech never starting on a new install, because the check for missing models stopped the download
- Reacts at once in anything that needs quick reflexes. Zephyr watches a spot or the whole window on your PC and clicks or presses a key when it changes or turns a color, for every round
- Types back what showed for a moment, and clicks numbers or letters in order even after they hide, for every round
- Remembers exactly what came up earlier in a task. Your PC keeps the list instead of Claude, so seen-or-new games are no longer guesswork
- Repeats tiles that light up all at once, also when the board grows, and never mistakes its own clicks for the next pattern
- The "10 more minutes" card shows only for reminders, alarms and timers you set. Other news is a short note that goes away
- Works with your Claude subscription through Claude Code, so no API key is needed
- Damaged, odd or locked files get a plain message, and one bad file no longer stops the rest
- Renaming and moving never replace a file, and spreadsheets keep text such as long numbers as it was
- Filling a form reads every box back, tries a missed one again and tells you what is still wrong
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
- Minimizing Zephyr turns listening off until you open it and turn it on again
- Files: find, search inside, rename, sort, convert and zip, always as new files
- Papers: read, join, split, compare and total PDF, Word, Excel and PowerPoint files
- Media: cut, caption, reshape and clean up video and sound, and change many pictures at once
- Email and calendar drafts you send yourself, a to-do list, research with checked sources, and your writing style
- Forms filled from a spreadsheet, tables saved from any page, printing, scanning, barcodes and QR codes
- Routines: show Zephyr a job once and it repeats it, also for every row of a spreadsheet. It can carry on after a stop
- Double, right and middle clicks, held keys, long drags and curved lines, always with a pointer you can see
- Commands and scripts for creative apps, each shown to you and run only after a yes
- 14 spoken languages, and a list of your own names and job words
- Careful mode, which hides emails and numbers and sends no pictures, and an activity log kept on your PC

## 1.0.0

The first public version.

- Talk to your PC, and a second pointer clicks and types while you keep using yours
- Speech is understood on your PC
- Calls, masterminding, reminders, memory, history and undo
- A guard that checks each step against what you asked
- Updates only from releases
