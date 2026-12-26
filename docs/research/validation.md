# Validation

## What each accuracy claim rests on

Each claim below is tagged by the kind of evidence behind it (#1328):

- **self:** the engine checked against itself: synthetic recordings with
  known values, regress baselines, `analyze` against `session`, seeded
  tests. It shows the arithmetic is right and stable, not that the figure
  is physically true.
- **tg:** agreement with tg run on the same file. Both read the same
  microphone at the same lift angle, so an error they share (the lift
  angle, the landmark, the sound card's clock) cancels in the
  comparison: agreeing with tg can't show it.
- **optical:** blind video of the balance. The only independent
  reference, on two specimens only.

A claim with only **self** never says "accurate". It says "recovers known
values" or "agrees with itself".

| Claim | Evidence | Figures | Limit |
|---|---|---|---|
| Beat rate guessed (18,000 to 36,000 bph) | self | Exact on synthetic recordings (`tests/synthetic.rs`) | Synthetic only |
| Rate | self, tg | Synthetic within ±0.3 s/d. Against tg on bench takes: +3.8/+3.6, +43.1/+43.1, +35.6/+34.1 s/d; rate series r 0.998, mean difference −0.3 s/d | No independent reference: tg shares the sound card. It agrees with tg on the same file; no claim of accuracy to a tenth of a second a day |
| Clock correction (USB lines) | self | Lines agree within the 5 ppm / 2 SE limit | No outside frequency standard has checked the corrected rate. It corrects for the sound card's clock as the USB timing measures it |
| Amplitude | self, tg, optical | Synthetic within ±8°. Against tg: 286/288°, 251/250°, 246/245°; the bare ETA 2824 reads 7–11° above tg (the landmark). Optical: the 2824 clone, 3 intervals, pair means +0.9, +5.6 and +3.9° against a ±3–4° allowance; the DD3285, 19 intervals inside the allowance at 59° | The optical allowances are the investigator's judgement, not confidence intervals. The DD3285's 59° was fitted on those takes, so only its tracking across 180–267° is independent, not its level. One specimen each; no other calibre checked optically |
| Lift angle catalogue values | none, except DD32xx | DD3285 optical (fitted in-sample); JH and other DD variants carried over by the maintainer's decision | A catalogue value, never "measured", except the DD3285 |
| Beat error from the unlock | self, tg | Synthetic within ±0.05 ms, sign included. Against tg within 0.01–0.12 ms on the YM42, the Dandong 3235 and the Patek 324 clone. The Daytona **disagrees**: 0.28–0.36 ms against tg's 0.86–0.88 ms (the landmark) | No optical or bench-reference check |
| Beat error from the drop | self | Synthetic within ±0.05 ms | tg doesn't report it; no outside check |
| Jitter | self | Synthetic under 50 µs on shaped sides | No outside check |
| Tick and Tock amplitudes apart | self, tg (Patek clone) | Patek clone 239/240° against tg's 238/244/246° | Optical half-travel can't check the sides apart |
| The ± | self | A seeded test on correlated readings (`standard_error_allows_for_correlated_readings`) keeps coverage 55–85% at three correlations | A typical spread, not a 95% interval; no coverage check on real takes |
| Window floor, greying, unlock fallback | self, corpus | #1429: 10% and 60%; #1439: 3 of 3,084 healthy readings fall back | Rates on the corpus, not accuracy |
| Periodic lines (period search) | self | A synthetic 60 s fourth wheel is found and named. The period search's null is simulated down to p 0.0003; the gappy Lomb–Scargle's false alarm uses Baluev's (2008) bound, with a test that matches it to the formula by hand (#1460) | A p comes from a simulated null, not from false alarms seen on watches. Below 0.0003 the text says "under 0.0003, beyond the simulated range" (#1243); it is how often noise alone would make a line this strong in a take like this one, not the chance the line is real |
| `analyze` agrees with `session` | self | Four public takes, within 0.3 s/d, 1.5° and 0.03 ms (CI requires it) | Not bit-identical (in memory against 47 s chunks); live against file is gated over the same interval since #1327; three diagnostics stay ignored (below) |
| `regress` | self | Against stored tg references and engine baselines; margins in [regress.md](../developer/regress.md) | Not a fresh tg run, not physical accuracy |
| Power reserve, isochronism, positions | self | Seeded tests only | No outside check |

## Holdout milestone, 12 November 2026

The corpus's holdout takes are read only at an announced milestone, never
to tune the engine (see "The holdout seal" in the corpus README). The
first run was for v1.1, after v1.0.

- **Engine:** main at db59e6b. **Corpus:** main at 738010e.
- **Command:** `timegrapher regress corpus --fetch --holdout --quiet`, in
  the Holdout milestone workflow (run 43287242566).
- **Output, in full:**

```
Holdout: 3 takes, 3 readings measured.
  rate        3 pass, 0 fail, 0 not judged (margin 0.5 s/d)
  amplitude   3 pass, 0 fail, 0 not judged (margin 8° against tg, which is not the true amplitude)
  beat error  3 pass, 0 fail, 0 not judged (margin 0.2 ms)
Holdout results never fail the run; only a reading that cannot be measured does.
```

No constant is changed after seeing a holdout result. A failure at a
later milestone becomes an issue.

## Optical amplitude comparison

The [2026-11-03 2824-2 clone experiment](2824-clone-optical-amplitude-validation.md)
compares blind video endpoint estimates with synchronized microphone measurements
at a 50° lift setting. It preserves the individual edge results, provisional
uncertainty allowances and matched Tick/Tock windows. This single-specimen study
is not a calibrated reference, a corpus regression gate, or a family-wide
lift-angle determination. Raw-media public archival upload remains pending.

The [DD3285 four-take study](dd32xx-optical-amplitude-validation.md) preserves
19 further blind optical intervals spanning roughly 180–267°, their matched
Tick/Tock audio, and a separate rest-position observation. The catalogue adopts
59° for DD32xx/JH32xx as an empirical family default; one DD3285 was measured,
and no exact physical lift angle or JH-specific validation is claimed.

## Synthetic recordings

`cargo test` generates recordings with known values and checks that they
come back out (`crates/timegrapher-core/tests/synthetic.rs`):

| Check | Tolerance |
| --- | --- |
| Beat rate guessed at 18,000, 21,600, 28,800 and 36,000 bph | exact |
| Rate (−7 s/d set) | ±0.3 s/d |
| Beat error (0.6 ms set) | ±0.05 ms |
| Beat error from the unlock (drops 0.4 ms apart, one side's unlock 0.6 ms earlier: −0.2 ms) | ±0.05 ms, sign included |
| Amplitude (220–280° set) | ±8° |
| Rate loses 40 s/d for 10 s of every minute | 60 s period found, named "fourth wheel" |
| Amplitude dips 30° for 8 s of every minute | 60 s period found |
| Sides that differ in shape (impulse louder than the drop on one, unlock nearly as loud on the other, levels ±25% beat to beat) | beat error 0.4 ms ±0.05, jitter under 50 µs, each side's amplitude ±8° |

The synthetic signal is much cleaner than a real microphone, so these
tests show the arithmetic is right, not that real recordings will be easy.

## Corpus regression and pipeline coverage

CI's `regress (engine)` job checks out the reviewed corpus revision, authenticates its
inputs and compares eligible reference/baseline readings using the documented
margins. This is a comparison with stored tg references and historical engine
baselines, not a fresh execution of tg or proof of physical accuracy. Coverage,
exclusions and baseline-update rules are in [regress](../developer/regress.md).

The corpus watches named on this page are replicas with clone movements:
the Yacht-Master 42 replica (Dandong 3235 movement), the Daytona replica
(Dandong 4130), the Reverso Duo replica (21,600 bph movement) and the
Patek 324 clone (Dandong). "Dandong 3235" on its own is a different watch
with the same movement.

The same job runs every test in `equivalence.rs` with the corpus required, and
so requires `analyze_and_session_agree_on_real_takes`.
It authenticates `take_part01-001.flac` from exactly four public takes:
`daytona4130_DU_30min`, `ym42_DD_30min`, `aquanaut324_DU_30min` and
`eta2824_holder_DU_30min`. Missing, unreadable or unauthenticated inputs fail;
the decoded recordings must be nonempty, both paths must hear the watch, and
the compared rate, amplitude and both beat errors must be present and finite.
Agreement margins remain 0.3 s/d, 1.5° and 0.03 ms respectively. This gates
whole-file analyze/session agreement on those fixtures, not real live-input,
all-interval or all-watch equivalence. Completion logs identify the four inputs.
An ordinary developer run without the corpus reports a skip and supplies no
real-recording evidence. The earlier audit's absent-corpus coverage gap was
addressed by this required CI step; that audit's counts describe its older run.

## Shared file beats and different measurement intervals

The chunked stream (47 s chunks, 1 s margins by default) supplies file beats to
`session`, `long`, `series`, `regress` and `analyze`. Live pushed audio uses the
same detector components with rolling windows and settlement boundaries, rather
than the identical file processing schedule. Shared components do not establish
identical beat logs or readings for every push size and interval.

The historical 2026-10-11 file-pipeline change made `analyze` use the stream too.
Before that change the Yacht-Master dial-down file lost 47 beats in `analyze`
and read drop beat error +0.89 ms against session's −0.19 ms; the first ETA
holder file read 332° against 321° at 52° lift (321° against 310° at 50°).
These are historical observations, not measurements of the current build.

`LiveAnalyzer::reading_at` fits the requested trailing interval only since its
latest known cut or raw inter-beat gap greater than 2 s. `from_log` preserves
supplied log jumps. By contrast the equivalence helper `whole` calls
`session::measure` over the full log duration, without supplying extra breaks;
its selected interval and cut context therefore need not match replay's.
A latest-piece rate and a whole-selection aggregate can correctly differ when
the watch's rate changes. The active pure beat-log test
`viewer_latest_piece_is_distinct_from_the_retained_whole_recording` explicitly
checks unequal piece rates, a different whole fit and retained full history.
It establishes that bounded contract, not equivalence on arbitrary real audio.
This distinction does not establish that every product label or exported interval
communicates the scope correctly;
those presentation contracts need separate assessment.

## Live against a file's reading, like with like (#1327)

`live_matches_analyze_on_real_takes` is active. A file's reading builds its
beat template from its first 47 s chunk and reads that chunk with it. Live now
does the same. It builds a first template from the window it first hears the
watch in, so it reads at once. It also gathers the sound until it holds 47 s,
builds the template again with the file's own recipe
(`stream::first_beats_in`) from nearly the same sound (live's starts at the
window it first heard the watch in, the file's where its sound starts), and
reads that sound again with it, four times
faster than sound comes in. Once the re-read catches up, it takes over: the
first 47 s of readings change once, then, and there is no cut. The gathered
sound is then let go; `memory_budget` checks that.

Until that takeover, live's own beats are timed on its first template, which
parted live's first-minute figures from the saved take's: on the ETA 2824
holder take, 11.882 s/d live against 11.008 saved at 30 s (#1987). So until
then, on a screen showing a watch heard live (`with_figures_as_file`: the app,
and `record`'s live feed), every figure (the readings with their ±s and the
caveats on them, the trend) comes from
everything heard read again as a file reads it (`stream::analyze_samples`),
back to back on one background thread, the newest finished read giving them,
and each reading states the end of the sound that read covered. What is heard
(the watch or none, the beat being found, the sound's level, clipping) stays
live's, and the figures show only where live's would; until a read has figures
of the watch live hears, the cards say the beat is being found. Live's own beats still
draw the strip. Heard as it comes nothing waits, so the figures trail by two
reads at most; sound pushed into core faster than real time waits for the read
in flight once the figures are `READ_LAG_CAP_S` (0.5 s) behind, while the
app's own feed never waits, so a sped-up replay's figures catch up at the
takeover or on Stop. A stop, and `record`'s done frame, read everything
heard once more, so the stopped figures are the saved take's. After the takeover, or once 94 s are
heard, or once the take is paused, restarted or its
rate changed, the figures are live's own as before.
`live_figures_before_the_template_is_built_again_are_the_saved_takes` checks
on that take that every reading listening on, and stopped at 10, 20, 30 and
46 s, has the saved take's figures to the bit, never more than the cap behind
while fed ahead of the clock,
and prints the stops' read times. `live_lag.rs`, in a test binary of its own
so no other test shares the cores, times the read of the 62.6 s heard before
the takeover: about 0.6 to 0.7 s, so heard live the figures lag the sound by
about 1.2 to 1.5 s at most, held under 2 s. `a_live_rate_takes_the_usb_lines_a_reopened_real_take_takes`
holds every length, on the clock and on the card, to the saved take: to the bit
before the takeover, within half the 0.1 s/d digit after.

The re-read does not take over when it reads both sides in a share of its
2 s windows lower, by more than 2 standard errors, than live's first template
did over the same stretch (`confidence::share_differs`, the test #1423 uses for
a second read's kept beats). Live then keeps its first template, the app logs
why, and the reading carries the caveat `lock_template_kept`. Walter's live walks of #1500 played the ETA 2824 holder take
through a resampling sound server, which roughly doubled the timing scatter
(1,090 µs against 420 µs from the file itself, run 11). In three of six runs
the live amplitude went to "—" at the takeover; on run 11, from 41 s to the
takeover, the first chunk's template read both sides in 1 window in 11, against
7 in 10 for the lock's template. `timegrapher analyze` on five of the six saved
captures gives no whole-take amplitude either, so a file's template reads that
damaged sound worse. With the guard, live keeps the lock's template on runs 3,
11, 14 and 15 and takes over on runs 4 and 5 and on the source file; after
66 s the amplitude is shown at every 2 s check but two on run 14, where the
lock template's own reading drops it. No corpus take used by the test above trips the guard.

A file's reading makes the same choice (#1503). The chunk the watch is first
heard in is read with its own template, as before, and again with the
template the first 4 s of its sound give, as live locks on. The short
window's template is kept when the chunk's reads both sides in fewer of its
2 s windows by the same test, and the reading carries `lock_template_kept`
too. On the saved captures of runs 11, 14 and 15, `timegrapher analyze`
gave no whole-take amplitude before the change: Tick 307° and Tock 358° on
run 11, and Tock alone on runs 14 and 15, where run 14 also read the rate at
−37.5 s/d. With the change, all three keep the short window's template and
read 332° ± 3°, 331° and 331°, with rates of +9.6, +9.1 and +9.1 s/d. That is
the live reading of the same sound. Analysis Only keeps the choice in
`analysis.json`.

The test compares live with `session::measure` over the same interval, from
the latest cut either reading has to live's last settled beat. It uses the
equivalence margins (0.3 s/d, 1.5°, 0.03 ms, beat errors by size) on the first
10-minute file of four public takes: the Daytona 4130, the YM42 dial down, the
Aquanaut 324 and the ETA 2824 bare (not in its holder, which reads unreliably
either way).

Measured on 13 November 2026, live against the file over the same interval:

| Take | Interval, s | Rate, s/d | Amplitude, ° | Beat error unlock, ms | Beat error drop, ms |
| --- | --- | --- | --- | --- | --- |
| Daytona 4130 | 0 to 599.55 | 6.206 / 6.206 | 302.17 / 302.15 | 0.356 / 0.345 | 0.073 / 0.074 |
| YM42, dial down | 183.08 to 599.55 | 47.055 / 47.040 | 228.75 / 228.28 | 0.041 / 0.046 | 0.149 / 0.159 |
| Aquanaut 324 | 0 to 599.55 | −6.337 / −6.337 | 239.52 / 239.52 | 0.496 / 0.494 | 0.373 / 0.372 |
| ETA 2824, bare | 0 to 599.55 | 10.752 / 10.752 | 300.44 / 300.27 | 0.183 / 0.187 | 0.265 / 0.268 |

Beat errors are by size. The YM42's interval starts later because live finds
jumps by their timing (near 183 and 195 s) that the file's read does not. That is a
separate parity item, not this change.

Before #1327, the whole-take comparison (live's latest stretch against the
whole file) put the ETA in its holder 5.9° and 0.41 ms (drop beat error)
apart. After it, the same comparison is 0.2° and 0.007 ms.

In the test, the slowest 0.1 s push took 0.13 to 0.28 s (it builds the
template again); the re-read is spread over the pushes after it, which take
it over about 16 s after the template is built (at 62.8 s on these takes).

## Three retained ignored diagnostics

`crates/timegrapher-core/tests/equivalence.rs` retains the following ignored
tests with their original assertions and tolerances. They are not executed by
normal CI and do not gate release. Their recorded discrepancy numbers predate
this disposition and were not remeasured for it. Passing the active synthetic
and four-file checks does not resolve these stronger claims.

| Ignored test | Disposition and evidence limit |
| --- | --- |
| `chunk_size_does_not_change_the_beat_times` | Its <1 µs per-beat assertion is stronger than active `chunk_size_does_not_change_the_readings`, which checks beat counts and aggregate rate, amplitude and unlock beat error. Up to 34 µs was observed historically for 47, 10 and 3.7 s chunks. The current stream retains its initial template; the old explanation that every chunk builds its own template is not a demonstrated current cause. Timestamp invariance, current magnitude and cause remain unresolved. |
| `push_size_does_not_change_the_live_beats` | Exact beat-count equality across 480, 4,096 and 48,000 sample pushes remains unresolved. Historical counts were 1,432, 1,435 and 1,436 of 1,440. Rolling analysis, startup and end settlement need investigation before deciding whether a difference is intended or a scheduling/tracking defect. Active synthetic live-reading checks do not prove block-invariant beat logs. |
| `a_replayed_real_take_matches_session` | Universal equality is not the supported contract across changing pieces or different cut contexts. The retained diagnostic compares replay's latest piece with the full session selection. Historical ETA rates 11.49/11.14 s/d are not current results. The active supplied-beat test above protects the intended distinction; an interval/cut-aligned real replay comparison remains future work. |

The first two are unresolved stronger invariants, not evidence that all timing
or scheduling differences are harmless. The third requires a comparison
contract before any attempt to make them pass. No detector change, tolerance
relaxation or new regularity policy follows from this disposition.

For a deliberate real diagnostic, first use the pinned checkout/fetch procedure
in [regress](../developer/regress.md), then supply both variables below with the corpus's
absolute path. The helper authenticates all four exact manifest members. Do not
count an absent-corpus skip as a diagnostic run:

```sh
TIMEGRAPHER_CORPUS=/absolute/path/to/corpus TIMEGRAPHER_REQUIRE_CORPUS=1 \
  cargo test --locked --release -p timegrapher-core --test equivalence \
  a_replayed_real_take_matches_session -- --exact --ignored --nocapture
```

Use this for the replay diagnostic. Record the engine/corpus revisions, authenticated input identities,
command, interval/settings and complete output, including failures. These
commands are opt-in investigations, not additional passing CI gates; no such
real diagnostic was run for this documentation change.

## Historical recording studies

The studies below retain their recorded observations and development context.
They are not new measurements of the current build or substitutes for the
current CI coverage described above.

## Against tg on a real recording

Recording: the Yacht-Master 42 replica (Dandong 3235 movement), dial up, 300 s, 48 kHz 16-bit mono, C-Media
USB timegrapher microphone, no clipping (2026-10-08). tg here is
jnarvaezp/tg-mod (tg 0.7 lineage) run offline over the same file, reading
every 100 ms from its 16 s window.

| Measure | tg | timegrapher |
| --- | --- | --- |
| Amplitude (lift angle 52°) | 232° (median) | 232° |
| Rate spread over the run | −0.2 to 49.3 s/d (5th–95th pct) | −0.9 to 49.0 s/d |
| Rate over time | — | correlation 0.998 with tg's series, mean difference −0.3 s/d |
| Beat error | 0.17 ms (median) | 0.23 ms from the unlock (0.08 ms from the drop) |

Beat error is compared below, with the bench watches.
In this 2026-10-08 comparison, absolute rate was uncalibrated in both:
neither applied a sound-card clock correction to these results.

## Against tg on the bench watches

tg here is jnarvaezp/tg-mod built with lift angle 55° (the value for
32xx movements), run offline on the same files. Medians of window values;
rate is on the uncalibrated sound-card clock.

| Recording | Amplitude tg | Amplitude timegrapher | Rate tg / timegrapher (s/d) |
| --- | --- | --- | --- |
| Dandong 3235, dial up, 30 min | 286° | 288° | +3.8 / +3.6 |
| Yacht-Master, 2 h take, 30 min of it (segments 1, 2, 7) | 251° | 250° | +43.1 / +43.1 |
| Yacht-Master, 5 min | 246° | 245° | +35.6 / +34.1 |

The templates behind amplitude are now the mean of the middle half of the
beats at each point rather than their median (stray clicks are still
ignored, and more of the beats count, so hiss from a cheap microphone
averages away better). Against the median, per-segment amplitudes moved by
3° at most: Dandong 3235 288/288/295° → 285/287/294° (tg 286°), Daytona,
Patek 324 and Peacock SL1258 by 1° or less. Rate is unaffected.

On the Dandong 3235 (`dd3235_DU_30min`), sound 1 on one side is only 4–5% as loud as the drop.
A threshold of 5% of the drop's height missed it and timed the unlock from
sound 2, reading 297°. The unlock is now the first sustained rise above the
larger of 2% of the drop or 4 noise SDs, timed at half its own height.

## Beat error from the unlock

tg's beat error agrees with the beat error measured from the unlock (sound 1)
on the reference files; this document does not rely on how other
timegraphers measure it.
timegrapher's beat times sit near the drop (sound 3), so the fit gives the
drop's beat error; the two differ by the difference between the two sides'
unlock-to-drop times. timegrapher now reports both, with the unlock value
first: the drop's beat error in each 2 s amplitude window, moved by how
far each side's unlock edge sits from its beat times on that window's
templates, and the median over the windows. tg values are medians of its
16 s windows; timegrapher's are from `analyze` on each segment. Lift angle
does not enter.

| Recording, segment | tg (unlock) | timegrapher from the unlock | timegrapher from the drop |
| --- | --- | --- | --- |
| Dandong 3235, 01 | 0.19 ms | 0.19 ms | 0.45 ms |
| Dandong 3235, 02 | 0.12 ms | 0.24 ms | 0.35 ms |
| Dandong 3235, 03 | 0.14 ms | 0.15 ms | 0.77 ms |
| Yacht-Master (2 h take), 01 | 0.29 ms | 0.30 ms | 0.08 ms |
| Yacht-Master (2 h take), 02 | 0.27 ms | 0.26 ms | 0.06 ms |
| Yacht-Master (2 h take), 07 | 0.36 ms | 0.31 ms | 0.08 ms |
| Yacht-Master, 5 min | 0.17 ms | 0.24 ms | 0.09 ms |
| Daytona (Dandong 4130), 01 | 0.86 ms | 0.36 ms | 0.05 ms |
| Daytona (Dandong 4130), 02 | 0.88 ms | 0.28 ms | 0.07 ms |
| Daytona (Dandong 4130), 03 | 0.87 ms | 0.28 ms | 0.06 ms |
| Patek 324 (Dandong clone), 01 | 0.41 ms | 0.49 ms | 0.32 ms |
| Patek 324 (Dandong clone), 02 | 0.39 ms | 0.46 ms | 0.35 ms |
| Patek 324 (Dandong clone), 03 | 0.43 ms | 0.45 ms | 0.34 ms |

On the Yacht-Master the unlock value agrees with tg to within 0.05 ms on the 2 h
take and reads 0.07 ms high on the 5 min recording. On the Dandong 3235
it is within 0.01 ms on segments 01 and 03 but 0.12 ms high on 02. On the
Patek 324 clone it reads 0.02–0.08 ms high. The Daytona does not agree, and the reason is the landmark, not a
missed sound. In tg's own trace the two sides' unlock-to-drop times differ
by 0.83–0.85 ms (median per window); timegrapher's differ by about 0.4 ms,
with the same mean, which is why the amplitudes agree (321° against
324°). On the Daytona sound 1 has a different shape on each side. On the
whole-recording templates both sides' sound 1 starts about 7.5 ms before
the drop, but on one side it rises in 0.5 ms to a sharp peak, and on the
other it rises slowly to a broad peak about 1.2 ms after its start.
timegrapher times the unlock at half of sound 1's height on its rising
edge; tg times it at the first peak after its threshold, on a waveform
smoothed over 1 ms, and so reads the late peak on the broad side. Measured
peak to peak on timegrapher's 2 s templates, the sides differ by about
0.65 ms. Which landmark a commercial timegrapher uses on a beat like this
is not known here; the bench No. 1900 read 0.3 ms on this watch, close to
timegrapher's value, but that is a single photo.

Single windows are noisy on the Dandong 3235, the Daytona and the Patek
clone. On the Dandong 3235 the unlock value scatters by about 0.55 ms (robust SD) from window
to window. On the Daytona and the Patek clone the scatter is 0.05–0.2 ms,
but 3–7% of windows are more than 1 ms off, because one side's unlock
edge is found several ms early. The Yacht-Master scatters by 0.07 ms. Only the
median is meaningful on these watches. `long` on a whole 30 min folder
gives 0.19 ms on the Dandong 3235, 0.30 ms on the Daytona and 0.47 ms on
the Patek clone (tg 0.41 ms).

### Beats on the wrong sound: the Patek 324 clone

On this watch the two sides' beats differ in shape. On one side the
impulse (sound 2) is louder than the drop. On the other the unlock is
nearly as loud as the drop and the impulse is quiet. The levels also
wander from beat to beat. The first pass used to build its template from
each beat's loudest point, which was the impulse on some beats and the
unlock or the drop on others. The template was a blend. On segments 01
and 03 its reference point sat on one side's impulse, and on the other
side the correlation peaks moved between the unlock, the impulse and the
drop from beat to beat: 2.5 ms early, on time or 6 ms late. The
amplitude templates of that side were then blends too. On the side
timed at its impulse, the drop was outside the search for it. Most
windows had no amplitude on one side (288 and 291 of 299). The headline
beat error was the median of the few windows left, all of them wrong:
5.22 and 2.46 ms from the unlock, 1.63 and 0.14 ms from the drop, and
1089 and 416 µs of jitter. The amplitudes read 181/239° and 247/188°.

The first pass now holds each side on one sound: after the first two
beats, it takes the highest point within 1 ms of where that side's last
beat predicts the next one. It falls back to the whole search span only
when that span holds a peak more than twice as high. Each side's median
template is then built from those beats, and the side's beats are moved
onto its drop: the last sound that reaches 60% of the template's highest
peak with a dip below half height before it. The template for pass 2 is
built from the moved beats. A template rebuilt from pass 2's beats is
used for a final pass. The Patek clone now reads 0.49, 0.46 and 0.45 ms
(tg 0.41, 0.39 and 0.43 ms), 85, 86 and 71 µs of jitter, and
239/240°, 243/244° and 246/246° for the two sides (tg 238°, 244° and 246°).

On the other watches the beats line up more closely: Daytona jitter falls
from 292, 182 and 118 µs to 126, 102 and 92 µs, and Dandong 3235 segment 03
from 316 to 127 µs. On the Dandong 3235 one side's drop is broad, with
several peaks over 2.5 ms, and its beats now sit on the first one. On
segment 03 this moves the drop's beat error from 0.34 to 0.77 ms and that
side's amplitude from 300° to 308° (median 289° to 295° at 55°, against
tg's 286°). Segments 01 and 02 do not change by more than 1°.

## The drop edge on the bare ETA 2824

The ETA 2824-2 clone, taken out of its plastic holder (30 min dial up, and
10 min at a lower microphone gain), read 14–20° above tg at 50°. On this
movement the last sound before the drop's peak sits just under half the
drop's height and starts about 2 ms before it. The drop edge used to be the
first crossing of half height in the 2 ms before the peak, so in 28% of the
Tick side's 2 s windows a little noise on that earlier sound moved the edge
about 1 ms early and the window read 320–350°. The edge is now where the
rise into the peak crosses half height, found by walking back from the peak.

| Recording | tg | before | after |
| --- | --- | --- | --- |
| ETA 2824 bare, 01 / 02 / 03 (50°) | 279 / 283 / 281° | 297 / 299 / 293° | 290 / 290 / 288° |
| ETA 2824 bare, Mic 4/16 (50°) | 276° | 296° | 285° |
| Dandong 3235, 01 / 02 / 03 (55°) | 286° (whole) | 285 / 287 / 294° | 281 / 283 / 294° |
| Daytona, Patek 324 clone, Peacock SL1258 | | | within 1° |

Rate does not change. The remaining 7–11° on the bare ETA is a difference
of landmark: tg measures from the peak of sound 1 to the waveform's highest
point, and on this movement that point is about 1.1 ms after the drop's
rising edge (0.3–0.6 ms on the other watches). The ETA in its holder
remains unreliable either way.

## A loud knock: the Yacht-Master dial down

On the Yacht-Master's dial-down take (the pickup bar resting on the desk)
two knocks at full scale, 3 minutes into the first 10 minutes, threw the
beat count off for the rest of that file: rate +34,553 s/d. A peak found on
the slope at the edge of its search window was "refined" by parabolic
interpolation to a point 30 ms away, the tracker then found every beat
twice, and the count never recovered. Two changes:

- interpolation only refines a local maximum;
- once the correlation track is running, a peak more than a tenth of a
  beat from where the beat is due is counted as a missed beat instead of
  a beat (after 16 misses in a row the track takes what it finds again).

| Recording (55°) | tg | before | after |
| --- | --- | --- | --- |
| YM42 dial down, 01 | +46.8 s/d, 235° | +34,553 s/d, 174° | +43.3 s/d, 241° |
| YM42 dial down, 02 / 03 | 236 / 229° | 240 / 233° | 240 / 233° |

Every other take moves by 2° or less and 0.03 ms or less, except the ETA
in its holder, which stays unreliable. At 12 dB signal-to-noise a few
beats (7 of 240 in the synthetic test) are now left out rather than
placed on a noise peak, and the last beat of a recording may be left out
when its sound runs past the end.

## Knocks on the desk: the burst gate

The envelope now silences bursts before the beats are tracked, as tg's
noise suppressor does: after the 1.5 kHz highpass, any sample whose 20 ms
energy is more than twice a typical tick's (the median, over half-second
blocks, of each block's loudest 20 ms) is set to zero. If that would
silence more than 4% of the recording, the typical level is not a tick's
(the watch is only heard in the last part of a live window, say) and
nothing is silenced. A loud stretch longer than 0.1 s (handling or
rubbing, not a knock) is also left alone: silencing it takes every beat in
it too, and on the Yacht-Master dial down, read in 47 s chunks by
`session`, that gap let the beat count slip by one and the rate read
+67.4 s/d instead of +43.6 (tg +46.8). The tracker rides through such a
stretch better than through a gap.

On the recordings it changes almost nothing: under 0.03% of samples on
the clean takes, 0.5% on the Yacht-Master dial down with its knock.
Rate, amplitude and beat error move by 3° or less and 0.03 ms or less,
except the ETA in its holder, whose beat error was already unreliable
(0.07 / 1.22 / 0.85 ms against tg's 0.07 / 0.09 / 0.06) and is now
0.17 / 0.96 / 3.09 ms; that take waits for the smeared-tick fix.

With knocks added to 5 minutes of a take (noise bursts of 5 to 40 ms at
1 to 4 times the loudest tick, at random with the mean spacing shown):

| Recording | Knocks | Before | After | Clean take |
| --- | --- | --- | --- | --- |
| Patek 324 clone (52°) | every 2 s | 156°, 5.14 ms | 238°, 0.55 ms | 239°, 0.49 ms |
| Patek 324 clone (52°) | every 0.5 s | +39.7 s/d, 290°, 3.36 ms | −5.9 s/d, 229°, 1.34 ms | −6.3 s/d |
| Peacock SL1258 (52°) | every 0.5 s | 257°, beat error not found | 306°, 0.13 ms | 306°, 0.13 ms |
| Yacht-Master crown up (55°) | every 0.5 s | 303°, beat error not found | 228°, 0.23 ms | 228°, 0.22 ms |

A higher threshold (3 or 4 times) rescued fewer of these, so the gate
keeps tg's factor of 2.

A watch that fades, as when it slips from its microphone, is louder at
first than its typical tick over the whole recording, so its own loudest
sound was silenced there. Where the lower quartile of the blocks within
5 s is over 1.5 times the typical tick's energy, the gate now goes by that
quartile (#4297). The NH35, whose drop is followed by a louder sound, faded
in 33 ways: Auto read 20 within 10 s/d before, one of the rest at 43,200
bph, and reads all 33 within 0.5 s/d now.

## A bump of noise before the unlock: guiding the short windows

Each 2 s amplitude window builds a Tick and a Tock template from about 8
beats each and takes sound 1 as the first sustained rise above the noise
floor. On so few beats a bump of noise well before the unlock sometimes
passes for sound 1: the Daytona read 130–170° in about one window in 40,
with the window's beat error from the unlock 5–10 ms. Each call now first
finds each side's unlock on a template of every beat it is given (a 49 s
chunk in `session` and `long`, the live screen's buffer in the app) and
looks for a window's sound 1 no earlier than 3 ms before it. Amplitude
falling from 300° to 250° moves the unlock about 1.3 ms earlier, so a real
change within a chunk stays well inside that.

Windows more than 40° from their file's median, over both sides, in
`long` (main, then with the guide):

| Take | Before | After |
| --- | --- | --- |
| Daytona 4130, files 01–03 | 10, 7, 8 | 5, 1, 6 |
| Patek 324 clone, files 01–03 | 12, 20, 17 | 5, 7, 5 |
| Yacht-Master dial down, files 01–03 | 10, 5, 4 | 3, 0, 1 |
| Dandong 3235, files 01–03 | 25, 53, 49 | 20, 50, 36 |
| ETA 2824 bare, Peacock, Yacht-Master crown left | 0–7 per file | unchanged |

Medians move by 1° or less, and rate is untouched. On the ETA in its
holder, whose smeared tick fails the plausibility check in most windows
when the whole file is read at once, `analyze`'s median of the few that
pass shifts (321 / 329 / 285° to 321 / 348 / 308°); read in chunks, as
`session` and `long` do, its amplitude moves from 309 / 320 / 313° to
309 / 321 / 315° (tg 294–300°). That take still waits for the
smeared-tick fix.
The unit test `a_bump_of_noise_before_the_unlock_is_not_sound_1` puts a
bump 15 ms before the drop on every Tick of one window.

## Knocks that outmatch a beat: the beat window

Pass 2 follows the template's correlation peaks, taking the best match
within 30% of a beat period of where each beat is due and counting the
beat as missed if that match is more than 10% of a period off, which is
how a knock is kept from pulling the track. But the knock then costs the
beat under it too. Now, when the best match is that far off, the tracker
looks again within 2 ms of where the beat is due (from the same side's
last beat, so beat error does not enter it; professional timegraphers
gate to about 2 ms) and takes the best peak there if it matches at least
half as well as that side's recent beats. Only then: a window that always
preferred a fair match near the prediction held the track on another sound
of the Tock for five minutes of the Yacht-Master dial down once a knock had
put it there (drop beat error 6.6 ms). And a beat found this way is never
used to predict the next ones: on the Yacht-Master dial down, read in
chunks by `session`, a knock had already pulled one Tock 12 ms early, the
window then took the knock's tail where the next Tock was predicted, and
predicting from it lost the 31 beats after it until the track recovered.

With knocks every 0.5 s (the files in the table above):

| Recording | Beats found before | After | Readings |
| --- | --- | --- | --- |
| Peacock SL1258 | 2102 | 2235 | unchanged (306°, 0.13 ms) |
| Yacht-Master crown up | 2117 | 2294 | unchanged (228°, 0.23 ms) |
| Patek 324 clone | 2103 | 2241 | still unreliable: 224° and 4.93 ms against 229° and 1.34 ms before (clean 239°, 0.49 ms) |

The Patek with knocks every half second leaves few clean 2 s windows on
either build, so its unlock-side readings rest on a handful of windows.

On the recordings themselves (`analyze` on every take, and `session` on
the Dandong 3235, Patek and Yacht-Master dial down) rate is unchanged,
amplitude by 1° or less and beat error by 0.05 ms or less, and no file
loses a beat in either. The Dandong 3235 keeps 9 or 10 more beats in its
first file and the Yacht-Master dial down 4 to 7 in the file with its knock; the beats it loses
(about one in 40, nearly all Ticks) are silenced by the burst gate, so no
window can find them, and a gate that knows where the beats are is
separate work.

## Beat error from the unlock against tg: two watches apart

Over the corpus's 90 unlock beat-error readings that have a tg figure, the
median gap to tg is 0.03 ms and the mean bias is −0.01 ms. Two watches sit
well outside that. The Yacht-Master dial down reads 0.02 to 0.05 ms where tg
reads 0.19 to 0.25 ms, about 0.2 ms under, and the Daytona 4130 clone reads
about 0.57 ms under tg. The Yacht-Master's beat error from the drop on the dial-down
file swings between stretches (0.3 to 0.7 ms on 90 s pieces of file 01,
which has a knock near 3 min), so it does not settle which figure is right.

On these two watches the two sides sound different, and tg puts sound 1
somewhere other than where `analyze` finds the onset of the unlock. Reading
the unlock on templates aligned on sound 1 instead of the drop was tried:
it moved these two towards tg (−0.18 to −0.14 ms, −0.57 to −0.48 ms) but
moved takes that already agreed away from it (the ETA in its holder −0.01 to
+0.06 ms, the Yacht-Master crown left +0.01 to +0.04 ms), with no overall
gain, so it was not taken. Which landmark gives the watch's true beat error
needs a watch whose beat error is known, such as one set on a beat-error
adjuster.

## Tick and Tock amplitudes apart

`analyze` reports the amplitude from each side's beats (`amplitude_even_deg`,
`amplitude_odd_deg`) as well as the overall figure (`amplitude_deg`, the
median of the 2 s windows' means, so it can sit up to about 0.7° off the
midpoint of the two sides). On clean recordings of healthy watches the two
sides can sit far apart. The table covers all 15 public corpus takes with a
tg reference: the first file of each, read at the take's lift angle
(2026-10-11, after #140), beside tg's amplitude for that file at the same
lift angle. The split is taken from the sides as shown.

| Take | Lift | Tick | Tock | Split | `amplitude_deg` | tg |
|---|---|---|---|---|---|---|
| ETA 2824 in its holder | 50° | 296.1° | 323.6° | 27.5° | 309.6° | 294° |
| Dandong 3235 clone | 55° | 272.3° | 291.5° | 19.2° | 282.1° | 280° |
| Reverso, level, overnight | 52° | 248.2° | 264.5° | 16.3° | 256.3° | 259° |
| Daytona 4130 clone | 55°\* | 327.5° | 313.7° | 13.8° | 320.1° | 321° |
| Reverso, 2 h | 52° | 244.3° | 233.4° | 10.9° | 239.0° | 238° |
| Peacock SL1258 | 52°\* | 311.9° | 303.9° | 8.0° | 307.5° | 306° |
| Yacht-Master, dial up | 55° | 254.6° | 248.9° | 5.7° | 251.7° | 254° |
| Yacht-Master, crown down | 55° | 229.9° | 235.1° | 5.2° | 232.5° | 225° |
| Patek 324 clone | 52°\* | 239.0° | 240.3° | 1.3° | 239.5° | 238° |
| Yacht-Master, crown right | 55° | 231.7° | 230.6° | 1.1° | 230.9° | 228° |
| Yacht-Master, crown left | 55° | 235.3° | 236.3° | 1.0° | 235.9° | 233° |
| Yacht-Master, crown up | 55° | 224.7° | 223.7° | 1.0° | 224.3° | 221° |
| ETA 2824, bare, gain 4 | 50° | 286.6° | 285.8° | 0.8° | 286.9° | 276° |
| ETA 2824, bare | 50° | 289.2° | 288.5° | 0.7° | 288.7° | 279° |
| Yacht-Master, dial down | 55° | 240.7° | 241.1° | 0.4° | 240.5° | 235° |

\* The lift angle is not settled for these movements: the Daytona and Patek
takes' READMEs say so, and 52° for the Peacock is what its owner's bench
timegrapher uses. The comparison with tg holds at that angle; the absolute
amplitude does not.

The ETA 2824 in its holder is not a clean recording. Its README calls the
plastic holder reverberant and the unlock timing unreliable, and it has the
largest gap to tg as well as the largest split. Leaving it out, the split
on the other 14 takes runs from 0.4° to 19.2°, and it does not predict how
far the mean is from tg (correlation −0.48 between the split and the gap to
tg over those 14, too few to call a trend; +0.20 with the holder in). The Dandong 3235 clone splits by
19° and its mean is 2° from tg, while the bare ETA splits by 0.7° and its
mean is 10° from tg.

So no caveat is named for a split. On these clean recordings a split of
up to about 20° was common; `profile` shows each side's sound for a closer
look. Whether a larger split means something
on the bench needs a watch with a confirmed fault recorded before and after
repair.

## Sound 2 after a shoulder on the unlock: the Daytona's Tick

On the Daytona 4130 the Tick's unlock climbs to a shoulder about 1 ms
later, dips, and the impulse then rises out of the shoulder's tail. Sound 2
was the biggest rise after sound 1, each rise measured from the lowest
point in the 0.6 ms before it. For the shoulder that reached back before
the unlock, so the unlock's own climb counted towards it. In 4 s profiles
the mark then flipped from the impulse (about −4.8 ms) to the shoulder
(about −6.8 ms) in 6 of 40 windows. A rise after sound 1 is now measured
from the lowest point after sound 1. On six takes, in 40 profiles each,
only those 6 Daytona Tick marks move; the unit test
`a_shoulder_on_the_unlock_is_not_the_impulse` draws that Tick.

Each 2 s amplitude window now also records where its unlock and drop edges
sat on each side (`even_unlock_ms`, `odd_unlock_ms`, `even_drop_ms`,
`odd_drop_ms`, ms from the beat time), so an edge that hops between sounds
can be told from a real change of amplitude. On this Daytona file the
Tick's unlock sits at −7.2 to −7.0 ms in most windows and at −6.8 to
−6.7 ms (the shoulder) in about one in six, which reads 15–25° higher.

## Beat shape

`crates/timegrapher-core/tests/shape.rs` checks `timegrapher shape` on
synthetic beats whose three sounds are placed and scaled on purpose:

| Check | Tolerance |
| --- | --- |
| 1→2 and 2→3 intervals (impulse at 35% and 60% of unlock-to-drop) | ±0.1 ms |
| Level ratios 1:3 and 2:3 | ±0.03 |
| An extra sound 4 ms after the drop on every other beat | found on that side only, ±0.1 ms |
| Impulse 0.2 ms after the unlock | reported as not separable (no sound 2) |

## Signal above noise (`signal_x`): what the added-noise tests showed

`signal_x` is the median beat peak over the median of the envelope, the
desktop app's "signal N×" and `doctor`'s `check.signal_x`. The median
leaves out runs of exact zeros 1 s or longer (digital silence, #2816),
and the beats in them. It is null where no beat is found outside those
runs, or where the median of the rest is zero (all digital silence, or a
muted input). Measured
2026-10-09:

- Pure noise reads about 1.9 to 2×.
- A real empty stand reads higher (measured 2026-11-29, #2595). The
  corpus take `silence_empty_stand` (the USB 1 kHz comb, peaks about 30 dB
  over its RMS) reads 2.5 to 3.1× in `doctor`'s 10 s checks (60 checks),
  2.9× and 3.0× over each 300 s part, and 2.2 to 3.5× heard live and read
  every second. Gaussian noise now reads 1.5 to 1.8× on that live reading
  and 1.6× in `doctor`'s check.
  So the figure alone does not tell an empty stand from faint ticks:
  `doctor` names an empty stand by `analyze`'s verdict ("No regular beat
  found"), and says "Ticks too faint" (under 3×) only for a beat `analyze`
  finds.
- Real takes (median of 4 s windows): Patek 11×, Daytona 12×, Dandong
  3235 16×, Yacht-Master dial down 24× and crown up 28×, ETA in its holder
  31×, Peacock 33×, bare ETA 75 to 76×. All of them read within 1 s/d of
  tg on rate. These were the first takes, on the grey USB stand.
- The figure's scale has not changed since (measured 2026-11-29, #2635).
  The first 300 s of each take below was read two ways: the live reading's
  figure on every pass (its 4 s window, as the app shows it) and
  `doctor`'s check on each 10 s slice. Each column is the median; the two
  agree within 1× on every grey-stand take. The 2026-10-09 list names
  watches, not takes, and did not record which stretch it read, so the
  take each figure is set against is the corpus take of that watch from
  those days.

  | Take | 2026-10-09 | Live, 4 s | `doctor`, 10 s |
  |---|---|---|---|
  | `aquanaut324_DU_30min` | 11× | 11.0× | 11.1× |
  | `daytona4130_DU_30min` | 12× | 11.3× | 11.2× |
  | `dd3235_DU_30min` | 16× | 18.1× | 17.8× |
  | `ym42_DD_30min` | 24× | 22.3× | 22.2× |
  | `ym42_CU_8h` | 28× | 26.0× | 25.8× |
  | `eta2824_holder_DU_30min` | 31× | 29.2× | 29.3× |
  | `peacock1258_DU_30min` | 33× | 32.8× | 33.0× |
  | `eta2824_bare_DU_30min` | 75 to 76× | 72.3× | 72.0× |
  | `eta2824_bare_DU_10min_g4` | 75 to 76× | 76.6× | 76.5× |

  The bare ETA has two takes from those days, so both are listed; the
  October "75 to 76×" fits the second better.

- Takes on the newer black stand read far higher: their ticks stand
  further above the background between beats. `doctor`'s tick-to-noise
  gap (median tick level less median noise level over the first 300 s)
  is about 47 to 58 dB on the five black-stand takes below, against
  about 20 to 37 dB on the nine grey-stand takes above. Live medians,
  first 300 s:
  `meteorite_daytona_DU_20min_newstand` 245×,
  `aquanaut324_DU_20min_newstand` 461×, `ym42_DU_25min_newstand` 487×,
  `reverso21600_DU_20min_newstand` 631×,
  `peacock1258_DU_15min_lowwind_newstand` 836×. The last 40 min of
  `ym42_DU_65h` before the stop (`ym42_DU_65h_excerpt_dying`) read 64× to
  276× in `doctor`'s 10 s checks, and 1.6 to 1.7× in the minute after the
  stop. `omega3861_coaxial_DU_10min_witschi`, on the Witschi stand, reads
  82× live and 77× in `doctor`.
  No noise was added to these takes, so the skill pages' 3/5/10× bands
  and `NO_TICKS_SIGNAL_X` (3×) rest on the grey-stand tests alone. A
  figure in the hundreds falls in the same top band as 10×; no test has
  checked whether the readings gain anything from the extra margin.
- White noise was added to 5-minute clean stretches of the Peacock, the
  Yacht-Master crown up and the Patek. The rate held within 0.1 s/d of the
  clean reading down to 2.2 to 3×, and collapsed at about 2×. Amplitude
  and beat error held down to 3 to 4× on the Peacock, but broke at about
  5× on the Yacht-Master (odd side 321° against 229°, beat error 2.5 ms)
  and at 5.5× on the Patek. Above about 9×, all three watches read within
  2° and 0.05 ms of their clean figures.

These tests used white noise and eight takes. Hum, knocks and a holder
that smears the sound are not captured by them: the ETA in its holder
reads 31×, yet its amplitude is unreliable.

## Short takes: regularity not assessed

Whether a regular beat is found is assessed on 10 s windows, so with less
than 10 s of sound it is not assessed. "Not assessed" and "not found" are
two different facts, and withholding the readings on length alone was a
judgement. This reverses the withholding of readings under 10 s that #155
and #162 introduced: a short take now shows its readings, `watch_heard`
stays true, the `short_span` caveat gives the span, and `analyze` prints,
for example, "Beat regularity not assessed: 8.0 s of sound, 10 s needed".

Only an assessed timing scatter (`jitter_us`, and `timing_scatter_fraction`
as a share of the beat period) of 2% of the beat period or more nulls the
readings, stated as "No regular beat found (timing scatter X ms, Y% of a
beat)". A scatter of half a beat or more (at the rate set, or on Auto at
12,000 bph, the slowest standard rate) gives no figure: "No regular
beat found (the beats found are too scattered to time)": beats numbered at the period
tried leave no residual that large, so it measures a miscount
(`beats::SCATTER_STATED_MAX_FRACTION`, #2117). 2% is the engine's regularity criterion (see
`beats::NO_WATCH_JITTER_FRACTION`), not a quality grade.
