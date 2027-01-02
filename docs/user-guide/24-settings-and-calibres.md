# 24. Settings and Calibres

**What it covers:** the Settings window's General, Calibres and Reports
pages.
Calibres is where you look up any calibre's beat rate, lift angle and
wheels, add what you know, and keep a short list.

**Why you'd use it:** the calibre decides the lift angle the amplitude
is worked out from, and the wheels Steadiness names its cycles after. A
calibre missing from the list, or a wheel nobody has given, is yours to
add, and every take of that calibre then uses it.

Open Settings with the gear at the right of the top row, **Edit >
Settings…** (**Open Timegrapher > Settings…** on a Mac) or **Ctrl+,**
(**Cmd+,**). It opens at the page you left it on. **Done** or a
click outside closes it.

Its pages are across the top. **Stations** is in
[chapter 3](03-setting-up-the-microphone.md), and **Test Plans** in
[chapter 20d](20d-test-plans.md#making-a-plan).

## General

![Settings at General, marks 1 to 7](images/settings-general.png)

The marks are the page's groups: 1 **Appearance**, 2 **Position Names**,
3 **Listening**, 4 **Headphones**, 5 **Watches Folder** (below), 6
**Fields on Every Watch** (below) and 7 **More**. The picture has some switches off that are on in a new
installation; the table says which start on.

| Setting | What it does | Why you'd change it |
| --- | --- | --- |
| **Appearance** | **Auto** follows the computer's light or dark setting; **Light** and **Dark** override it. | To match the room's light at the bench. |
| **Position Names** | How positions are named on the Current Position card, in the tables, charts and strip, and in the reports: **Crown** (Crown Up, CU, 3H, the default), **Hour Up** as Witschi names them by the hour at the top (3 Up, 3H), **Hour Down** by the hour at the bottom (9 Down; 7:30 Down) or **Pendant** (Pendant Up, PU). Saved takes keep the same codes whichever is chosen, and every name is understood where one is typed. A position's hover gives its other names. | To read positions the way you were taught, or the way your other timegrapher names them. Hour Down and Hour Up name the 45° stops of a Dynamic Poise Test the same way as the others. |
| **Listen When the App Opens** | Starts Quick Listen at every launch once the microphone is set up. On unless switched off. | Off when another program records from the same microphone. |
| **Keep Awake** | Asks the computer not to sleep while the app listens or a test plan runs; the screen can still lock. On unless switched off. If the system refuses, the caption says so. | Leave on: a computer that sleeps leaves a break in the take. A Power Reserve Test keeps it awake whatever this says. |
| **Stop With No Beat** | Stops listening by itself, as **Stop** would, once no beat has been heard for the minutes in its box (10 to begin with, from 10 to 60), never before a first beat. The status bar says when the last beat was heard. A Positions Test and a Power Reserve Test keep their own rules. On unless switched off. | Leave on, so a take left running after the watch stops doesn't record hours of nothing. |
| **Headphones** | **Output** picks where you hear the station on show (the system's own output unless you pick another), and **Volume** how loud, from 0 to 100%. | To send the watch's sound to your headphones while other sounds stay on the speakers ([chapter 3](03-setting-up-the-microphone.md#hearing-the-watch)). |
| **Check for Updates at Start** | Asks GitHub once at start whether a newer release is out; if so, the status bar offers it. Nothing installs itself, and the request carries no account or identifier. | Off where the computer has no internet. **Help > Check for Updates…** checks at any time. |
| **Run After Saving a Take** | A command of your own, run each time a take is saved with listening stopped (a Stop, Save, Save Again). The take's folder is added as the command's last argument and is in the variable `TIMEGRAPHER_TAKE`. The app doesn't wait for it; what it exits with, a failure such as a mistyped command included, goes only to the app's log, so try it once by hand first. Empty, the default, runs nothing. A take saving into its folder as it goes doesn't run it until it stops. | To hand each take to another program, such as a shop's records system or a backup. |

### Watches Folder

| Part | What it does | Why you'd use it |
| --- | --- | --- |
| **Location** | Where the Watches folder is (`Timegrapher Data` in your home folder unless you chose another), with **Show in File Manager** (**Show in Finder** on a Mac, **Show in Explorer** on Windows). | To back it up or look inside (chapter 23). |
| What it holds | How many watches and takes, and their size: "—" while a take is being recorded into it, until it stops. | To see how much space the takes use. |
| **Move Watches…** | Moves the whole folder into one you pick, after asking. Onto another disk it is copied, checked, and only then removed. It is refused while a take in the folder is in use, with why under the button ([What the App Says](#what-the-app-says)). | To move the takes to a larger disk. |
| **Choose Another…** | Uses a Watches folder elsewhere, or starts a new one in an empty folder; nothing is moved. A folder that holds other files but no watches is refused. **Use the Default** then goes back. | A folder kept in sync with another computer, or a second bench. |

If the folder you chose is on a drive that isn't connected, the Watches
list says so. Connect the drive and come back to the window: your
watches are listed again.

**While the folder is being moved,** nothing can be saved into it: "Not
saved while your watches are being moved. Try again once the move ends."
**Listen** doesn't start either: "Quick Listen can't keep its take: The
Watches folder is being moved, so it can only be read".
Closing the window waits: a small window shows how far the move is, and the
app closes by itself once it is done. On a Mac, Quit from the
app's menu or the Dock (**Cmd+Q**) doesn't wait, nor does logging out or
shutting down on any system. The watches are then still whole, in the old
place or, once the copy was finished, in the new one.

**If no watches show after a move was cut short like that,** they are not
lost: the app still looks in the old place. Use **Choose Another…** and
pick the Watches folder where it was moved to. It keeps its own name
(`Timegrapher Data` unless you renamed it), inside the folder you picked
for the move.

Only one copy of the app at a time can change the watches: a second
copy opens them to read only and says so here. Close the first, and
the copy left takes over within a few seconds. The folder can't be
moved while another copy has it open. Settings changed in either copy are kept, and show in
the other once it is opened again; a custom calibre changed in one shows
in the other as you come back to its window. Where both copies change the
same setting, one removes a station, both add some, or both give one
microphone or stand to different stations, the one saved last is kept.
A change to a calibre the other copy has just renamed or deleted isn't
kept, and Manage Calibres says so.

### Fields on Every Watch

Every watch has the same boxes on its page in the Watches view
([chapter 22](22-watches-view.md)), and this is the list of them:
**Customer**, **Job Number** and **Serial Number** to begin with.

- **Add Field** gives every watch one more: a suggested one, such as
  **Owner** or **Received**, or **Your Own…**, whose name you type.
- **×** on a field takes its box off every watch, and the field out of the
  search and **List Shows**. What you filled in is kept in each watch's
  file, and comes back if you add the field again.

If you filled in other fields with an earlier version, they are in the list
already. The list is kept in the Watches folder, so it goes with your
watches.

### If the Settings Can't Be Read

If the app's settings file is damaged, the app moves it aside and never
overwrites it. It opens on its second copy of the settings, or on those an
older version or an earlier start left. With none of them, it starts
afresh: "Your stations, panes and Watches folder start afresh, and need
setting up again. Your takes are not touched". Your watches and takes are
in the Watches folder, not in the settings: if you had chosen another
folder, pick it again with **Choose Another…**.

## Reports

![Settings at Reports: Your Shop's card and two reports', marks 1 to 7](images/settings-reports.png)

What **Save Watch Report** prints
([chapter 22](22-watches-view.md)). Each card is a report you
can save; the first card is your shop. You start with **Summary**, one
page; **Standard**, the same page and then one for the take; and **Full**,
with everything the app can work out from the take. Every change is kept at
once.

| Mark | Control | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | **Your Shop** | Your logo (a PNG or JPEG), name, address, phone, email and website at the top of every page, and **Footer Text** at the foot. An empty field is left out. | So the owner knows who tested the watch, and your terms. |
| 2 | **Paper** | **Letter** or **A4**. It starts as the one your region uses. | When you print on the other. |
| 3 | The name | Click it, or the pencil after it, to type another. | It is the name in the take's menu. |
| 4 | The small page | What the report prints, for an example watch. It changes as you change the card. | To see a report without saving one. |
| 5 | **Fields, Notes and Photos** | What is ticked; **Choose…** lists the fields every watch has (**General**, above), the watch's notes and photos, and the take's. A ticked one is printed where it is filled in. A new report starts with **Customer** and the take's **Note**; a field you add to a watch later starts unticked. | A purchase price on your own report, not on the customer's. |
| 6 | **Table of Positions**, **Differences Between Positions** | Adds that part. | Off for a customer who wants only the averages and the chart. |
| 7 | **Pages for Each Take** | **Results** adds a page for each take after the first: its averages again, its rate and its amplitude over the whole take, and the results the first page doesn't have. Those are the largest difference in rate between the horizontal positions and between the vertical ones, and the table or the differences where you have them off. **Everything** adds the steadiness, the isochronism and the cycles in each position after those. **None** leaves the first page alone. | For an owner who wants to see how steady each position was. |

On the take's page each position has a grey band for the time it was
measured. The rate is drawn for every 10 seconds and the amplitude for every
2. A gap in the line is where no whole step could be read: between two
positions, round a stretch you masked, and often at a position's start and
end.

Photos go two across on pages after the report. One that can't be read is
left out, and the status bar names it.

**Duplicate** keeps a copy to change, and **New Report** makes another.
**Delete Report…** asks first; it is greyed on the last one, and PDFs you
have saved stay.

## Manage Calibres

![Settings at Calibres, a search typed and one calibre selected, marks 1 to 11](images/manage-calibres.png)

**Calibres**, in Settings, or **Manage Calibres…** at the foot of the
Calibre menu, opens it. From the Calibre menu with a beat rate known,
the table starts filtered to that rate and says so, with **Show All**.

| Mark | Part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | Search | Finds calibres by maker, calibre or another name ("dd 3235", "sw200"), and counts them: "2 of 5,181 calibres". | To find one calibre. |
| 2 | **New Custom Calibre…** | Adds a calibre the list doesn't have, under the maker **Custom**, always at the top. | A vintage or obscure movement. |
| 3 | The columns | **Maker**, **Calibre**, **Beat Rate (bph)** and **Lift Angle (°)**. Click a heading to sort; its ▾ opens a filter with a tickbox for each value, as a spreadsheet's does. A value not given is a dim "—". | To work through one maker, or every calibre at one beat rate. |
| 4 | The star | Filled for a calibre on the short list. Click it to add or remove. | To keep the calibres you see often at the top of the Calibre menu. |
| 5 | A calibre | Click to see it in full on the right. | |
| 6 | Its name | And the other names it goes by. | |
| 7 | **Wheels** | Each wheel's time for one full turn: the balance, escape, fourth, third and centre wheels and the barrel first, then any other the list names. The hover on each says where its figure comes from. | Steadiness names a cycle after the wheel whose period it matches (chapter 11). |
| 8 | A wheel's period | In seconds. | |
| 9 | **Not Known** | A wheel nobody has given. Type its period and it is kept for that calibre, marked Custom, with **Clear** to go back. | When you have counted the teeth yourself. |
| 10 | **Add a Wheel…** | Adds another wheel by name and period. | A wheel the list leaves out. |
| 11 | **Sources** | How the figures are known ("Derived From Tooth Counts", "Published List"), each source with what it says, then the list's notes. | To weigh a figure before you rely on it. |

Where the list has them, a calibre's details also show:

- **Photos**, the maker's own. Each is fetched the first time you open
  the calibre, and a copy kept. Click one to open the full picture in
  your browser.
- **Specs**: the beat rate, lift angle and escape wheel, then the jewels,
  size, power reserve and when it was made. The hover gives each
  figure's source.
- **Documents**: the maker's spec sheets and drawings, opened in your
  browser.

In a wide window the table has a **Jewels** column too. In a narrower one
that column and its filter go, and the details are under the table.

**A calibre you selected can vanish.** A search or a filter that hides its
row hides its details too. Clear the search or the filter and they are
back.

**Teeth and Leaves**, under Wheels and closed until you click its title,
as in the picture, works the wheels' periods out from counts.
Counting teeth and leaves is how you get the periods of a movement on the
bench or in photos, and anyone can check the arithmetic. Each of the
escape, fourth, third and centre wheels and the barrel has a **Teeth**
box for the wheel's teeth and a **Leaves** box for the leaves of the
pinion on the same arbor (the barrel has no pinion). Counts the list
already has are filled in.

- **The escape wheel** turns once in its teeth × two beats, at the
  calibre's beat rate: 15 teeth at 28,800 bph give 3.75 s.
- **Each wheel further out** turns in the period of the one inside it ×
  its own teeth ÷ that one's pinion leaves. The counts work from the beat
  rate or from a period already given, whichever is nearer. The hover on the period gives
  the arithmetic: "37.5 s: the escape wheel's 3.75 s × the fourth wheel's
  80 teeth ÷ the escape pinion's 8 leaves".
- **A period the counts give** fills a Not Known row, captioned **From
  Teeth**. Clear doesn't apply to it: change a count instead.
- **A period already given** stays. Where the counts read otherwise, its
  caption says what they give: "Teeth give 55.556 s".
- **A wheel the counts can't reach** stays Not Known, its hover naming
  the count missing. One whose two sides give different periods is
  captioned **Neighbours disagree**, its hover giving each side: a count
  or a typed period is wrong.

The counts are kept for the calibre and go with **Share with the
Project…**. They also give the mesh lines on Periods, FFT and the maps
(chapter 11).

At the foot of the details, **Share with the Project…** opens a GitHub
issue in the browser, filled in with what you added, for you to look
over and send; nothing is sent from the app. A custom calibre also has
**Delete Calibre…**, which asks first.

**A custom calibre** starts with no wheels, since nothing about an
obscure movement is assumed. Its Name, Maker, Beat Rate, Lift Angle and
Escapement can be changed in its details; the lift angle is kept between
10° and 90°, and the beat rate at 72,000 bph or less. Emptying either, or
typing 0, clears it. A name the list already has isn't taken, and a line
under the box says so. Typing its beat rate fills in the balance's
period, two beats: 7200 ÷ bph seconds, 0.25 s at 28,800 bph. Its hover
says it comes from the beat rate. Type another period if you know the
balance differs; **Clear** puts the beat rate's period back.
**Escapement** is Swiss lever unless you pick another: a co-axial is read
as the list's co-axial calibres are (beta), and a pin lever or detent is
marked not supported yet. **Share with the Project…** sends it too.
Rename it, and your watches of that calibre follow. Delete it, and they
have no calibre but keep its lift angle and beat rate. A take of a co-axial
of your own stays read as a co-axial's either way.

**The short list** starts as the list's common and modern calibres.
**Reset the Short List**, in the star column's filter, goes back to it.

**Where your additions are kept:** wheel periods, tooth and leaf counts and custom calibres go
in `calibres.json` in the app's settings folder, which the command line
and the MCP (Model Context Protocol) server, which lets an AI chat app
use the timegrapher (chapter 26), read too. If that file can't be read,
the page says so ([below](#what-the-app-says)) and keeps any change only
until the app closes, so nothing overwrites it.

## What a Calibre Pick Does

Chapter 5 gives the Calibre menu. A pick fills in the calibre's lift
angle, where the list gives one, and names the cycles Steadiness finds
after its own wheels. In Quick Listen it also sets the beat rate to the
calibre's, and **Not Set** goes back to Auto; a watch picked keeps its
own beat rate. If the watch beats at another rate than the calibre, a
chip on the Calibre card says so, such as "Dandong 3235 is 28800 bph". The pick belongs to the watch on
the stand and isn't kept between runs; a watch in the Watches view keeps
its own.

## Co-axial Calibres

Co-axial escapements are read in beta. The calibre table marks Omega's
co-axial calibres, such as the 2500, 3861, 8500 and 8900, and a custom
calibre can be set to Co-axial. Pick one while listening, or open a take
of one, and every reading is read for a co-axial; every other calibre is
read as a Swiss lever. Pick another
calibre while listening and the readings follow it. A take kept without
its sound can't be timed again for another escapement: its beats stay
where the first one put them, so its beat error can be a few tenths of a
ms off, and its amplitude some degrees. The same goes for a co-axial take that v1.2 or earlier kept
without its sound.

- **The Calibre menu** tags it **Co-axial (beta)**. The hover on its
  name on the Calibre card, and on its row in Manage Calibres, says:
  "Co-axial escapement (beta): the beat error is the unlock's alone, and
  the amplitude is an estimate, not yet checked against a reference."
- **Lift** works as for any calibre: the table's lift angle where a
  source gives one (38° for the 2500 and 8500); otherwise set it with
  **Lift** on the Calibre card, 52° until you do.
- **The Amplitude card** carries the chip **Co-axial Escapement
  Estimate (beta)**, or **Co-axial Estimate (beta)** where the card is
  narrower, and **Beta** where it is narrower still: the Swiss lever's
  formula is used, and the figure hasn't been checked against a
  reference (M4). The Positions table and its saved CSV say so in a line
  under the figures.
- **The Beat Error card** carries the chip **Co-axial (beta)**, or
  **Beta** where the card is narrow: the beat
  error is the unlock's alone, never the drop's, since on a co-axial the
  two sides end on different events (M5). Where the unlock isn't found,
  no beat error is given, and the chip says why.

`timegrapher calibres` prints the same sentence, and `analyze --calibre`
gives the same caveats.

## What It Can't Tell You

- **Whether a published lift angle is right for your watch.** Sources
  differ, and the list keeps differing figures as separate entries, each
  with its source. The amplitude moves with the lift angle (M4).
- **Whether a co-axial's amplitude is right.** It is an estimate in
  beta, not yet checked against a reference timegrapher.
- **Whether a figure you add is right.** It is used as you typed it,
  marked Custom.

## What the App Says

**Move Watches…** waits while a take in the folder is in use. Each message
begins "The Watches folder can't move while …" and ends with what to do,
"… then choose Move Watches… again." The move doesn't start by itself.

| The app says | What it means | What to do |
| --- | --- | --- |
| "The Watches folder can't move while a take is being recorded or saved into it. …" | A station is listening into one of your watches, or its save isn't finished. | Stop the take and let its save finish. |
| "… while a take is still being copied in or having its sound removed. …" | A take is still being added, or **Keep Analysis Only…** is still removing a take's sound ([chapter 22](22-watches-view.md#a-takes-menu)). | Wait. |
| "… while a report is being saved into it or from a take in it. …" | A report is being written. | Wait. |
| "… while takes in it are being read for the Watches list. …" | The list is reading takes to show their figures. | Wait. |
| "… while takes in it are being read for the Dynamic Poise test. …", "… while a take in it is being read for the Positions Test. …", "… while takes in it are being read for the run-down. …" | An opened test is being worked out from its saved sound. | Wait. |
| "… while a take in it is being analysed. …" | The take you just stopped is being read from its saved sound. | Wait. |
| "… while a take in it is being played. Press Stop, …" | A recording in the folder is playing. | Press **Stop**. |
| "… while its saved takes are being kept as FLAC. …" | Older WAV takes are being turned into smaller FLAC files, an hour at a time. The status bar counts them. | Wait. |

| The app says | What it means | What to do |
| --- | --- | --- |
| "… holds files but no watches: choose a Watches folder, or an empty folder for a new one" | **Choose Another…** never starts a Watches folder among other files. | Pick your Watches folder itself, or an empty folder. |
| "Your watches can't be read: …" | The Watches folder couldn't be opened, often because its drive isn't connected. Nothing is deleted. | Connect the drive, or see the reason after the colon. |
| "Not being kept awake: the system didn't allow it." | **Keep Awake** is on, but the computer refused, so it can still go to sleep. | Turn off sleep in the computer's own settings for a long take. |
| "Not kept awake, and sound is taken only while the window shows." | The app couldn't start the part that keeps the computer awake and takes sound with the window hidden. | Keep the window in view, and restart the app. |
| "Part of this report needs a newer version of Open Timegrapher" | A newer version of the app added something to the report that this one doesn't have. It stays in the report, and the rest prints. | Use the newer version to print it all. |
| "Couldn't read the reports kept: …" | `reports.json`, beside the settings, is damaged or can't be opened. It is left as it is, and no watch report is saved until it can be read. | Repair or move the file, then restart the app. |
| "Your calibres couldn't be read: …. Catalogue edits are only in memory; the existing file will not be overwritten. …" | `calibres.json` is damaged or can't be opened. Changes made now are lost when the app closes. | Repair or move the file, then restart the app before making changes you want to keep. |
| "Your calibres couldn't be saved: …. Catalogue edits are only in memory." | The change shows, but isn't on the disk. | See the reason after the colon, such as a full disk. |
| ""My Calibre" was renamed or deleted in another copy of Open Timegrapher, so your change to it wasn't kept." | Two copies of the app were open. | Find it by its new name and make the change again. |
| ""ETA 2824-2" is in the list already: pick it there, or type another name." | A custom calibre can't take a name the list has. | Use the list's own, or another name. |
| "Showing 28800 bph, the rate found from the beats" | The table was opened from the Calibre menu and shows only calibres at that rate. | Click **Show All** for the rest. |
| "No calibre matches the filters. Search with the funnel beside Calibre." | The search or the filters on the columns hide every calibre. | Clear the search or a filter. |
| "Nothing to share yet: type a wheel's period or its teeth above, or add a custom calibre" | **Share with the Project…** sends only what you added, and nothing is added to this calibre. | Add a figure first. |

---

Previous: [Takes and Sound Files](23-takes-and-sound-files.md) ·
Next: [The Command Line](25-command-line.md)
