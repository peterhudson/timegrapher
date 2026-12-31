# Roadmap

What the project is working on, what comes next, and ideas that are not yet
scheduled. Where a line links to an issue, the issue is the live record:
when they differ, the issue wins. Updated 31 December 2026.

If you'd like to help, read [CONTRIBUTING.md](CONTRIBUTING.md) first. Issues
labelled [`agent-ready`](https://github.com/peterhudson/timegrapher/labels/agent-ready)
are ready for someone outside the core team to claim, whether you write the
code yourself or with an AI agent. New ones come after 1.3 is out.

## Now: 1.3; 1.4 is next

Version 1.3 ([notes](packaging/release-notes/1.3.0.md)) listens to several
watches at once, each on its own microphone and in its own tab
([#1862](https://github.com/peterhudson/timegrapher/issues/1862)). It also drives motorised stands that turn the watch
through a test's positions ([#3030](https://github.com/peterhudson/timegrapher/issues/3030)), and test plans that run
several tests on a stand in a row ([#3062](https://github.com/peterhudson/timegrapher/issues/3062)). The next release is
**1.4** (below).

Bugs found in testing are fixed through the 1.x releases.
[#2130](https://github.com/peterhudson/timegrapher/issues/2130) gathers
the ones left over.

The app reads co-axial escapements as a beta ([#2313](https://github.com/peterhudson/timegrapher/issues/2313)): the rate
and beat error, and an amplitude marked as an estimate.

## Next: one headline per point release

After 1.3, each point release carries one large feature, in this
order:

| Release | Headline |
|---|---|
| 1.4 | [#1866](https://github.com/peterhudson/timegrapher/issues/1866) A watch report as a PDF, with the workshop's own name and logo. |
| 1.5 | [#1513](https://github.com/peterhudson/timegrapher/issues/1513) Translations, first wave of six languages. |
| 1.6 | [#3803](https://github.com/peterhudson/timegrapher/issues/3803) A version made for touch from the ground up. It starts with a design round. |

1.4 also carries [#2225](https://github.com/peterhudson/timegrapher/issues/2225), reading the positions against a measured reference rate, to poise and time a free-sprung balance together.
1.5 also carries [#2201](https://github.com/peterhudson/timegrapher/issues/2201), comparing two takes of the same watch, for example before and after a service or a mainspring change.

[#739](https://github.com/peterhudson/timegrapher/issues/739) Temperature, noted by hand or logged from a sensor beside a take, is being designed now. It has no release yet.

Still planned, with no release yet:
[#2287](https://github.com/peterhudson/timegrapher/issues/2287) the app
fetching newer calibre data.

Later, in this order, with no version yet:

- [#2202](https://github.com/peterhudson/timegrapher/issues/2202) A multi-day series in the style of chronometer certification.
- [#2203](https://github.com/peterhudson/timegrapher/issues/2203) Lift angle measured from slow-motion video.

Every point release also carries smaller work:

- Replacing the unmaintained `chrono` dependency flagged by a security advisory ([#1856](https://github.com/peterhudson/timegrapher/issues/1856)), release not yet set.
- Live and saved readings agree: [#1819](https://github.com/peterhudson/timegrapher/issues/1819), [#1817](https://github.com/peterhudson/timegrapher/issues/1817), [#1730](https://github.com/peterhudson/timegrapher/issues/1730), [#1917](https://github.com/peterhudson/timegrapher/issues/1917).
- An amplitude edge case: [#1791](https://github.com/peterhudson/timegrapher/issues/1791).
- Error bars (±) and confidence: [#1696](https://github.com/peterhudson/timegrapher/issues/1696), [#1739](https://github.com/peterhudson/timegrapher/issues/1739), [#1802](https://github.com/peterhudson/timegrapher/issues/1802).
- Period search: [#1793](https://github.com/peterhudson/timegrapher/issues/1793), [#1795](https://github.com/peterhudson/timegrapher/issues/1795), [#1848](https://github.com/peterhudson/timegrapher/issues/1848).
- Hardening from the outside audit: [#1674](https://github.com/peterhudson/timegrapher/issues/1674) to [#1680](https://github.com/peterhudson/timegrapher/issues/1680).

## Ideas, not scheduled

These have been suggested but not yet chosen. If one would help you, say why
in a comment on its issue, or file it through the
[idea form](https://github.com/peterhudson/timegrapher/issues/new/choose) if
it has none yet. Please don't start code for one until it is
scheduled: the design usually needs deciding first.

- A Positions Test at a third of the power reserve.
- A stand that reports its own angle.

## Not planned

- Escapements other than the Swiss lever and the co-axial.
