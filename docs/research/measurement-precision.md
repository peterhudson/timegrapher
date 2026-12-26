# Precision estimates and period-search assumptions

Open Timegrapher reports short-window precision estimates and searches for periodic
variation. Both use statistical reference models. Neither is a universal error
bound, a probability that a watch is faulty, or a substitute for checking the
recording and measurement context. This page describes the calculations as the code
does them.

## What the ± estimates

For time-ordered window values `x[0] … x[n−1]`,
[`confidence::standard_error`](../../crates/timegrapher-core/src/confidence.rs)
computes:

```text
d[i] = x[i+1] − x[i]
s = 1.4826 × median(|d − median(d)|) / sqrt(2)
r = lag-one correlation of x less its least-squares line, pooled over the levels
    (each level's line over all its runs; products only within a run, never across a hole)
rho = r + 2 × (1 + 3r) / n_bar, held to 0 … 0.99 (n_bar: the levels' mean length)
n_eff = n × (1 − rho) / (1 + rho)
SE = 1.2533 × s / sqrt(1 − rho) / sqrt(n_eff)
```

An amplitude's or a beat error's SE is held to `1.2533 × sd`, `sd` the same
values' standard deviation about their level's mean (#4238), before the
between-levels term is added.

Fewer than three values gives no estimate. `rho` is
[`confidence::corrected_lag_one`](../../crates/timegrapher-core/src/confidence.rs)
(#1544; levels and holes, #1637): the raw `r` reads low once the line is taken out, by about
`2 × (1 + 3r) / n` (Marriott and Pope 1954), and that bias is added back. The constants are Gaussian reference
factors: the MAD estimates a standard deviation, successive differences of
values with lag-one correlation `rho` have variance `2 × sigma² × (1 − rho)`,
and the median's asymptotic standard error is about `1.2533 × sigma / sqrt(n)`
for independent values. `n_eff` is the AR(1) effective number of readings
(Bretherton et al. 1999, *J. Climate* 12:1990): positively correlated readings
are worth fewer independent ones. A negative `rho` is taken as 0, so it never
narrows the ±. With `rho` 0 the formula is the independent-noise one,
`1.2533 × s / sqrt(n)`. The same
[`confidence::effective_readings`](../../crates/timegrapher-core/src/confidence.rs)
gives `series`' rate-amplitude `effective_readings`, there with the product of
the two series' lag-one correlations. One function serves every reading unit
and every interface: the app, `analyze`, `session`, the live screen and the
MCP server all read the ± from it.

Amplitude uses the available means of 2 s amplitude windows; unlock beat error
uses the available unlock-error values. Rate uses every other available 10 s
window, then filters non-finite rates before applying the same function
([`confidence`](../../crates/timegrapher-core/src/confidence.rs)). Taking every other
window removes ordinary 5 s overlap; the correlation the watch, stand or input
leaves between the windows taken is what `rho` allows for. Missing windows also
affect which observations are adjacent in the input to the estimator.

For the live averaging-time display,
[`measure::rate_se_over`](../../crates/timegrapher-core/src/measure.rs) further uses:

```text
m = ceil(number of supplied rate windows / 2)
a = clamp(average_s / 10, 1, m)
displayed SE = rate_se(rate_windows) × sqrt(m / a)
```

Here `m` counts supplied windows before the finite-rate filter. The lag-one
correction scales the effective count of the whole run and of a shorter average
alike, so their ratio stays `m / a` until `n_eff` reaches its limits. The live rate-window history reaches back to a
known break or gap, up to five minutes. This scaling is a window-scatter model,
not the fitted beat-time slope's covariance, nor a calibrated uncertainty model
for every averaging time or missing-data pattern.

Differencing and the line taken off before `rho` limit the contribution of
slow variation. Adding a linear drift to the window values shifts every
difference by the same amount and leaves the residuals about the line
unchanged, so the SE is unchanged. A slower curve or cycle does not cancel:
it raises `rho` and so widens the ±, since the take's median then depends on
where the take starts and stops. The ± does not describe the full range of a
drifting watch, and the samples alone cannot identify how much short-range
scatter belongs to the watch rather than extraction or the stand.

A supplied lift angle or clock correction can affect accuracy without appearing
in this SE. The lag-one correction models memory as AR(1); correlation of
another shape (a cycle, a level shift) is allowed for only as far as it shows
in the lag-one value.
The displayed ± is therefore an estimate conditional on the model, not a
confidence interval with guaranteed coverage on another recording.

## Existing precision probe

The archived October 2026 probe applies the actual `standard_error` function to
300 stationary Gaussian AR(1) values, over 2,000 repetitions per correlation
coefficient. Innovations are scaled by `sqrt(1 − rho²)` and the initial value is
standard Gaussian, so each model has unit marginal variance. The reference mean
and median are zero. These are synthetic values, not detected watch beats.

| Lag-one correlation | RMS error of sample median | Mean reported SE | Fraction within ±SE of zero |
| --- | ---: | ---: | ---: |
| 0 | 0.070913 | 0.072424 | 0.7000 |
| 0.5 | 0.107391 | 0.051307 | 0.3750 |
| 0.9 | 0.255929 | 0.022965 | 0.0685 |

Under these positively correlated models, successive differences get smaller
while the median's repeated-sample error grows. That table is the estimator
before the lag-one correction. The same program, with the same seed, against
the corrected `confidence::standard_error` (a new run, not archived):

| Lag-one correlation | RMS error of sample median | Mean reported SE | Fraction within ±SE of zero |
| --- | ---: | ---: | ---: |
| 0 | 0.070913 | 0.074751 | 0.7120 |
| 0.5 | 0.107391 | 0.123305 | 0.7440 |
| 0.9 | 0.255929 | 0.277851 | 0.7095 |

The probes demonstrate the estimator on these models, not that real watch
recordings follow them or have these errors. They exercise the generic median
SE, not the complete live rate fit and averaging-time pipeline. A unit test
(`standard_error_allows_for_correlated_readings`) keeps the coverage at these
three correlations between 55% and 85%. Sources, original output and reproduction instructions are in
[model probes](model-probes/README.md).

## Period-search reference model

[`longterm`](../../crates/timegrapher-core/src/longterm.rs) removes a slow trend,
centers finite grid values and replaces missing values by zero after centering
(the finite-data mean before centering). Its power spectrum is divided by a
local-median estimate of the noise level, using `median / ln(2)` because an
exponential mean-1 variable has median `ln(2)`.

The reference for each normalized power bin is exponential with mean 1. A sum
of `K` independent such bins would have a Gamma(`K`, 1) distribution. The search
scores the best of 1, 2, 4 or 8 harmonics against this reference, with harmonics
restricted to the searched band. Its Gamma-tail calculation is:

```text
P(X >= x) = exp(−x) × sum(i = 0 … K−1, x^i / i!)
score = −log10(P)
trials = max(1, searched FFT bins / padding factor × 4)
```

Those bins are not independent exponentials: local normalization, a finite
estimated noise floor, zero padding, harmonic sums and the running median's
own shape near its window all move them. So since #1195 the search is held to
a simulated null of its own pipeline, `data/period-null.json`, generated with
fixed seeds by `write_period_null_table` in
[`longterm/null_tests.rs`](../../crates/timegrapher-core/src/longterm/null_tests.rs):

- Two noise models. Readings (amplitude, beat error) are AR(1), indexed by
  the ρ the spectrum is whitened with. The beats' timing is a random walk
  (white rate noise integrated) plus white jitter, indexed by the crossover
  frequency where the two meet times the detrend's window (the span under
  the quadratic). The crossover is fitted to the median power in
  quarter-octave bands from twice the detrend's corner up, so a line, which
  lifts a few bins, does not move it; a walk with no floor in the band is its
  own cell.
- For each take length, grid step and mix: the whitened null spectrum's mean
  against f·w, which the search divides out (the random walk leaves a hump of
  2 to 2.5 just below the running median's corner, where it read false cycles
  at 5 to 10 times its stated rate), and the distribution of the maximum
  score over the searched band as a generalised extreme value (location and
  scale per cell, the shape per take length). A take between cells is
  interpolated; one outside the table is searched by the trials count alone
  and a cycle it names carries `period_search_uncalibrated`.

```text
threshold = the score noise's maximum reaches with chance false_alarm
significance = −log10(the tail of that maximum at the score)
```

Each frequency's whitened power is scored by its own null spread before the
maximum is taken. The timing null's mix (walk against white) is read from the
take itself and often misread on short takes, so its tail is the least
favourable over the simulated mixes that read as that mix. On fresh simulated
takes (200 a cell), readings' maxima fall under p 0.01 in 402 of 43,200 (432
expected) and under 0.001 in 40 (43); timing's in 320 and 27 of 42,000 (420
and 42), every mix at or under its bound. On 300 seeded 30 min takes of white
noise, a series names a cycle at p 0.01 in 1, 4 and 2 of them (rate,
amplitude, beat error), against 17, 10 and 7 before. A take whose timing spectrum, with the cycles it names taken out (with any
further harmonic of theirs that stands clear of the noise), sits
further from the fitted walk plus white than 99 in 100 simulated takes (rms of
the quarter-octave band powers, in decades; 2,000 a drawn mix) carries
`timing_model_misfit` on any rate cycle it names. On fresh takes with a sine
added (200 a cell) it is given on 251 of 41,780, every cell at or under its
bound. On 300 s and 600 s takes the limit is high (0.86 and 0.98 at mix 300),
so there it seldom fires. Outside the simulated models (a slow
wander under white readings, flicker in the timing) the rate is not
guaranteed.

The timing's first and last 5% are faded before its spectrum, and its steps
are whole beats, so the cycles named don't turn on the second the reading
starts on (#3901). Its rows of the table on 0.25 s and 4 s steps are drawn
with the fade. On fresh takes (300 a cell) their maxima fall under p 0.01 in
848 of 177,300 (1,773 expected) and under 0.001 in 76 (177). The rows on
0.5 s steps are the ones drawn before it, kept because they hold on fresh
takes with the fade: 123 and 9 of 23,100 (231 and 23).

Default acceptance also requires a folded component to explain at least 0.5%
of the detrended variance; up to four components are sought. The search refines
periods using folds and subtracts them before further searches. These additional
steps are part of the algorithm, not independent confirmations of the score.
The [long-run guide](../reference/long-runs.md#how-the-search-works) describes the workflow.

The reported `period² / run length` is a nominal resolution scale derived from
frequency spacing. It is not a fitted-period confidence interval, even where
shown with ±. Useful period discrimination also depends on signal support,
observed cycles, gaps and noise. Matching a wheel within that scale or 1% is a
catalogue association, not proof of a mechanical fault.

## Existing period and spectrum probes

The archived probe made 200 synthetic series per case, each with 2,048 values
at 1 s spacing, and called `longterm::analyse` with default settings.

| Noise input | Series with at least one component | Total components |
| --- | ---: | ---: |
| Gaussian white noise | 4 / 200 | 4 |
| AR(1), rho = 0.9 | 10 / 200 | 12 |
| White noise, second half of every 128-bin block missing | 5 / 200 | 5 |

The AR(1) recursion here starts at zero and uses **unscaled** unit-Gaussian
innovations, unlike the stationary unit-variance precision probe above. These
bounded counts are observations from the stated seeds and pipeline, not
population false-alarm rates. In particular, 4/200 white-noise detections alone
are not strong evidence against a 1% rate. The correlated example motivates
qualifying the model claim; it does not establish the noise process of a watch
or discredit any particular recorded cycle.

The same source also records a separate raw-FFT control: a 10-unit, 64 s sine
produced peak heights 10.000000000 with a full grid, 5.000000000 with every
second bin missing, and 1.816707781 with the middle half missing. This illustrated
the zero-filled, full-window normalization's dependence on support, which the
spectrum used then; it is not a test of the period-search significance model.
The spectrum now reads a grid with samples missing by Hann-weighted Lomb–Scargle, nothing
filled in (#652; [FFT guide](../reference/series.md)).

These are historical model observations assessed against
`009dcc6d54638ff4df51563941935ddc1c654a74`, retained with source and output hashes.
They are not new results from the current build. The archived files do not
establish the original compiler version or linked-artifact hashes. See the
[provenance and opt-in commands](model-probes/README.md) before comparing runs.
