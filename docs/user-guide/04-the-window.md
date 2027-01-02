# 4. The Window

The window has one top row, a row of tabs in it, and a status bar.

- **A bench** shows one take: live from a microphone, or opened from
  a file. Its readings cards sit across the top, with panes below. Each
  station (one microphone and the watch on it) has a bench of its own,
  in a tab named for the station: **Station 1** until you name it.
- **Watches** lists your watches and their takes. See chapter 22.

The app opens on the first station's bench. Switching tabs never
stops, pauses or saves a take. With one microphone there is one station,
and everything below works the same; [Stations](#stations-several-watches-at-once)
covers timing several watches at once.

![The Bench with a take opened, marks 1 to 12](images/bench.png)

## The Top Row

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Menus** | File, Edit, View, Watches and Help. On a Mac they are in the system's menu bar. | For everything that isn't a button on the window. See [The Menus](#the-menus). |
| 2 | **The tabs** | **Watches**, then a tab for each station's bench (**Station 1** here) and for each take you opened (named for its watch, **Dandong 3235 clone (bench watch 3)** here), then **+**. **Ctrl+1** goes back to the bench shown last and **Ctrl+2** shows Watches (**Cmd** on a Mac). | Watches to find, file or compare takes; a bench to look at one. See [Stations](#stations-several-watches-at-once). |
| 3 | Core pane icons | Show or hide the Readings, the Paper Strip, the Tick Tock Profile, the Scope, Notes and the Stand (greyed for a station with no servo stand; Notes, then the Stand, are left off a window too narrow for them beside the station tabs, and are then in the View menu). | The panes you use on every take. |
| 4 | **Analysis** icons | Show or hide Charts, Distributions, the nine Steadiness panes and Isochronism. | To look at how a take changes over time. |
| 5 | **Tests** icons | Show or hide the Test Plan, the Positions Test, Dynamic Poise, the Complication Test and the Power Reserve Test. | To run a test or a test plan, or read its results. |
| 6 | Settings gear | Opens Settings. | For the appearance, the stations and their microphones, the Watches folder and the calibres. |

- **Pane icons:** a shown pane's icon is blue on a tinted chip; a hidden
  one is grey. Rest the pointer on an icon to see its pane's name.
- Each icon is a small picture with a pun on its pane: a pole dancer for
  the Paper Strip, a stethoscope for the Tick Tock Profile, a camel for
  Charts, an Allen key for Allan Deviation.
- **A narrow window:** the largest icon groups fold into a menu under
  their name, until the rest fit. Open the menu to see which of its panes
  are shown: each has a tick.
- In Watches the pane icons hide, since the panes belong to a bench.

## The Readings Cards

**Mark 7.** Six cards across the top: **Current Position**, **Calibre**
and **Listen**, then **Rate**, **Amplitude** and **Beat Error**.

- Each card has a title row, a big figure and a row of controls.
- Each has a **?** for its help, and a chip in its title row when something
  limits that reading alone, such as **3% Clipped**.
- Rest the pointer on a figure to see what stands behind it.

[Chapter 5](05-the-readings-cards.md) covers every card.

### Compact Readings

**Mark 8.** The pin at the right end of the cards.

- **Unpinned:** the cards fold into a strip 44 points tall: the
  position, the watch, Listen with the take's length, and the three figures.
  A click on the strip opens the full cards over the panes; they close
  when the pointer leaves.
- **Pinned** (lit): the cards stay open in the layout.
- **Why:** more room for the panes on a small screen, with the figures
  still in sight. **View > Compact Readings** does the same.

## Stations: Several Watches at Once

A **station** is one microphone and the watch on it. Add one in
**Settings > Stations** for each microphone (chapter 3). Each station's
bench listens, keeps its take and saves it on its own, so several watches
can be timed at once, each in its own tab.

![Two stations listening, Station 2's tab on show, marks 1 to 5](images/stations.png)

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Watches** | Your watches and their takes (chapter 22). | To start a take on a watch: it goes to a free station (below). |
| 2 | A station's tab | Its bench. A dot before the name says the bench is listening or playing a recording; its hover says what it listens to. Here Station 1 listens behind Station 2. | To look at another watch. Switching tabs never stops, pauses or saves a take. |
| 3 | The tab on show | The bench under the tabs. Every station always has its tab; a station's tab has no **×** and goes only with its station (**Remove Station** in Settings › Stations). | |
| 4 | **+** | Lists the microphones no station has, each adding a station on it; then **Open a Take**, each watch's latest takes; then **Open a Take From a Folder…**. | To add a station on another microphone, or to look at an old take beside the ones running. |
| 5 | The status bar | The take on show: its name, watch and state. | |

- **A station keeps its own layout.** Each bench keeps its panes and
  their settings, and a station keeps them for the next start. A new
  station's bench starts with the layout of the bench shown before it.
- **A take you open** always gets a tab of its own, from **+**, Watches
  or the File menu alike. It belongs to no station and never listens:
  Listen, the tests and Quick Listen wait for a station's tab. Rest the pointer on it
  to see **×**, which closes it. Closing it takes nothing from the take on
  disk: a take still being read just stops being read. Only masks or
  positions you changed and haven't saved are asked about. The tab is not
  opened again at the next start.
- **A take's tab is named for its watch.** With two takes of one watch
  open, each adds its date, and its time where the dates are the same
  ("Datejust · 2026-12-23 09.54"). A take with no watch shows its own name.
- **A small ring on the tab** means the take is still opening. It fills as
  the sound is read, and goes when the take is ready. Rest the pointer on
  the tab to see how long is left.
- **A take already open** isn't opened twice: its tab shows instead.
- **A narrow window** cuts the tab names, keeping their last word and
  at least four letters before it ("Stat… 2"); tabs that don't fit are listed first in **+**, which then
  says how many ("+ 2"). The tab on show always stays in the row.

## Panes

Below the cards are the **panes**. The app starts with the Paper Strip,
and under it the Tick Tock Profile with the Scope as a tab behind it.
**Notes** starts as a small tab on the right edge of the window. Every other
pane starts hidden.

| Mark | Part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 9 | **Tab** | The pane's name, with – to tuck it away and ✕ to hide it. | Drag a tab to move its pane beside, above or behind another. |
| 10 | **Toolbar** | Every control for that pane, and only that pane. | A setting in a pane's toolbar changes that pane alone. |
| 11 | **?** | The pane's help: hover for a hint, click for more. | To learn what a pane shows without leaving the app. |

- **Arranging panes:** drag a tab onto another pane's edge to put it
  beside or under it, or onto its tab row to stack it as a tab. To give a
  pane the whole left, right or bottom side, let go just inside that edge of
  the panes, anywhere along it. The marked area shows where the pane will land.
  Drag a divider to resize.
- **The arrangement is kept** between sessions.
- **Tucking a pane away:** the **–** beside a tab's ✕ turns the pane into
  a small tab on the nearest edge of the window: left, right or bottom. You can
  also drag a pane's tab right to one of those edges, past the other panes: a
  thin strip is marked there, not a wide area. Rest the pointer on the
  small tab and the pane comes out over the others; move away and it goes
  back. Click the small tab to hold the pane out while you work elsewhere, and
  click it again to put it away. Drag the pane's inner edge to make it
  wider or taller, and click the pin at its top right to put it back
  among the others.
  Use it for a pane you look at now and then, such as Charts, so the ones
  you watch all the time have the room. A test goes on while its pane is tucked away.
- **Notes** holds your own words and photos on the take: the work done, what
  you saw, the room. Type while the take runs, or before you press Listen, and
  they go with that take; there is nothing to save. **Add Photos…** copies
  photos into the take, or drop them on the window while the pane shows. Click
  a photo to open it, right-click it to delete it. A Quick Listen's note is
  kept when you save the sound, and the app asks before it throws one away.
- **View > Reset Panes** puts them back as the app starts.
- **Export…** (the share icon in most toolbars) saves the pane as a
  picture: a PNG (Portable Network Graphics) as it is on screen, or an
  SVG (Scalable Vector Graphics) whose lines and text stay
  sharp at any size. The file name's ending, .png or .svg, decides which.
  Use it to share a pane, or put it in a report.
- **Every control has a hover hint.** Rest the pointer on any button or
  menu to see what it does.

## The Status Bar

**Mark 12.** One line along the bottom, in both views.

**On the left, the take:**

- Its name, its watch and its state: for example, **Quick Listen · No
  watch · Listening**, or a file's name and **Opened**.
- While listening: whether the take is saved, the input, and the
  **signal** (chapter 3).
- A chip for anything that limits all the readings, such as **6 s of
  Beats** ([Chips](05-the-readings-cards.md#chips)).
- The latest message, such as "Analysed the whole recording".

**Whether the take is saved** is said in one of these ways. Rest the
pointer on it for where the take is.

| The status bar says | What it means | What to do |
| --- | --- | --- |
| **Saved** | While listening, the take records into its own folder every 5 s. Stopped, all of it is kept. | Nothing. |
| **Not saved** on a Quick Listen | The sound is kept only until you listen again, choose New Session or quit, and those ask only once it is longer than 5 min, or a save of it has failed. | Save it, if you want it. |
| **Not saved** on a watch's take | The last save into its folder failed, or the folder no longer holds the take. The sound is still held by the app. While listening, it tries again within a minute. | Check the drive: connected, and not full. Once listening has stopped, press **Save**. |
| **Not saved** all through a Power Reserve Test with **Analysis Only** | Nothing is wrong. The test's readings are kept as it goes, without its sound, and become a take when the test ends ([chapter 21](21-power-reserve-test.md)). | Nothing. |
| **The last 0:12 not saved** (minutes and seconds) | The take was saved once, and sound came after. | **Save Again** adds it. |
| **Changes not saved** | On an opened take, a masked stretch or a position was changed. The take on disk still has the old ones. | **File > Save**, or **Save** on the Listen card. |
| **Settings not saved** | The sound is saved, but the lift angle, the calibre or a position was changed since. | **Save Again**. |
| **Not saved; its analysis kept** | Save Analysis Only… kept the readings. The sound itself is not saved. | Save, if you want the sound too. |
| **Can't be saved** | The take's folder was moved or deleted, and it held the only copy of the earlier hours. | Put the folder back where it was. The rest of the sound is offered again at the next start. |
| **Recording stopped; recovery files retained** | Writing the sound failed. What was heard until then is kept. | Click the red notice at the right for why. |

**While a save is being written** the app keeps some requests and does them
once the save is done: Save, Save As, picking a watch, New Take and Quick
Listen. A take you open doesn't wait, as it opens in a tab of its own. A
first save of a long take can copy a whole hour of sound, so the wait can
be long. **New Session** depends on the take:

- **A watch's take:** a sheet says "The sound so far is being copied into
  its take. This carries on once it is saved." The new session then begins
  by itself. **Cancel** stays in this one, and the save carries on.
- **A Quick Listen being saved:** it isn't kept. Choose it again after the
  save.

**Closing the app while something is being written** takes one click. A
small window says what it waits for, on whichever tab that is, and the app
closes by itself once it is done:

| The window's title | What is being written |
| --- | --- |
| **Saving…** | A take. One still recording into its own folder on the tab you see is stopped first; one on another tab is stopped and saved after the window has closed. |
| **Copying a Take…** | A take, copied into a watch. |
| **Moving Your Watches…** | The Watches folder, moved by **Move Watches…**. |
| **Making a Watch Report…** | A watch report, asked for in a take's menu. |

The bar shows how much is copied, "214.3 MB of 345.6 MB", then
"Checking…" while the files are checked and put in place. It stays empty
for a report, which can take half a minute for a long test. **Stay Open**
calls off the closing, and the save, copy, move or report carries on. If a save
fails, the app stays open. Where more than the last few seconds would be
lost it asks "Quit without saving?", with the reason first, and **Save…**
there tries again; a Quick Listen you chose to save is asked about too. If a
copy, a move or a report fails, the app stays open and says why in the
status bar, and the original is as it was.

| The status bar says | What it means |
| --- | --- |
| "Saving into its take: this goes ahead once it is written." | What you just clicked (such as picking another watch or starting a new take) is waiting for the save, and then happens by itself. Don't click again. |
| "Saving into its take: wait until it is written." | You chose **New Session** while something else was already waiting for the save, so it was dropped. Choose it again afterwards. |
| "Saving: the sound so far is being copied into its take, so wait until it is done." | A save you asked for is still being written, so this click was dropped. Listening carries on meanwhile. Ask again once **Saving…** has gone. |
| "Analysing, 40%", or "Analysing…" where the length isn't known yet | The take you opened is being read from its sound. Its figures and charts appear when it is done. A short piece moving back and forth means all the sound is read, and the quiet parts are still being checked for another watch. |
| "Redrawing the charts…" | A setting changed what the charts rest on. The charts on show are the ones before the change, until the new ones are ready. |
| "Reading takes for the Watches list: 3 left" | The Watches list is working out its figures, one take at a time ([chapter 22](22-watches-view.md#each-rows-figures)). |

**On the right, notices:** a short phrase for each thing that needs you.

| Notice | Means |
| --- | --- |
| A red icon and **Recording Stopped…** | The recording failed. Click for the whole message. |
| A red icon and a message's first line, ending "…" | Something else went wrong. Click for the whole message. |
| A warning icon and a caveat | An opened take's USB lines and its clock log measure its sound card differently. Click for both figures. |
| A red icon and **Settings Not Saved…** | Your settings couldn't be saved, on a full disk for example, so changes to them may be missing at the next start. Click for why. It goes once they are saved. |
| **Crashed Last Time…** | Part of the app crashed last time. Click to make a report. |
| **Unsaved Take Found…** | Sound from an earlier session wasn't saved, or a Power Reserve Test with Analysis Only (chapter 21). Click to open, move or delete it. |
| **Open Timegrapher 0.2.0 Available…** (with the version found) | A newer version is published. Click for its download page. |

- A message longer than the room is cut with "…". Rest the pointer on it
  to read it whole.
- The status bar never repeats a card's figures.
- Nothing appears above the readings, so the window never moves under
  the pointer.

## The Menus

On a Mac the menus are in the system's menu bar, with one more,
**Open Timegrapher**, first:

| Item | What it does |
| --- | --- |
| **About Open Timegrapher** | Shows the version. |
| **Settings…** (Cmd+,) | Opens Settings. On a Mac it is here, not in Edit. |
| **Hide Open Timegrapher**, **Hide Others**, **Show All** | The usual Mac window commands. |
| **Quit Open Timegrapher** (Cmd+Q) | Closes the app, asking about unsaved sound and changes as Quit does below. On a Mac it is here, not in File. |

The tables below are the menus on Windows and Linux. On a Mac, File has
no Quit and Edit has only Remove All Masks….

### File

| Item | What it does | Why you'd use it |
| --- | --- | --- |
| **Open Recording…** (Ctrl+O) | Opens a WAV or FLAC file and analyses all of it. From outside your watches, it asks first whether to add it to one. | To read a recording from another app, or a file someone sent you. |
| **Open Folder…** | Opens a take this app saved, or a folder of WAV or FLAC segments of one long run, joined end to end. | To reopen a take saved outside your watches. |
| **Save…** (Ctrl+S) / **Save Again** | Saves the take so far. With no "…" it goes into the watch picked, or Unsorted, with no question. | To keep a take now. Dimmed while a kept take records into its folder by itself. |
| **Save** (Ctrl+S, no "…") | For an opened recording whose masks or positions changed: saves those into its session file. | To keep masking or position marks made on an opened take. |
| **Save As…** (Ctrl+Shift+S) | Saves the take as a new take in a folder you choose. Save Again then goes there. Dimmed until the take has been saved once. | To make a copy somewhere else. |
| **Save Analysis Only…** | Keeps the take's readings without its sound, in a new folder. Stop listening first. | For a long take whose sound would fill the disk. |
| **New Session** | Clears everything and starts again. Listening carries on into the new session. Unsaved sound is asked about first, except a Quick Listen's of 5 min or less you haven't tried to save. | For the next watch or position. |
| **Quit** (Ctrl+Q) | Closes the app. The window's own close button does the same. What is still being saved, copied or moved is finished first. Unsaved sound, except a Quick Listen's of 5 min or less you haven't tried to save, and unsaved changes are asked about first on every tab, one tab at a time. So is a guided test or a test plan still running, as quitting ends it. | |

**A dimmed (greyed out) item says why** when you rest the pointer on it:

| The hover says | What it means |
| --- | --- |
| "Keep this recording in a watch with Save on the Listen card" | File's Save is for a take you listened to. An opened recording is kept with the Listen card's **Save**. |
| "Nothing to save: this recording stays where it is on disk" | The opened take is already on disk, and opening it changed nothing. |
| "Saving to … as it records: nothing to save again" | The take saves itself. There is no Save to press. |
| "Stop listening first: the whole take's sound is read again" | **Save Analysis Only…** needs the take to be over. |
| "This tab shows only its take. To close it, use × on the tab." | **New Session** is for a station's tab, not for an opened take's. |

### Edit

| Item | What it does | Why you'd use it |
| --- | --- | --- |
| **Remove All Masks…** | Brings every masked stretch back into the readings, after asking. | To undo masking on the Paper Strip in one step. |
| **Settings…** (Ctrl+,) | Opens Settings. | |

### View

- **Bench** (Ctrl+1), back to the bench shown last, and **Watches** (Ctrl+2).
- **Readings** and **Compact Readings**.
- A tick for the Paper Strip, the Tick Tock Profile, the Scope, Notes and the Stand.
- An **Analysis** submenu, with a tick for each Analysis pane.
- **Test Plan**, **Positions Test**, **Dynamic Poise**, **Complication** and **Power Reserve**.
- **Reset Panes.**

In Watches, all but Bench and Watches are dimmed: the panes belong to a
bench.

### Watches

| Item | What it does | Why you'd use it |
| --- | --- | --- |
| **New Watch…** | Adds a watch: its name, calibre, lift angle and beat rate. | Before a watch's first take, so the take goes into its history. |
| **Find in Watches…** | Shows the Watches view with its search ready to type in. | To find a watch or a take by name, calibre or notes. |

### Help

| Item | What it does | Why you'd use it |
| --- | --- | --- |
| **User Guide** | Opens this manual in your browser. It comes with the app, so it opens without an internet connection; a build without its copy opens the one on GitHub. | To look up a button, pane or reading while you work. |
| **Check for Updates…** | Asks GitHub whether a newer version is published, and says what it found. Nothing downloads or installs itself. | To see if there is a newer build. |
| **Report a Problem…** | Makes a zip of what went wrong, with up to five minutes of the sound, to attach to a GitHub issue. The app sends nothing itself. | When something looks wrong. See chapter 27. |
| **Add to Applications Menu** (Linux) | Puts the app and its icon in the desktop's applications menu. | So you can start it like any other app. |

## Keys

| Key | Does |
| --- | --- |
| **Cmd + arrows** (Mac), **Ctrl + arrows** | Step the Current Position card's picker: → and ↓ forward, ← and ↑ back, Dial Up, Dial Down, then round the dial from 6 Down. The position stepped to is set 1.5 s after the last step. On the Bench, while listening or before anything is on show. Not while typing, behind a dialog, or while a guided test (Positions, Dynamic Poise or Complication) or a Power Reserve Test runs. |
| **Enter** | Sets the position stepped to at once. |
| **Esc** | The E-STOP: stops every servo stand on every station, each held where it stopped until **All Clear**. Esc does nothing else. |
| **Ctrl+1**, **Ctrl+2** | Bench, Watches. |
| **Ctrl+O** | Open Recording. |
| **Ctrl+S**, **Ctrl+Shift+S** | Save, Save As. |
| **Ctrl+,** | Settings. |
| **Ctrl+Q** | Quit. |

On a Mac, use **Cmd** in place of Ctrl.

## Window Size

- The window is never smaller than 800 × 600 points, so every toolbar
  and Settings have room.
- No pane on show is laid out shorter than 140 points.

---

Previous: [The Reference Stand](03d-diy-reference-stand.md) ·
Next: [The Readings Cards and the Calibre Card](05-the-readings-cards.md)
