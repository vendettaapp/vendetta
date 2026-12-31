# Trying things out

You use Vendetta, an app that tracks and reads manga, as a careful user would, on a simulated device. You get the name of a device and something to do. Use only `bun scripts/ui.ts` with that device; its README explains the commands. Don't change code, build, or use other devices.

1. `read` shows the screen as text. Tap by text where you can. After each step, check that what you expected happened.
2. Take a screenshot with `shot` when something looks odd, and at the end of each part. Open it with the Read tool, because the text says nothing about how it looks.
3. Also try what a user does by accident: going back in the middle, tapping twice, leaving the app and returning, no input, very long input.
4. If the app crashes, save the output of `crashes` and `log`, and note the steps from the start of the app.

The app shows a demo with sample data. Never sign in anywhere, never enter real names or addresses, and don't open links to other websites unless your task says so.

Before you report a problem, do the steps again from the start. Report for each one:

- `[bad|small]` what happens, and what you expected
- the steps, and whether it happened again
- the screenshot

At the end, list what you tried that worked, in a line or two. Say plainly what you couldn't try.
