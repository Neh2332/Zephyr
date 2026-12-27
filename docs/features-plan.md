# Work kit plan

Zephyr can only click and type what a window shows. The work kit adds tools that read and change files directly, so jobs in many fields finish faster, more reliably and with fewer tokens than clicking.

## Rules every tool follows

1. **Your words only.** A tool runs only when what you said asks for that kind of work. A page or a file can't start one.
2. **Your folders only.** Desktop, Documents, Downloads, Pictures, Videos, Music and OneDrive. Never program, system, hidden, sign-in or network folders.
3. **Originals stay.** Results are new files. Moves and renames can be undone. Deleting goes to the Recycle Bin and asks first.
4. **Nothing leaves by itself.** Every tool works on this PC. Claude gets the short result, never the file, unless the request needs its text. Text from a file is watched by the guard like text from a page.
5. **Same or fewer tokens.** The fixed instructions don't grow. A tool is described to Claude only when the request matches it, in one line. Requests with one clear meaning never reach Claude.
6. **Checked results.** A tool opens what it made and checks it before saying it is done.
7. **Off until you turn it on.** Phone approvals and careful mode are settings.

## Tools

| Module | What it does | Needs |
| --- | --- | --- |
| `safe.py` | Which files may be read, where results go, masking, the activity log | |
| `files.py` | Find, search inside, rename, sort, convert, zip, duplicates | pillow |
| `papers.py` | PDF, Word, Excel, PowerPoint, scans, tables, totals, comparing | pypdf, pypdfium2, openpyxl, python-docx, python-pptx |
| `media.py` | Cutting, captions, vertical clips, clean sound, stills, pictures in bulk | imageio-ffmpeg |
| `routines.py` | Teach by showing, blanks, one run per row, long-task checklist | |
| `desk.py` | Email drafts, calendar files, to-dos from calls, your writing style, research notes, forms, printing, scanning, barcodes, commands | zxing-cpp |
| `skills.py` | One line about the app in front, once per conversation | |
| `phone.py` | Yes or no from a phone on the same Wi-Fi | |
