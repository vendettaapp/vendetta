# Testing animations

Glitches in animations last only a few frames and are easy to miss. `scripts/motion.py` finds them in a screen recording:

```bash
python3 scripts/motion.py VIDEO --sheets FOLDER
```

It works with recordings of both apps and reports three kinds of glitches, each with a contact sheet of the frames:

- **back:** part of the screen changed and then returned to its first state.
- **jump:** a large part of the screen changed without an animation.
- **stall:** an animation stopped for a few frames before it continued.

Wait a second between taps while you record. Scrolling by hand causes false findings.

The script can't know which changes are intended, so check each finding. For example, content that appears after loading is reported as a
jump, and a menu that opens and closes as back.

## Known causes of glitches

- A swipe action with the role `.destructive` removes its row immediately. If the action first shows a confirmation or sends a request,
  leave out the role and tint the button red instead.
- Rows that are removed after a confirmation change without an animation. Add `.animation(.default, value: ids)` to the list.
- A `ShareLink` in the menu of the reader does nothing. Use `Browser.share` instead, which opens the same share sheet.
