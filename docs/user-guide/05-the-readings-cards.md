# 5. The Readings Cards and the Calibre Card

The six cards across the top of the Bench hold everything the app knows
about the take on show: where the watch lies, what it is, whether it is
being heard, and the three readings.

![A Quick Listen take a minute in, marks 1 to 17 on the six cards](images/readings-cards.png)

Every card has the same three rows, so the titles, the big figures and
the controls each read in one line across:

- **The title row:** the card's name, its **?**, and a chip when
  something limits that reading alone.
- **The figure row:** the big figure, with its ± and unit.
- **The controls row:** the card's controls, or a small chart.

## Current Position

| Mark | Part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 1 | Picture and name | The watch as it lies, in teal: the dial for Dial Up, the case back for Dial Down, the crown at the top for Crown Up, and so on. Beside it, its name. With a servo stand, a line under the name: **Held by the stand**, or **Turning** while the stand moves it. | To check at a glance that the app has the position you put the watch in. |
| 2 | **‹ name ▾ ›** | The picker. Pick from the menu to set the position at once; **‹** and **›** step through the positions, and the one stepped to is set 1.5 s after the last step. **Cmd + arrows** on a Mac (**Ctrl + arrows** elsewhere) step the same way (chapter 4). | Each time you turn the watch, so the readings are filed under the right position. |
| 15 | **6 \| 10** | **10** adds the four 45° stops **1H30 4H30 7H30 10H30** (1:30 Up and so on: the hour at the top) to the picker. A 45° stop picked, painted with the Position Brush, or on a take on show turns the card to 10. Kept between runs. | For a stand that stops every 45°, to file readings taken between the crown positions. **6** keeps the card to the six usual positions. |

- **The order the picker steps:** Dial Up, Dial Down, then round the dial
  the way the stand turns, from 6 Down: 6 Down, 9 Down, 12 Down, 3 Down,
  with the 45° stops between them at 10. It wraps at either end.
- **The wait:** while you step, the picker names the position stepped to
  in blue, with a thin bar filling under it. At 1 s it flashes; at 1.5 s
  the position is set (and a servo stand turns the watch there). **Enter**
  sets it at once.
- **When the picker only shows:** with a take on show, or during a
  Positions Test or Power Reserve Test, the picker shows the position but
  can't change it. A saved take's positions are fixed.
- **Not known:** with a servo stand set up, the app doesn't know where it
  is until it turns. The picker says **Not known**, and no figure shows
  until you pick a position and the stand gets there (chapter 3c).
- **Settling:** after each change of position, the first seconds aren't
  read while the watch settles. The picture's hover gives the time.

**Good practice:** after you turn the watch, wait until its readings
steady before you judge them, and give a slow position longer. Witschi
gives each position "20 s stabilisation time and ≥40 s measurement time
for stable results" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 33); some watches need far more. On the
public corpus take `datejust41_3235_multipos_105min`, counting from
each turn, Crown Left kept moving for about 3 to 4 minutes and Dial
Down for about 2, well past a settle of 20 or 30 s.

## The Calibre Card

The Calibre card says which watch is on the microphone, and holds what
the readings are worked out for: the calibre, its lift angle and its beat
rate.

| Mark | Part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 3 | **The Watch line** | The card's title: the watch picked, or **No Watch (Quick Listen)**. Its menu: No Watch (Quick Listen), up to five **Recent** watches, **New Watch…** and **Find in Watches…**. | To choose which watch a take goes into. It is the one place on the Bench that says so. |
| 4 | **Calibre** | Picks the calibre from about 4,500, or one of your own. | The calibre sets the lift angle, which every amplitude depends on, and the beat rate. |
| 5 | **Lift** and the beat rate | The lift angle, 52° unless set; then **Auto** with the beat rate heard ("Auto 28800"), or a rate you pick. | When the calibre isn't listed, or you know better. |

### Picking a Calibre

![The Calibre pop-up open with "Seiko 6R" typed, marks 1 to 3](images/calibre-picker.png)

| Mark | Part | What it does |
| --- | --- | --- |
| 1 | **Search every calibre** | Matches a calibre's name, another name for it, or its maker. ⊗ or Backspace clears it. |
| 2 | The matches | ↑ and ↓ move through them; Enter picks the highlighted one. |
| 3 | **Manage Calibres…** | Opens Settings at Calibres, to add your own or change the Short List. See chapter 24. |

With the search empty, the menu offers **Not Set** (back to Auto and
52°), then **Recent** (the last six calibres used), the **Short List** by
maker, and **Custom**, your own calibres.

- **What a calibre sets:** its beat rate, and its lift angle where the
  table has one. They then show as text, not as controls.
- **A calibre that beats at another rate** than the one heard gets a chip,
  such as "Peacock SL1258 is 28800 bph". Check which is right: the
  calibre, or the watch.
- **With a watch picked,** the card names the watch's calibre. Change it
  with **Edit…** on the watch, in the Watches view. A watch whose calibre
  isn't in the table reads **No Calibre**; Lift and the beat rate set on
  the card are then saved to the watch.
- **While listening,** the Watch line can't change to another watch, as the
  readings so far are of this one. Its menu says "Stop listening to pick
  another watch". A Quick Listen can still be given its watch:
  the menu then says "Keep this take in a watch: listening goes on".

### Why the Lift Angle Matters

The amplitude is worked out from the time the balance takes to pass
through the lift angle. A lift angle 3° too small reads every amplitude
about 5% low.

- With no calibre or lift angle set, the app uses **52°**, and Lift's
  hover says it is the default.
- Treat an amplitude on the default as rough until you set the calibre.
- [M4, Amplitude and Lift Angle](m4-amplitude-and-lift-angle.md) has
  the formula.

**Good practice:** set the calibre, so the amplitude uses the maker's
lift angle: "To obtain an accurate amplitude reading, the lift angle of
the movement must be known" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 9). A typical figure is only a
start: "In most modern movements, the lift angle is approximately 51°"
(p. 12), and calibres differ: the table gives the Dandong 3235 59°.

### Why Auto Is Usually Right

**Auto** finds the beat rate from the beats themselves. Set it by hand
only when Auto picks a wrong standard rate, for example on a very quiet
or noisy take. A wrong beat rate gives readings far out, or none.

## Listen

| Mark | Part | What it does | Why you'd use it |
| --- | --- | --- | --- |
| 6 | **Listen** / **Stop** | Starts a Quick Listen take, or with a watch picked, a Listen take of that watch. It becomes **Stop** while listening. | To start and stop measuring. There is no pause: Listen again starts a new take. |
| 7 | **Save** | The Save menu: Unsorted Takes, Keep in a Watch, Save in a Folder…. Hidden while a watch's take records into it, and for a test, set up or running. | See [Stop and Save](02-your-first-take.md#stop-and-save). |
| 8 | Length and state | The take's length, and its state: Not Started, Ready (a test set up, waiting for Start Test), Listening, Stopped, Opening or Opened. | To see how much has been heard. |
| 9 | **Average Over** | How many seconds of beats each reading covers: 2, 4, 8, 10, 12, 20, 30 or 60 s. 10 s unless changed. | See [Choosing Average Over](#choosing-average-over). |
| 16 | **Wind** | Beside Average Over: when the watch was last fully wound, as "Full 2.0 h ago", counting up. Its menu sets it: **Full Wind Now**, **Full Wind [ ] h ago**, or **Not Given**. | So each take is saved with its hours since full wind. See [Wind](#wind). |
| | **Temp** | At the right end of the upper row, above Wind: the temperature, live from a USB sensor as "22.4 °C" or typed in as "Typed 22.5 °C", or "Temp —". | See [Temperature](#temperature). |
| 17 | **Headphones** | Plays what the microphone hears. | See [Hearing the Watch](03-setting-up-the-microphone.md#hearing-the-watch). |

### Choosing Average Over

| Shorter (2, 4 or 8 s) | Longer (30 or 60 s) |
| --- | --- |
| Follows a change quickly: turning the regulator, a knock, a change of position. | Steadier figures and a smaller ±. |
| More scatter in the last digit. | Slower to show a change. |

- **One setting for the whole app.** The Paper Strip's rate line, the
  Tick Tock Profile, Charts and Distributions all average over it too.
- **Early in a take,** or after a break, there are fewer seconds of beats
  than asked for. The readings are fitted to the beats there are, and the
  Rate card's hover says how many seconds of beats that is.
- **No reading reaches across a break**, a change of position, or more
  than 2 s with no beats: the watch may have moved or changed meanwhile.

### Wind

The rate and amplitude move as the mainspring lets down (chapters 19 and
21), so a reading means most beside its state of wind. Set **Wind**
before a take: each take is then saved with its hours from full wind to
its start. It is kept with the watch picked in Watches, or for a Quick
Listen until a watch is picked. **Start Test** on a test that begins at
full wind, the Positions Test's full-wind half or a Power Reserve Test,
sets Full Wind Now by itself. Started on a take already listening, that
take is left with no wind: it began before the watch was wound. If the
test's take is thrown away, the wind goes back to what it was before
Start, unless you set it by hand meanwhile. A Power Reserve Test that
found the watch stopped leaves it Not Given, kept or not.

Once a take has begun, or for a take opened, the box shows its hours
from full wind to the take's start, "Began 54.1 h after full". It can
still be set, running or stopped, counting from the take's start: **Full
Wind at Start**, **Full Wind [ ] h before Start**, or **Not Given**. A
take already saved has the new wind at once. A full wind after the take
began can't be given: the beats before it were at some other wind. In a
test that sets its own wind, the Positions Test or a Power
Reserve Test, the box is fixed. A take in Watches can also be given its
wind with **Set Wind** on its row (chapter 22).

The box's hover always gives the whole of it: "Full wind 2.0 h ago"
before a take, "Full wind 54.1 h before it began" once one has begun or
for a take opened, or "Wind not given" until it is set.

### Temperature

A watch's rate can move with its temperature. The app can log it from a USB
temperature sensor as each take is recorded, or you can type in what a
thermometer by the watch says. No reading is changed by either.

**With a USB sensor.** Plug it in, click **Temp —** and pick **Find a
Sensor…**. The app looks on the USB serial ports your stands aren't on, and
only when you ask it to. Once found, the field shows the temperature live, as
"22.4 °C", and every take logs it. The app finds the sensor by itself the
next time it starts, as long as it is in the same USB port; after moving it
to another port, use **Find a Sensor…** again.

- **After Stop,** and for a take opened from Watches, the field shows the
  lowest and highest logged in the take, as "22.4 to 22.9 °C". A take shorter
  than 10 s has none.
- **Which sensors.** One kind is read: a probe on a USB board that answers
  Modbus RTU at 9600 baud, address 1, with its first probe in tenths of a
  degree. The app shows what the sensor gives and doesn't check it, so put
  the probe close to the watch, and give it a few minutes to settle.
- **"Temperature sensor unplugged"** on the status bar: the take goes on, with
  nothing logged until the sensor is back in the same port.
- **"Can't open the temperature sensor"** on the status bar: on Linux, add
  your user to the `dialout` group as it says, then log in again.
- **"No sensor found. Look Again":** check that it is plugged in, and that no
  other program is using it, then click the row to look again.

**Typed in.** Click the field, type the figure in **Typed [ ] °C** and press
Return. The app says "typed in" wherever it shows the figure, since it did
not measure it.

- **One take's.** Type it while the take runs, after Stop, or for a take
  opened from Watches; pick **Not Given** to take it out. With a sensor,
  picking either before Listen means that take isn't logged. Once a take has
  a log, neither can be picked for it.
- **The next take** goes back to the sensor, or to **Not Given** without
  one. After Stop the field is still the take just made's, so type the next
  one's once it is listening. You can type it before Listen only while no
  take is on the card, as after **New Test**. The field's hover says which
  take it is saved with.
- **On a narrow window,** such as 1000 or 800 wide, the same choices are at
  the end of the **Wind** menu, under **Temperature**.
- **Greyed on a take opened:** the take has no `session.json`, the file the
  temperature is kept in, as with a sound file recorded elsewhere.
- **Where it shows:** under the Positions Test's table and in its CSV file
  (chapter 20), and in a watch report (chapter 22). A logged one also draws a line on the
  [Paper Strip](06-paper-strip.md#temperature), and a chart and a column of
  each hour's mean in the Power Reserve pane (chapter 21).

## Rate, Amplitude and Beat Error

| Mark | Part | What it shows |
| --- | --- | --- |
| 10 | **Rate** | Seconds a day gained (+) or lost (−), with its ±. With a beat rate set, the line under it gives the beat rate heard and how far that is from the one set. |
| 11 | Sparkline | The reading over the take so far, in the reading's colour. |
| 12 | **?** | The card's help: hover for a line, click for the whole explanation. |
| 13 | **Amplitude** | The balance's swing, in whole degrees: the average of the Tick and Tock swings. |
| 14 | **Beat Error** | The size of the beat error, in ms. It has no sign, because which side is the Tick is the app's label, not the watch's. |

These cards have no controls: each is its figure. [Chapter 1](01-what-a-timegrapher-measures.md) says what each measures;
[M2](m2-rate.md), [M4](m4-amplitude-and-lift-angle.md) and
[M5](m5-beat-error.md) say how.

**Good practice:** read the amplitude with the watch's history in mind.
It falls as the oils age: "As lubricants age, the amplitude gradually
decreases" ([Witschi 2025](https://www.witschi.com/wp-content/uploads/firmwares/8Z1UtLGf/20251118_witschi_testing-methods-for-mechanical-watches_en.pdf), p. 12). Very high readings are a warning too: for
knocking, or overbanking, Witschi gives "Amplitude is too high
(> 330°)" (p. 36).

### What the Hover Shows

Rest the pointer on a figure to see what stands behind it.

![The Rate figure's hover on an opened take](images/rate-hover.png)

| Card | The hover adds |
| --- | --- |
| **Rate** | The sound card's clock (M3). The big figure is on the clock the take is read on: its USB lines, a clock log that measured the card well enough, or a correction kept for the input or saved with the take. The hover says first by how much and from what, as in the picture. **Listening,** a correction kept for the input applies from the first second, and the recording's USB lines once 30 s of sound are in; until then the hover says first which clock the figure is on for now. Then the beats the readings are fitted to ("79 beats in 10 s"), and the **jitter**. |
| **Amplitude** | The amplitude of the Ticks and of the Tocks, apart. |
| **Beat Error** | First its **BE Angle**, the beat error as an angle of the balance's swing: "That's a BE Angle of 1.7 ± 0.2° of the balance's swing, at 302° amplitude". The ms grow as the amplitude falls; the degrees stay the same (M5). Then the beat error timed from the drop, beside the big figure's, timed from the unlock; a co-axial has none from the drop. |

- **Jitter** is how far single beats land from a steady line within 10 s
  windows, in microseconds: the spread of the dots across the strip.
  Noise, a muffled sound and the stand add to it as well as the watch.
- **A stopped or opened take** adds the **whole take** in the current
  position, with the settling left out: the rate over every beat, the
  amplitude and beat error over every window, and the range the 10 s
  rates covered (5th to 95th percentile). The command line's
  `timegrapher session` reads the same.
- **At Stop** the cards still read only the last Average Over, not the whole
  take. The same take's row in Watches is all of its last position, read
  again from the start. The two can differ, by most on a long take, and
  neither is wrong. The row's hover says so.
- **With the strip moved back** off the newest beats, the cards read the
  stretch ending at the strip's newest edge, and the hover says so. The
  status bar stays live.

### Checking the Beat Error by Eye

To see the beat error yourself, use either of these panes:

- **Tick Tock Profile:** set **Time From** to **Shared**. The Tick's and the
  Tock's drops then stand apart by the beat error
  ([chapter 7](07-profile-and-scope.md)).
- **Paper Strip:** the gap between the Tick (blue) and the Tock (orange)
  dots is the beat error ([chapter 6](06-paper-strip.md)).

Both show it timed from the drop. The card's figure is timed from the
unlock where that is heard, so the two can differ
([chapter 1](01-what-a-timegrapher-measures.md) says why). The card's hover
gives both. Go by the card's.

### The ±

The **±** beside each figure is how far the reading would likely move on
a repeat under the same conditions: its standard error.

- It is worked out from how the short readings in the take scatter, with
  neighbouring readings that resemble each other counted as fewer.
- **It isn't accuracy.** A wrong lift angle or an uncorrected sound card
  clock gives a small ± on a wrong figure.
- It takes its scatter from at least 30 short readings. A reading with
  fewer borrows the scatter of the 30 nearest it in the take, so the
  amplitude's and beat error's ± appear after about a minute and the
  rate's after about 5 min of beats. The Rate figure's hover counts them
  until then: "± after 5 min of beats: it needs 30 rates of 10 s each, and has 12.".
- **No ±** beside a figure means there aren't enough short readings for one
  yet. It doesn't mean the figure is exact.
- [M7, The ± and Correlated Readings](m7-the-plus-minus.md) explains it
  in full.

### When Amplitude Differs from Your Bench Timegrapher

First check that both instruments use the movement's beat rate and lift
angle. Compare the watch in the same position and state of wind, let it
settle on each holder, and use the same averaging time where possible.
Then look at the **Tick Tock Profile**. On each side, does the Unlock
mark fall on the first sound and the Drop mark on the later, louder one?
A holder that muffles the unlock can give a repeatable amplitude with a
small ± even when the two instruments disagree.

For scale, on 90 readings of the same recordings at the same lift angle,
the median absolute difference between Open Timegrapher and the software
timegrapher **tg** was 2.8°. On the ETA 2824 recordings, Open Timegrapher
read 7° to 21° higher. These figures describe agreement between two
acoustic methods. The project also checked balance travel directly on
video for individual movements. See the [comparison with tg](../developer/regress.md#holdout-takes)
and the [optical comparisons and their limits](../research/validation.md#optical-amplitude-comparison).

### Chips

A chip names, as a plain fact, something the ± can't show. One that
limits a single reading is in that card's title row; one that limits them
all is in the status bar. Its hover gives the whole sentence; with several, the chip shows
the first and how many more ("12 s of Beats +1"). Where even that doesn't
fit, it reads only **1 limit** or **2 limits**: click it for what they are.

| Chip | Means | What to do |
| --- | --- | --- |
| **6 s of Beats** | The beats span under 10 s. | Wait for more beats. |
| **540 of 600 Beats** | Under 95% of the beats expected were found. | Check the contact and the level. |
| **3% Clipped** | Over 1% of the beats in the reading clipped (Amplitude and Beat Error). | Lower the input level. See chapter 3. |
| **28800 bph Heard** | The beat rate set differs from the one heard. | Check the calibre or the beat rate. |
| **Measuring Quartz Correction** (Rate) | No correction is known for this microphone's clock yet, so every rate includes its error, usually 1 to 4 s/d. The app is timing it. In less room, the share heard so far: **30%**. | Listen for 20 minutes in one go (70 on Windows). A click says how far it has got. See [chapter 3](03-setting-up-the-microphone.md#quartz-correction). |
| **Quartz Correction Ready** (Rate) | The clock has been timed. In less room, **Keep**. | Click it, then **Keep**, and the rates are corrected at once. |
| **1 Break** | The reading's stretch holds a break in listening, such as the computer sleeping. | Nothing; the reading is fitted either side. |
| **6.8 s Masked** | Masked time in the stretch. | Nothing; you masked it, or the app did while a motorised stand turned the watch, was held by the E-STOP, or wasn't known to be in position. |
| **Sides Named by Count** (Beat Error) | On an opened take, Tick and Tock were named across a break by counting beats, not by their sound. | Treat the beat error's sign across that break with care. |
| **Beat Error From the Drop** | The unlock wasn't found, or one side's was read on the wrong sound, so the beat error is timed from the drop. | Raise the level, or improve the contact, so the quiet unlock is heard. |
| **Co-axial Escapement Estimate (beta)** (Amplitude) | The calibre is a co-axial, read in beta: the amplitude uses the Swiss lever's formula and hasn't been checked against a reference. At narrower widths, **Co-axial Estimate (beta)**, then **Beta**. | Treat it as an estimate (chapter 24). |
| **Co-axial (beta)** (Beat Error) | The beat error is the unlock's alone; a co-axial has none from the drop. At narrow widths, **Beta**. When none is given, the chip says why: **Co-axial: Unlock Not Found**, or **Co-axial: Tick's and Tock's Unlocks Disagree**. | Nothing while a figure shows. With Unlock Not Found, help the quiet unlock be heard, as for Beat Error From the Drop. |
| **Amplitude Read From 4 of 15 Windows** | Under 60% of the short readings in the stretch could be used. | Treat the figure as resting on less than its span. |
| **1 Faint Side Left Out**, **2 Sides Left Out, Drop Not Distinct** | Beats whose unlock was too faint, or whose drop ran into another sound, are left out ([M4](m4-amplitude-and-lift-angle.md)). | Nothing for a few. For many, improve the contact. |
| **USB Lines Not Used…** (Rate) | The recording's USB lines read the sound card much further off than a card's clock should be, so they correct nothing ([M0](m0-what-the-app-does-on-its-own.md#what-nothing-corrects)). | Plug the microphone straight into the computer, not into a hub, dock or Thunderbolt device. |
| **Not a Standard Rate** (Rate) | On Auto, the watch is more than 1000 s/d from every standard beat rate, so no rate in s/d is given. The hover gives the beat rate heard. | Set the beat rate by hand, if you know the movement beats at an unusual one. |
| **12 s of Noise Left Out Before the Watch** | Noise before the watch was heard is left out of a whole take's reading. | Nothing. |

### When a Card Shows Words Instead of a Figure

A card with no figure it can support shows words in its place, and
never a guess. Rest the pointer on them for the reason in
full. Most go by themselves.

| The card says | What it means | What to do |
| --- | --- | --- |
| **Not Listening** | The app hears no microphone and no take is open. | Press **Listen**, or open a take. |
| **Waiting for Beats** | The microphone is open, but no beat has been heard yet. | Check that the watch runs and touches the microphone, and that the right input is picked. |
| **Listening** | Under 10 s of sound since Listen or a break: too soon to tell a watch from noise ([below](#listening)). | Wait. |
| **Finding the Beat** | A regular beat has just begun to be heard. | Wait: up to 20 s, or the Average Over where that is longer (a minute at 60 s). |
| **Waiting for More Beats**, or **More Beats** | Beats are heard, but this card needs more of them than the other cards do. | Wait. |
| **Waiting for Tick and Tock** (Beat Error) | The two sides aren't told apart yet, and the beat error is the difference between them. | Wait. |
| **Settling, 20 s** | The watch was just moved. Nothing is read until the count ends. | Wait, and leave the watch alone. |
| **Waiting for Start** | A test is set up. The figures begin with the test. | Press **Start Test**. |
| **Analysing** | A take is being read from its sound. | Wait. The progress is shown. |
| **Position Not Known** | A servo stand hasn't yet turned to a position since the app opened. | Pick a position on the Current Position card. |
| **No Regular Beat** | Sound is heard, but not at regular intervals ([below](#no-regular-beat-found)). | Check the contact, the level and the input. |
| **Every 2nd Beat Heard** | At the beat rate set, only the Tick or only the Tock is loud enough. On Auto, one side alone can be read as a watch at half the rate, such as 14400 bph for a 28800 bph watch, with figures. | Move the microphone or turn the watch on it. |
| **21600 bph Heard** | The beats here come at another beat rate than the one the take is read at: a second watch, or a beat rate set wrong. | For one watch, set the beat rate to the one named. For a second watch, start a new take ([below](#a-second-watch-in-the-same-take)). |
| **Masked** | This moment is in a masked stretch, and masked time is never read. While listening, a stand turning the watch in a test masks the turn by itself. | On a take that is over, move the strip or unmask it. While a stand turns, wait. |
| **Not Used for Positions Test**, or **Not Used**; **Before Test** | A guided test's take is open at a moment the test didn't use, such as the watch being turned. | Move the strip to a stretch the test measured. |
| **Before the Settle** (Rate), beside the figure where "s/d" was | You stopped before the watch had settled in its new position, so the figure is the last one from the position before. | Nothing: it isn't a figure for the new position. |
| **Ended in Settle** | The take was stopped before the watch had settled in its new position. | Move the strip back to the position before. |
| **Under 10 s Heard**, or **Under 10 s** | The take is over, and had less than 10 s of sound since its start or its last break. | Take a longer one. |
| **Too Few Beats in a Row**, or **Too Few Beats** | The take is over. The watch was heard, but masks or breaks leave no run of 10 s to read. | Unmask some of it, or pick another Average Over. |
| **No Beats Heard** | The take is over, and this stretch holds no beats. | Move the strip to where the watch is heard. |
| **Tick and Tock Unclear** (Beat Error) | The take is over, and the two sides were never told apart. | Nothing: the rate still stands. |
| **Out of Range** (Amplitude) | At the lift angle set, too few windows read a possible amplitude on both sides. The hover gives the range. | Check the lift angle first: pick the calibre on the Calibre card. If it is right, look at the **Tick Tock Profile**: an Unlock or Drop mark on the wrong sound gives an impossible amplitude, and better contact usually cures it. With both marks right, the amplitude can really be below the range, as on a watch nearly run down. |
| **Unlock Too Faint** (Amplitude) | The first, quiet sound of the beat can't be told from noise. The rate doesn't need it, so the rate still shows. | Improve the contact, or raise the level. |

### A Second Watch in the Same Take

Start a new take for each watch: press **Stop**, pick the
second watch on the Calibre card, then press **Listen**. If you put
a second watch on the stand without doing so, what you see depends on the
beat rate:

- **Listening, with the beat rate set** (by you or by the calibre): the
  cards give no figures for as long as the second watch is there. They say
  **Finding the Beat**, **Waiting for Beats** or **No Regular Beat**, and
  don't name the second watch's rate. The app never changes a rate that is
  set.
- **Listening on Auto:** the app moves to the second watch's beat rate by
  itself, usually within seconds, and the cards then read that watch. It can
  take a minute or more if the watch beats very unevenly
  ([M1](m1-beats.md)).
- **In the take, stopped or opened:** on Auto it is read at the rate of the
  watch heard longest, and the other watch's part is left out of the
  readings. Where that part comes last, the Paper Strip and the charts end
  before it and the cards keep the first watch's last figures. Where it
  comes earlier, the cards say **21600 bph Heard** there. The Rate's hover
  names the part left out: "From 31.8 s to 2:36 beats were heard at 21600
  bph, not at the beat rate the take is read at, so they are left out of the
  readings." Setting the beat rate to 21600 reads that part instead, and
  leaves out the first watch's.
- **Two watches at the same beat rate** can't be told apart, and are read as
  one. Nothing on the screen says so.
- **One watch at half or twice the other's beat rate,** such as 14400 and
  28800 bph, isn't named either. Its part may say **Every 2nd Beat Heard**,
  or be read with the first watch's.

[M6](m6-averaging-windows-and-cuts.md) gives the rule.

### Listening

In the first 10 s after Listen starts, and after a break, the timing
can't yet tell a watch from the stand's noise. Masked seconds don't
count toward the 10 s. The figures show there only when the beats' sound
already shows a watch. When it can't tell yet, the cards show no figures, only **Listening**.
Where a settle is running, the cards say **Settling** instead.

### No Regular Beat Found

When the beats found don't come at regular intervals, the cards show no
figures, only **No Regular Beat**. The hover gives the timing scatter: for
example "(timing scatter 8.6 ms, 5.2% of a beat)". With no beats at all,
such as a silent watch, they say **Waiting for Beats**.

- **On a take you opened** the Rate card adds **At the end of the take**
  (**Take's end** on a narrow card): the cards read its last beats, and the
  watch may have stopped before then. Drag the Paper Strip to look back.
- **The rule:** over 10 s or more, a scatter of 2% of a beat or more is
  not a watch. On Auto, where listening never settled on a beat rate, the
  app has only guessed it, and the limit is 0.35%: noise can pass for a
  watch at a guessed rate. Now and then a short clip of noise still does.
- **A very quiet watch** can be told no beat is found for that reason. Set
  its beat rate, or bring the microphone closer.
- **What to check:** that the watch is running and on the microphone,
  the input, and the level.
- **Every 2nd Beat Heard** means the beats between are not heard, so
  there are no figures, though the Paper Strip still draws the ones that
  are. Either the Tick or the Tock is too quiet: bring the microphone closer
  or turn the watch on it. Or the beat rate set isn't the watch's: check it.
- No reading is graded. The app never says whether a figure is good.

When you put a watch on the stand after the app has been listening to
the room, its first seconds are judged together with the noise before
them. So while a regular beat is first heard, the cards say **Finding
the Beat**, not No Regular Beat, until the time they judge holds only the
watch: up to 20 s, or the Average Over where that is longer.

## Compact Readings

The pin at the right end of the cards folds them into a strip, with the
position, the watch, the take's length and the three figures. See
[chapter 4](04-the-window.md#compact-readings).

On a narrow window the cards also take smaller forms by themselves:

- **Current Position** becomes **Position**: a smaller picture, and the
  picker's menu alone, naming the position, of the six, all ten when
  a 45° stop is current. Cmd + arrows (Ctrl + arrows) still work.
- **Listen** gives the length beside its caption, and its two boxes take
  the widest form that fits whole, down to **10 s** and **Wind** without
  their arrows, as at 1000 and 800 wide. Wind steps down with the room: "Full 2.0 h ago" beside
  its label, then "Wind: full 2.0 h ago" ("Wind: 54.1 h at start" once a
  take has begun), then "Wind 2.0 h", then "Wind" alone. Its hover keeps
  the whole of it.
- **Calibre** keeps its pop-up and Lift. On the narrowest windows, the
  beat rate moves into the Calibre pop-up's menu, or for a watch whose
  calibre isn't in the table, into the Watch line's menu.

---

Previous: [The Window](04-the-window.md) ·
Next: [The Paper Strip](06-paper-strip.md)
