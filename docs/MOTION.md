# Testing animations

A glitch lasts a tenth of a second, so nobody finds all of them by looking. A script helps.

`python3 scripts/motion.py VIDEO --sheets FOLDER` reads any recording of the screen, from either app, also one made by hand.
It reports what **went away and came back**, what **jumped** without an animation, and where one **stalled**, with a sheet
of frames for each. Stop for a second between taps, because scrolling by hand looks like a glitch to it.

It only points at places. New content that finished loading is a jump too, and a menu that opens and closes went away and came back.

## What went wrong before

- A swipe button with the role `.destructive` takes its row away at once. Where a question or a request follows, leave the role
  out and only tint it red.
- What is removed after a question changes outside of an animation. Give the list `.animation(.default, value: ids)`.
- A `ShareLink` in the reader's menu does nothing. `Browser.share` opens the same sheet.
