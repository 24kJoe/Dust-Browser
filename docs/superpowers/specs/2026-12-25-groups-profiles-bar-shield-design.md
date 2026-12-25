# Saved groups, switching profiles, a bar with room, and a stronger shield

## Why

Groups were hard to get at (a menu, then a list, then a choice) and vanished with their last tab. Three profiles meant three
windows to look for. The toolbar was crowded, and buttons that didn't fit vanished. Advertisements still came through, on YouTube
and inside parts of pages, and so did pages that pretend to be a captcha to make people run a command.

## What it does

**Groups** live in the bookmarks bar, saved by themselves in `groups.json` of the profile. One click opens a group or goes to it, a
click on the group that is showing puts it away without losing it. Resting on it shows its tabs, and any one of them can be opened
alone. A tab dropped on it goes into it. The button at the end of the groups lists all of them, with a search. Private windows save none.

**Profiles** are at the start of the tabs, each with its colour. A click or a shortcut shows the other one in the same place and
size, and hides this one. A tab can be sent to another profile. Accounts and passwords stay apart.

**Room**: the address gets what is free, up to a limit. Buttons that don't fit go into `»`. When the window gets narrow the profiles
become circles and the tabs become pictures.

**Shield**: requests of parts of a page that come from other sites are judged too. YouTube's own rules are read from uBlock Origin's
lists, which renew themselves. A page that puts a command for Windows on the clipboard is stopped, and Dust says so.

## Not in it

No promise that YouTube never finds a way around it. No groups shared between profiles. Nothing is synced.

## Approaches

1. **One window that changes between profiles** (chosen by the owner): every profile stays a Dust of its own, with its own folder and
   engine, so nothing can leak between them. The windows only take each other's place.
2. All profiles in one row of tabs: one engine would have to hold several folders, and a tab of the wrong account is one slip away.
3. Only colours and a faster menu: cheap, but three windows stay three windows.

## Left to the builder

The other window must be showing before this one hides; if it doesn't come within a few seconds, this one stays. A profile without
any window left ends, as today. A tab goes to another profile by its address only.
