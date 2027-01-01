# M1. Beats

Every reading starts from a list of beats: a time, a number and a
quality for each tick and tock heard. This page says how the app finds
them in the sound.

## What It Is

A **beat** is one tick or tock found in the sound. Each has:

- **a time:** when its drop was heard, on the sound card's clock;
- **a number:** counted from the take's start, with any missed beats
  counted too, so beat 1,000 is always 1,000 beats after beat 0;
- **a quality:** how well its sound matches the typical beat about it.
  A typical beat scores about 1. Only beats scoring over 0.4, the **good
  beats**, are timed or measured.

Even-numbered beats are **Tick**, odd-numbered beats are **Tock**.

## How It Is Worked Out

1. **The envelope.** The sound is filtered to keep what is above
   1,500 Hz, where the escapement's clicks are and the room's hum isn't.
   Every sample is made positive, and smoothed over 0.2 ms. The result is
   the sound's loudness from moment to moment.
2. **Knocks gated out.** Any short burst with more than twice the energy
   of a typical tick is set to silence (a loud stretch over 0.1 s long is
   kept). A knock on the desk or a bump of the stand would otherwise
   pull the beats towards it. Where the ticks of the 5 s either side are
   themselves over one and a half times the typical tick's energy, as early
   in a take of a watch that fades, a burst is judged against them. Where
   more than 4% of the whole sound has over twice the typical tick's
   energy, it is taken for the watch, and nothing is silenced.
3. **The beat rate.** With the beat rate on Auto, the app compares the
   envelope with itself shifted by each standard beat period, from
   12,000 to 72,000 bph, and picks the one the sound repeats at best.
   Where Tick or Tock is under about a quarter as loud as the other, it
   can still pick half the watch's rate: set the beat rate by hand.
   Until then the beat error compares one side with itself, so it reads
   close to zero and means nothing, and any amplitude is wrong. The rate
   is still right.
4. **A first pass** follows the loudest point of each beat and builds the
   **template**: the median shape of a beat, from 20 ms before the drop to
   8 ms after it, the same span the Tick Tock Profile shows.
5. **A second pass** slides the template along the whole envelope and
   takes each place it fits best as a beat. The template is rebuilt from
   those beats, and the pass run once more.
6. **Numbering.** Each beat is numbered on from the one before by the
   whole number of beat periods between them, so a missed beat leaves a
   gap in the numbers, not a slip.

**Auto's lock.** Listening on Auto, the rate guessed is kept, the
**lock**, while the beats fit it. A pass where fewer than 3 in 4 beats
at the locked rate are good asks a fresh guess; once guesses naming
another rate hold for 3 s of passes, the lock is let go and the beats
are found again at the new rate. Knocks as a watch is put back can name
a rate at which every beat found still looks good. So the lock also goes
when the timing of the last 10 s hears no watch at the locked rate but
hears one at the rate those 10 s name, with at least 3 in 4 of its beats
there and within 1,000 s/d of a standard rate, all of them after the
lock and clear of breaks, masks and silence. Half the locked rate, or
another whole fraction of it, never counts: it can be one side of the
same watch gone quiet. Once a watch has been heard, 4 s of its beats
turning uneven can name a neighbouring rate, 19,800 for 21,600 say. So
Auto locks on again at the watch's rate at once, and at another only
where its beats are even (at least 3 in 4 of them there, scattering by
less than 0.6% of a beat, and not at a whole fraction of the watch's
rate) or where every guess names it for 6 s. While it waits, a guess at
any other rate, the watch's own too, is passed over if under 2 in 5 of
its beats are there. Another watch put on in the same listen can wait a
minute or more that way if it beats very unevenly, or go back to the
first watch's rate: start a new listen, or set the rate, and it needn't.
After a pause, the lock that read the watch is put back. A rate set by
hand is never let go.

**A rate is shown only once it is heard.** On Auto, the Calibre card
gives a beat rate where listening locked on to it, or where a watch is
heard at it. Hiss or an empty stand reads "Auto" with no number, live,
stopped and opened. Over a lock's first 10 s, a watch more than
1000 s/d from every standard rate gets no rate in s/d: the Rate hover
gives the beat rate heard, and the rate against the standard rate on
each side.

While listening, the last 4 s of sound go through the same steps every
half second. A beat is added once it is a quarter of a second from the
end of the sound, so each beat is measured once, with the same template.

## Why This Way

- **Matching the whole shape** finds a beat by its unlock, impulse and
  drop together. Picking the loudest point alone would jump to the unlock
  on the odd beat where it is louder than the drop.
- **One template for the whole take** keeps every beat's time on the same
  point of its sound. A template that drifted would read as a rate change.
  Where that template loses beats late in a long recording, the stretch is
  read with one of its own, and its beats are put where the kept template
  has them.
- **Numbering across missed beats** means a lost beat costs one point,
  not the count. The rate fit (M2) needs the true count.

## When You'd Use It

You don't set any of this. It matters when you read:

- the **Paper Strip**, where each dot is one beat;
- the **signal** figure in the status bar, which compares the ticks'
  peaks with the level between them;
- the **540 of 600 Beats** chip, which counts the beats found against
  those expected.

## What It Helps Find

- **A weak or muffled sound:** many beats under 0.4 quality, or beats
  missing.
- **Knocks and bumps:** the gate removes most; a long knock still shows
  on the strip as a jump.
- **A wrong beat rate:** with the rate set by hand to the wrong standard,
  beats don't line up and **No regular beat found** appears.

## What It Can't Tell You

- **Which pallet stone is which.** Tick and Tock are names given by
  count. The app names them so the first steady stretch reads a positive
  beat error (M5).
- **Whether a sound is the watch.** A regular noise at a beat rate, such
  as another clock, can be tracked as beats. Over 10 s or more, beats
  scattering 2% of a beat or more are taken as no watch.
- **The time of the unlock.** A beat's time is near its drop. The unlock
  is found later, on averaged beats (M4).

---

Previous: [What the App Does on Its Own](m0-what-the-app-does-on-its-own.md) ·
Next: [M2. Rate](m2-rate.md)
