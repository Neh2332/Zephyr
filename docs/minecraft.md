# Playing Minecraft

Zephyr can play any Minecraft from the screen with the keyboard and mouse. That is slow and can fail on long jobs, so there is also an optional small mod inside the game that does them quickly. [Baritone](https://github.com/cabaletta/baritone) finds the way and digs. The mod crafts, smelts, fights, eats and sleeps, and turns the camera smoothly. The game keeps running while another window is in front.

## Set up

1. Build the pack, or take `Zephyr-Minecraft-26.3.mrpack` from a release.
2. Import it in Prism Launcher or the Modrinth App. It makes its own instance and leaves your others alone.
3. Start it and open one of your worlds.

To build it you need Rust, Java 25 and Minecraft 26.3 installed:

```text
cargo engine minecraft
```

Set `JDK25` to the `bin` folder of Java 25 if it isn't found.

## What you can say

With the game in front, just say it. From another window, add "in Minecraft".

- "Get an iron pickaxe" · "Get iron armor" · "Mine 20 oak logs, then make a chest"
- "Kill 3 zombies" · "Farm" · "Explore" · "Follow Sam" · "Eat" · "Sleep"
- "Save this place as home" · "Go to home" · "Go to 120 64 -300"
- "What's happening?" · "Stop"

These run without Claude. Anything else, such as "get ready for the night", goes to Claude, which gives the mod a list of jobs. Pressing W, A, S or D takes over at once.

It runs from monsters when its health is low, eats, and goes back when it is well again. It can still die.

## Rules

- **Servers.** It plays only in worlds you host. Most servers ban automated play. Hypixel, for one, doesn't allow [anything that automates a gameplay action](https://support.hypixel.net/hc/en-us/articles/6472550754962/). If a server's owner allows it, add its address on a line of its own to `minecraft-servers.txt` in Zephyr's data folder. You can lose your account there if you're wrong.
- **Ores.** In your own worlds Baritone knows where ores are without seeing them. On allowed servers that is switched off.
- **Privacy.** The mod listens only on this computer and needs a new secret key each time the game starts.

It can't build structures, find villages or craft on servers. It is made for Minecraft Java 26.3 with Fabric.
