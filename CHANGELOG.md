# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
Maintained from 1.0.3 onward; earlier entries list release dates only (see git
history and the GitHub releases for those).

Versions here are the `UAPSVersion` shared by the `UAPS.SDK` and `UAPS.CLI`
NuGet packages. The Rust engine carries its own crate version and is not
published to a registry — it ships inside those packages.

## [Unreleased]

### Added

- The NuGet packages carry `LICENSE` and `THIRD-PARTY-NOTICES`: the crates compiled into the native engine, with their
  licence texts, taken from the build being packed.
- The downloadable CLI bundles carry `LICENSE` and `THIRD-PARTY-NOTICES` too. The notices of the CLI, tool package and
  bundles, also cover the NuGet packages it contains, and in the bundles the .NET runtime.
- A schedule that leaves no time for a changeover its setup matrix asks for says so, as a `Duration` violation: for
  assignments kept in place (`FixedAssignments`), and for algorithms that do not read setup matrices. Kept work is judged
  by the time it has beyond its processing, so it need not state its setup, and it is never refused or moved for it.
- `Assignment.SetupMs`: the setup at the head of an assignment.

### Fixed

- An unavailable slot that starts more than 366 days after the start of the schedule no longer refuses the request
  ("starts at … ms, after its end at … ms").
- On a resource with a setup matrix, work no longer slips into the idle time ahead of a later part of a split
  operation: it got the setup it would have after that part, and the part kept the setup it had before.
- Assignments kept from an earlier plan, by `FixedAssignments` or by rescheduling, keep their setup time; it was read back
  as processing. Rescheduling places again a kept operation that lost its changeover because what ran before it moved,
  outside the frozen zone.
- The resource KPI counts the setup the plan gave each assignment, not the operation's own, which a setup matrix replaces.
- An operation that is interrupted at the end of a shift and resumed in the next is dispatched about as fast as other
  work. Schedules are the same.

### Changed

- The genetic search works on every late order, not only on the chain that ends last. The same seed gives another
  schedule than before where an order has a due date and lateness has a weight.
- Requires u-schedule 0.45.

## [1.15.0] - 2026-12-27

### Added

- `parallel` in a request (SDK `ScheduleRequest.Parallel`, `parallel` in the `options` of a request file): a genetic search
  places the schedules of a generation on several threads, one per core or `RAYON_NUM_THREADS`, and so tries more of
  them in its time. Off by default.
- A schedule that dispatching or a dispatching search placed lists the operations in the order they were decided
  (`decision_order`, SDK: `Schedule.DecisionOrder`), and a request can be decided by such an order instead of a rule
  (`decision_order`, SDK: `ScheduleRequest.DecisionOrder`). With `FixedAssignments` for what has started it carries a
  searched plan on when times slip; the rule used to decide the rest afresh, and what the search had gained was lost.
  Refused with a dispatching configuration or an algorithm.

### Fixed

- A job whose split operation ends late in a later part is reported late. Only the end of the first part was read.
- The operation after a fixed assignment on equipment with a set-up matrix changes over from the fixed one's product. The
  fixed one was not read, so its set-up came out short -- after an outage or a delay, when what has started is kept, too.
- A request whose equipment has a linked resource (`linked_resource_id`) is scheduled about as fast as one without. Every
  operation was placed in full at each decision, which took minutes when thousands of operations also took workers.
  Schedules are the same.

### Changed

- The dispatch search also moves tasks around their slack, so a late plan is improved further in the same time. The same
  seed gives another schedule than before.
- A dispatch search that has found nothing better for 20 generations starts over from its best schedule and new random
  ones, instead of closing in on one plan.
- Requires u-schedule 0.42.

## [1.14.0] - 2026-12-26

### Added

- `tardiness_weight` (SDK: `ScheduleRequest.TardinessWeight`) sets what a searching algorithm minimizes, from the plan's
  length alone (0) to the jobs' total tardiness alone (1). Without it a search minimizes what it did: the length plus a
  tenth of the tardiness. A weight outside 0 to 1 is refused.
- The result says how a genetic search went: `search` (SDK: `ScheduleResult.Search`) has the generations it ran, why it
  stopped, its cost, and the cost the dispatching rule reaches on its own.

### Changed

- Resources with calendars are scheduled faster, the more so the more working days are laid out: a request of 4,080
  operations on 46 machines whose 329 working days are calendar exceptions takes about 0.5 s where it took 2 s. The
  schedule is the same. Requires u-schedule 0.40.
- `GeneticAlgorithm`, `Production` and `Dynamic` start from the schedule of the request's dispatching rule and look
  around it. On large requests with calendars and due dates they used to return the rule's own schedule. How much is gained
  depends on the request, and some still get the rule's schedule: `search` tells the two costs apart. The same request
  can give another schedule than before.
- `Hybrid` chooses between its two schedules by the search's cost, tardiness included, where it took the shorter.
- `GeneticAlgorithm`, `Production` and `Dynamic` on a flexible job shop are never worse than the request's dispatching
  rule, as they already were on every other request.

## [1.13.0] - 2026-12-25

### Added

- `Operation.TransitTimeMs` (`transit_time_ms`) is applied: the job's next operation starts at least that long after
  this one ends. It holds no resource and passes through breaks and closed hours. A site transition between the two
  passes during it. When the next operation overlaps this one it is not applied, and the result's violations say so.
- SDK: `ScheduleRequest.Algorithm` and `TimeoutMs` choose among the engine's algorithms and bound a search;
  `ScheduleRequest.FixedAssignments` keeps assignments as they are (work already started, a confirmed plan) and places
  the rest around them. The three are in the request's JSON file too. Without them a request is scheduled as before.

### Fixed

- SDK: `MachineBreakdownEvent` and `WorkerUnavailableEvent` take the resource away from `StartMs` for `DurationMs`. They
  removed it for good, whatever the times. `MachineRecoveredEvent` and `WorkerAvailableEvent` give back what is left of
  that time.
- SDK: an operation whose candidate machines are all disabled is reported as not placed, and the rest is scheduled. It
  ran on any other machine.
- A local rescheduling strategy (`RightShift`, `AOR`, `Partial`) no longer fails with "the schedule breaks the request"
  when an operation it moves is followed by one it kept: what follows moves too. A maintenance event counts the
  operations inside its time as affected, as a breakdown does.
- An unavailable slot that runs past the planning year has no end: an operation only that resource can run is reported
  as not placed. It was placed after the slot, or the engine ended the caller's process.
- A panic inside the engine is a failed result; it ended the caller's process.
- A reschedule keeps the request's own `fixed_assignments`; a local strategy dropped them.
- A daily work window is read in the calendar's time zone, as its shifts and breaks are, not in UTC: that of the first
  candidate machine with a calendar, or of the request's first calendar.

### Changed

- The engine builds on u-schedule 0.39 and u-metaheur 0.21.
- The engine reads and writes its dates itself and no longer depends on `chrono`, which is no longer maintained
  (RUSTSEC-2026-0543). The strings are the same; a fraction finer than a millisecond is cut to the millisecond.

## [1.12.1] - 2026-12-21

### Fixed

- CLI: an upgraded tool runs its own engine. The tool package cannot carry the engine, so the first run downloads it;
  the copy was kept without its version, and every later version of the tool went on using it. A tool installed
  before therefore kept its old schedules and KPIs after an upgrade. The engine is now kept per version, and the one
  downloaded is the version's own, not the latest release. Each version needs the network on its first run.
- CLI: `uaps update` no longer replaces the engine under the version that is running.

## [1.12.0] - 2026-12-21

### Added

- SDK: `ScheduleRequestJson` writes a `ScheduleRequest` as a JSON file and reads it back as the same request —
  every section and field, including the names and codes the engine does not use and a calendar's time zone. It is
  the format `uaps` reads. `Read` refuses a key the format does not have, naming its place; a second overload
  reports such keys and reads the rest.
- CLI: a JSON input can hold every part of a request — calendars, setup matrices, skills, certifications, crews,
  materials, outsourcing, a dispatching rule, and all fields of jobs, operations and resources. The keys are listed
  in `samples/README.md`. Files that were valid before still are.

### Fixed

- SDK: `Operation.EarliestStart` holds the operation. It was listed as an engine property but never sent. With a time
  window that has an earliest start too, the later of the two holds.
- SDK: `Operation.AffectsUtilization = false` takes the operation out of the utilization figures (KPIs and the Excel
  dashboard). It had no effect. The resource still counts as occupied.
- `Operation.TransitTimeMs` is not applied to the schedule, and the result now says so in its violations. It was
  dropped in silence.
- Engine: a request with an `algorithm` (genetic, production, dynamic, CP-SAT, hybrid) and a `start_time_ms` starts
  then. When the request was a plain flexible job shop, the plan started at zero. Only the default scheduler, which
  the SDK and the CLI use, honoured it.
- Engine: the KPIs of `SchedulingEngine` count from the plan's start, as the SDK's do.
- CLI: `options.startTimeMs` in a JSON input is honoured. It was documented and read, but the schedule always
  started at zero.
- SDK: the KPIs of a plan that starts on a date (`StartTimeMs` other than zero) count from that start. Makespan was
  measured from 1970, so utilization and throughput came out near zero. `Schedule.StartTimeMs` and
  `Schedule.DurationMs` are new; `Schedule.MakespanMs` is still the instant the last work ends.
- CLI: a key in a JSON input that the format does not have is named on standard error. It was skipped in silence,
  so a misspelled field changed the plan without a word.

### Changed

- The engine builds on u-schedule 0.37 and u-metaheur 0.20. Since u-schedule 0.36 its dispatching, feasibility checks and search decoding do less work per
  decision, so large requests schedule faster. Schedules are unchanged, with one exception: a request that needs two
  resources of the same type and has a single capacity-one resource of that type now leaves the second requirement
  unassigned instead of booking that resource twice.

## [1.11.1] - 2026-11-12

### Fixed

- Engine: rescheduling with a request (`reschedule_request`, and the SDK's `Reschedule` / `ApplyEvent` with a
  strategy that keeps assignments) no longer fails with "the schedule breaks the request" when an event delays an
  early step of an order but does not touch its later steps. The steps that follow an affected operation — those
  that name it (or something after it) in `dependencies`, and the later steps of the same job — are now placed
  again with it, instead of staying pinned where they were, before their predecessor's new end.

## [1.11.0] - 2026-11-02

### Added

- Engine: a schedule request can keep assignments as they are. `fixed_assignments` (in the `uaps_schedule` request)
  pins each assignment: its resource is reserved over its interval, and its operation is not placed again. A
  resource held with it as a companion is pinned along with it. Parts of a split operation, and operations that hold
  no resource, are placed again. Only the default (dispatching) path reads pins; a request that also names an
  `algorithm` is refused rather than having its pins dropped.
- SDK: `SimulationSession.ApplyEvent(event, strategy)` now honours the strategy. With `RightShift`, `AOR` or
  `Partial` (given, or the event's recommended one), the assignments of the operations the event does not affect stay
  exactly as they were, and the engine places the rest within the session's calendars, unavailable slots and time
  windows. The affected operations may change order. `Full` and `TotalRegeneration`, and a session without a
  schedule yet, reschedule everything, as before. `SchedulerClient.Reschedule(previous, event, strategy, request)`
  is the same call outside a session.
- Engine: `uaps_reschedule` takes an optional `request`, the problem as it stands after the event (the
  `uaps_schedule` request shape). Given, the strategy keeps assignments as pins and the dispatching scheduler places
  the rest within the request's calendars, unavailable slots, time windows and uninterruptible operations.
  `RightShift`, `AOR` and `Partial` keep every assignment of the operations the event does not affect. `Full` and
  `TotalRegeneration` keep nothing but the time fence's frozen zone. A kept assignment that the new request forbids
  is released and placed again. Without `request`, the strategies shift the schedule's assignments as before and do
  not know those constraints.

## [1.10.0] - 2026-11-02

### Added

- An operation can be uninterruptible: `Operation.interruptible` (engine, default `true`) /
  `Operation.IsInterruptible` and `Uninterruptible()` (SDK). One that is not interruptible never pauses
  at a break or an unavailable slot — it runs whole inside one working stretch, before or after it
  (a curing or heat-treatment batch). Until now every operation paused at its calendar's breaks.
- `SimulationSession.Create(ScheduleRequest)` and `SimulationSession.FromSchedule(ScheduleRequest, Schedule)`:
  a session from a whole request keeps its calendars, start time, matrices and managers in every
  reschedule. The overloads that take jobs and resources reschedule without them, as before.

### Fixed

- A resource's unavailable slots (`Resource.unavailable`, SDK `WithUnavailable`) were accepted and
  ignored: the scheduler placed work inside them with no violation. They now block the resource —
  its calendar's working time minus the slots, or always working outside them when it has none.
- `SimulationSession` rebuilt jobs and operations from a few of their fields, so a reschedule lost each
  operation's time window (`WithEarliestStart`, deadlines), resource times and materials; it now copies
  them whole. A `MaintenanceScheduledEvent` now adds its slot to the resource's unavailable time
  instead of only marking the session changed.
- `Job.WithDueDate` documents how a `DateTime` is read: an `Unspecified` kind is taken as local time.

### Changed

- `UAPS.SDK` serializes the engine's wire format with a generated `JsonSerializerContext` instead of
  reflection and declares `IsAotCompatible`: it works in trimmed and ahead-of-time compiled hosts, and a
  trim or AOT warning in the SDK now fails its build. The JSON on the wire is unchanged.
- The engine builds on u-schedule 0.35 and u-metaheur 0.19. The operation-sequence search of
  `GeneticAlgorithm`, `Production` and `Dynamic` also moves an operation of a critical block to
  the block's front or back, and `CpSat` searches in rounds of limited discrepancy, so a search
  cut off by its time limit varies its first schedule near the root. Within 5 s the mean gap to
  the best known makespan falls from 1.5 % to 1.1 % on Brandimarte's mk01–mk10 and from 4.5 % to
  3.5 % on 20 JSPLIB instances; `CpSat` within 1 s from 21.6 % to 18.2 % on Brandimarte's.
  Schedules can differ from earlier results.

## [1.9.0] - 2026-10-29

### Added

- `Operation.ResourceTimes` (engine `resource_times`, builder `WithTimeOn`): an operation's time on
  a particular resource -- set-up, process and wait, each falling back to the operation's own
  `Time` when not given. It states the time there outright, so the resource's efficiency, a
  worker's proficiency and `WorkerTimeOverride` are not applied on top. A flexible shop whose
  machines run the same operation in different times (unrelated parallel machines) can now be
  stated as it is; every algorithm reads it. A time on a resource none of the operation's
  requirements may take, or a negative one, is a validation error (`InvalidReference`,
  `InvalidTimeRange`). The CLI's JSON input reads it as `resourceTimes`
  (`samples/004-machines-with-their-own-times.json`).

### Changed

- Behaviour change: the CLI no longer falls back to a built-in mock scheduler when the engine
  library cannot be loaded. The mock sequenced jobs by priority alone -- it ignored the
  dispatching rule, worker requirements, efficiency and per-resource times, and could put an
  operation on a resource that cannot run it -- so its schedule looked like an answer without
  being one. The CLI now fails with the loader's error (`uaps update` restores the library).
- Behaviour change: `GeneticAlgorithm`, `Production` and `Dynamic` (and the GA phase of `Hybrid`)
  search operation sequences and machine choices directly -- u-schedule's sequence GA, decoded
  into active schedules with a critical-path local search -- for a request the exact model
  states whole (one equipment requirement per operation among its candidates, job order,
  dependencies and earliest starts; no workers, calendars, splitting, materials, outsourcing,
  crews, ...). Other requests keep the search over dispatching orders. Within the same 5 s, the
  mean gap to the best known makespan falls from 13.2 % to 1.8 % on Brandimarte's mk01-mk10 and
  from 5.1 % to 1.1 % on eight JSPLIB instances, every schedule without violations.
- Behaviour change: `CpSat` (and the CP-SAT phase of `Hybrid`) states the request the way the
  dispatching scheduler does: an operation that one of several machines may run chooses among
  them, each for its own time there (resource efficiency included), and set-up and wait times,
  earliest starts and dependencies on other jobs' operations are kept. Before, every operation
  ran on its first candidate for its processing time alone, and a request with any of these was
  reported as breaking. `Auto` and `Hybrid` therefore use the exact search for more requests:
  what still keeps it out is several requirements per operation, workers, time windows beyond an
  earliest start, overlap or splitting, calendars, set-up matrices, materials, outsourcing, crews,
  sites, capacities above one and skill matrices. The schedule is read back with each
  operation's sites, tasks and due-date violations, as the other algorithms report it.
- Behaviour change: `CpSat` (and the CP-SAT phase of `Hybrid`) searches by branching on which
  operation a machine runs next, among those that could start before the earliest finish
  (Giffler-Thompson active schedules), with lower bounds from each job's remaining work and each
  machine's remaining load. The earlier search branched on start times and did not finish on five
  single-operation jobs, so it always ran to its time limit and reported `Feasible`; it now
  proves small job shops optimal well within it (Fisher & Thompson's 6 × 6 instance in under a
  thousand nodes) and returns as soon as it has. Schedules can differ from earlier results;
  makespans are never longer when the search finishes. `search_strategy`,
  `propagation_strength`, `restart_policy` and `num_workers` of the CP-SAT settings are accepted
  and not read: only the time limit changes the search.
- Behaviour change: `Hybrid` runs the `GeneticAlgorithm` first and then `CpSat` starting from the
  GA's schedule, instead of `CpSat` first and the GA after. The exact search begins bounded by the
  GA's makespan: it returns a shorter schedule, or, when it finishes within its time limit, proves
  the GA's optimal; on a request `CpSat` cannot state whole it is skipped as before. The choice
  between the two schedules is unchanged (fewer broken requirements, then the shorter).

### Fixed

- The engine builds on u-schedule 0.34 and u-metaheur 0.18, whose random-key search decodes its
  first population within the time limit: an algorithm that searches the dispatching order
  (`GeneticAlgorithm`, `Production`, `Dynamic`, the GA phase of `Hybrid`) with a `timeout_ms`
  no longer runs past it by the time the first population takes to decode.
- The `UAPS.SDK` and `UAPS.CLI` packages declare their license (MIT, the repository's `LICENSE`). They
  carried none, so a consumer that gathers third-party license texts from its packages found
  nothing to read for them.
- An operation's earliest start (`Operation.WithEarliestStart` · `time_window.earliest_start_ms`)
  holds it: the first operation's holds its job, a later operation's holds that operation. It
  was accepted and never read, so the operation could be placed before it. The other bounds of a
  time window (latest start, earliest and latest end) are still not applied, and a window that
  carries one is now reported as an unfilled requirement instead of being accepted in silence.

## [1.8.0] - 2026-10-25

### Added

- Engine calendars read shifts, breaks and holidays on a time zone's wall
  clock: `Calendar.utc_offsets` takes the zone as a schedule of offsets from
  UTC (a base offset and the instants it changes, for daylight saving). An
  empty schedule is UTC, so calendars that name no zone schedule as before.
  Holidays are dates — the calendar date of each value — compared with the
  local date. Crew shift assignments and outsourcing working days still read
  UTC.
- SDK: `Calendar.TimeZone` / `Calendar.WithTimeZone(TimeZoneInfo | string)`
  (an IANA name such as `Asia/Seoul`) — the request carries the zone to the
  engine as `UtcOffsetsDto`, laid out from a day before `StartTimeMs` to 367
  days after. `Calendar.IsHoliday` compares the date on the calendar's wall
  clock. `Resource.WithCalendar(id)`.
- Calendar date exceptions — overtime days, swapped holidays and closures:
  `Calendar.exceptions` (engine) lists dates that override the weekday rule
  and the holidays. A closed date starts no shift; a working date starts the
  shifts it names, or that weekday's shifts when it names none — even on a
  holiday. To work on a weekday that normally has no shift, name the shifts.
  Calendars without the list read as before. SDK: `CalendarException.Closed`
  / `CalendarException.WorkingDay(date, shifts…)` and
  `Calendar.WithException`; the request omits the list when it is empty.
- Breaks per shift — a day shift's lunch, a night shift's meal break:
  `Shift.breaks` (engine) holds breaks of that shift only, while
  `Calendar.breaks` still apply to every shift. A break after midnight in an
  overnight shift belongs to the shift that started the day before, and a
  shift's break does not stop work while another shift is on. Shifts without
  the list read as before. SDK: `Shift.Breaks` / `Shift.WithBreak`; the
  request omits the list when it is empty. `WorkingMinutesPerDay` subtracts
  them.

### Changed

- A calendar-wide break whose end is earlier than its start now spans
  midnight (23:50–00:10) instead of matching no minute.

### Deprecated

- `UAPS.SDK.Handlers` — `ICalendarHandler`, `RecurrenceHandler`, `ShiftHandler`,
  `CalendarPattern`, `BreakPeriod`, `ShiftDefinition`, `DateRange` and `TimeWindow`.
  Nothing in the SDK or the engine reads them: calendars reach the engine through
  `UAPS.SDK.Models.Calendar`, which now carries shifts, per-shift breaks, date
  exceptions and a time zone. The handlers expand dates on the machine's local time
  zone, so the same pattern gives different windows on differently configured
  machines. They are kept for compatibility only; move to
  `Calendar`.

### Fixed

- Build: the repository declares its own test runner (`global.json` — VSTest), so
  `dotnet test` on the SDK tests runs the same way from any checkout. Before, a
  `global.json` in a parent directory that chose Microsoft.Testing.Platform
  stopped the run with «All projects must use that test runner».
- SDK: `Resource.CalendarId` reaches the engine. It was accepted and never
  sent, so a resource with a calendar was scheduled as always available.
- The part of an overnight shift after midnight belongs to the day the shift
  started: a Friday 22:00–06:00 shift now covers Saturday 00:00–06:00, and
  does not cover Friday 00:00–06:00 unless a Thursday shift does. A shift that
  starts on a holiday contributes no hours after midnight either.
- A working window of an overnight shift ends at a break that starts after
  midnight, instead of running through it.
- The next working time is found across holidays of up to a month; a calendar
  closed for more than a week used to return the starting time unchanged.

## [1.7.0] - 2026-10-20

### Added

- `Job.IsSplittable` is applied: every operation of the job may be split, as
  with `Operation.IsSplittable` (it was accepted and ignored).
- Each assignment of a split operation carries `part` — which part
  (`index`, from 0) and how much of the processing it does (`work_ms`); the
  parts' `work_ms` add up to the operation's processing time. Assignments of
  an operation that runs whole carry none.

### Changed

- The engine builds on u-schedule 0.30, and every algorithm that places by
  the default scheduler (`Simple`, `GeneticAlgorithm`, `Production`,
  `Dynamic`) now applies lot splitting and overlap with everything else it
  keeps — workers, calendars, release times, set-ups. A request that splits
  or overlaps operations no longer goes to the previous genetic algorithm
  (one machine per operation, no workers, calendars or release times), and
  its warning is gone.
- Lot splitting chooses how many parts (1 to `SplitConfig.max_splits`, each
  at least `min_split_size_ms` of work) by when the operation ends: the work
  is shared so the parts end together, and an operation runs whole when that
  ends no later. It was always split as many ways as allowed, evenly, even
  when that ended later.
- An overlap (`OverlapConfig.min_predecessor_completion` on an operation)
  lets the next operation start once this one is that far along, by the time
  it actually takes, and the next operation no longer ends before this one.
- Tasks of a split operation are numbered across its parts, each on its
  part's equipment. A part was reported as an assignment of an operation
  `<id>_split_<n>` that the request does not have.

### Fixed

Rescheduling and what-if scenarios handle a split operation (one assignment
per part, same `operation_id`) as one operation: a delay shifts every part
rather than the first, an operation is listed and counted once, a part on a
frozen stretch of the time fence keeps the whole operation in place, the
reported delay change compares each part with itself, and a processing-time
change scales each part's `work_ms` along with its duration.

### Removed

The previous genetic scheduler (`GaScheduler`, its population and operator
types, `Operation::create_splits`) is gone — no algorithm reaches it any more.
`GaParams` stays as the parameters of the search over dispatching orders.
`tournament_size` and `convergence_threshold` (never read by that search) are
no longer fields of it; a request that still sends them is accepted. The
benchmark runner measures `SimpleScheduler::search`, and its result no longer
reports `generations`, `fitness` or `converged`.

### Known limitations

`OverlapConfig.transfer_batch_size` is not read (there is no quantity model).
`CpSat` states neither splitting nor overlap and says so in its warning.
Scheduling an operation that may be split tries several part counts, each
with the parts placed one after another: with splitting allowed on every
operation of a request of hundreds of jobs, one schedule takes tens of times
as long, and `GeneticAlgorithm`, `Production` and `Dynamic` — which consider
many schedules within their time limit — get through fewer generations. Allow
splitting only where it pays, or lower `ga_params.max_generations`.

## [1.6.0] - 2026-10-18

### Fixed

- **`Operation.Dependencies` (`WithDependencies`) is applied.** An operation
  starts once every operation it names has ended, in any job, with the
  default scheduler and the genetic algorithm; the other algorithms — and the
  genetic algorithm on a request with splitting or overlap, which still goes
  to the previous one — report an operation that starts too early as a
  `Precedence` violation. A
  dependency on an operation the request does not have, or a loop of
  dependencies and job order that would keep operations from ever starting,
  is refused for every algorithm (`success: false`).
- **A crew works only the equipment it is assigned (`Crew.WithEquipment`).**
  An operation done by that crew runs on the equipment both the operation
  and the crew name; with no equipment of its own named, on the crew's. If
  the crew is assigned none of the operation's equipment, the operation is
  scheduled without equipment and reported (`UnfilledRequirement`), as for a
  target site that keeps none of it.
- A crew assigned operation types (`AssignedOperationTypes`) no longer takes
  an operation of another type: the operation keeps its own worker
  requirements, and the mismatch is reported (`UnfilledRequirement`).

### Changed

- **`Production` and `Dynamic` now search the default scheduler's order, as
  `GeneticAlgorithm` does** (each within its own budget:
  `ProductionConfig.ga_params`, `DynamicSchedulerConfig`'s), so their
  schedules keep worker requirements, calendars, release times and
  everything else the default scheduler keeps. Both ran the previous genetic
  algorithm, which holds one machine per operation: on 100 random requests
  78 of their schedules broke the request (reported since 1.5.0); on 30 now,
  none. Production's campaign grouping never reached the schedule (the
  genetic algorithm re-sorted the jobs) and still does not; Dynamic's shift
  of each assignment to its pegged material's arrival moved assignments past
  each other and their jobs' order, and is replaced by the next item. A
  request that splits or overlaps operations still goes to the previous
  genetic algorithm with any of the three, with the same warning.
- **`Auto` picks `CpSat` only for a request its model states whole** — a
  plain job shop: one machine per operation, processing times only, no
  workers, calendars, release times, set-ups or other extensions. A small
  request with any of them goes to `Production` (the search). `Auto` used to
  pick `CpSat` for every request of up to 50 operations × resources, and its
  schedule broke whatever else the request asked. `Hybrid` likewise runs its
  `CpSat` phase only for such a request, and is then the genetic algorithm
  alone (no longer spending its time limit on a phase whose schedule could
  not be kept). `CpSat` chosen by name says in a warning which of the
  request's features its schedule does not keep.
- **A pegging engine's material availability is a release time for every
  algorithm**: an operation waits for its pegged materials, as for a
  material manager's arrival. Only `Dynamic` read it before, and only after
  placing.
- The genetic algorithm, `Production` and `Dynamic` no longer log that they
  ignore calendars, the skill matrix, materials, crews and the other
  extension fields: they have read them since they searched the default
  scheduler's order.
- **A schedule's tasks are now the stretches each operation actually works
  in.** An operation pauses wherever any resource it holds, or its daily
  work window, does not work, and its assignment runs from its start to its
  end over those pauses; its tasks used to be worked out again from the
  first resource's calendar alone, so they could disagree with the
  assignment — a later start, hours past the end, or work through another
  resource's pause, and an operation with `IsSplittable` false was reported
  as one task in a later unbroken stretch while its assignment paused over
  a break. The set-up is in the first tasks, as before.
- `Operation.IsSplittable` is documented as what it does: it allows lot
  splitting with `SplitConfig` (applied by the previous genetic algorithm).
  Every operation pauses outside working time whatever its value, as every
  assignment already did.

### Removed

- The engine's `scheduler::task_splitter` module, which nothing used any
  more.
- From the engine's Rust API, what no algorithm used any more: the
  `ProductionScheduler` and `DynamicScheduler` (with their result types),
  the campaign planner (`scheduler::campaign`, and `ProductionConfig`'s
  `campaign_config`, `enable_parallel` and `verbose`, which did not change a
  schedule), `DynamicSchedulerConfig`'s `fence_config`,
  `enable_material_constraints` and `default_reschedule_strategy` (read only
  by methods no algorithm called; rescheduling is the `Rescheduler`'s), the
  `ga::hybrid_sa`, `ga::nsga2` and `ga::auto_tuner` modules (used by no
  algorithm, only by benchmarks), and `cp::ga_solution_to_cp_initial`. The
  SDK and CLI did not reach any of them.

### Known limitations

`Job.IsSplittable` is still accepted and not applied (operations are split
per operation, `Operation.IsSplittable`).

## [1.5.0] - 2026-10-18

### Changed

- **`GeneticAlgorithm` now searches the order the default scheduler takes
  the jobs in** (a biased random-key genetic algorithm whose every candidate
  is a default-scheduler run), so its schedules keep everything the default
  scheduler keeps — worker requirements, calendars, release times, set-up
  matrices, linked resources, sites, materials, outsourcing — and are never
  worse than the default scheduler's. The cost is makespan plus a tenth of
  the total tardiness. `GaParams` maps to the search as population size,
  generations, elite ratio, stall generations (`convergence_generations`)
  and time limit; `tournament_size` and `convergence_threshold` are not
  used. Each candidate is a whole scheduling run, so a search without a time
  limit stops after 30 seconds (`DEFAULT_SEARCH_TIME_LIMIT_MS`). A request
  with operation splitting (`IsSplittable`) or overlap still goes to the
  previous genetic algorithm, which logs a warning that it does not apply
  worker requirements, calendars or release times.

- **The previous dispatching scheduler is gone.** Every request the default
  scheduler takes is placed on u-schedule; nothing falls back any more. In
  the engine's Rust API `SimpleScheduler::schedule` returns
  `Result<Schedule, ScheduleError>`: `Refused` when the request is malformed
  (the FFI answers `success: false`, as for other scheduling errors),
  `Broken` for a defect in the engine. A job without operations is skipped,
  as before.

- The default scheduler's new path now takes requests with operations
  without resources, daily work windows, `IsSplittable`, `SplitConfig`,
  `OverlapConfig` or `TimeWindow` (they used to go to the previous
  scheduler whole). An operation without resources still runs on the
  request's first calendar and is reported on `NONE`. A daily work window
  holds an operation to its hours — past midnight when it ends before it
  begins — and its work pauses outside them and resumes, as it does over a
  calendar's breaks. `SplitConfig`, `OverlapConfig` and an operation's
  `TimeWindow` are, as before, not applied by the default scheduler
  (the genetic algorithm applies splitting and overlap).
- Outsourced operations and requests with an outsourcing manager or a
  pegging engine are scheduled on the new path too, so every request the
  default scheduler takes now goes there. An outsourced operation is booked,
  as before, on `OUTSOURCE:<provider>` for its lead time (its own, else the
  provider's default, else its processing time) from when its job reaches
  it, without calendars and without tasks. The pegging engine is, as before,
  not read by the default scheduler.
- A job whose target site keeps none of an operation's equipment is
  scheduled on the new path too. The operation still runs without that
  equipment, as before — and the schedule now says so: a violation of the
  new type `UnfilledRequirement` names the operation, the equipment and the
  site.
- An operation that cannot be scheduled at all on the new path — its
  resources and its own hours never work together (a night work window on
  day-shift equipment) — is left out of the schedule and reported as an
  `UnfilledRequirement` violation; the rest of its job is scheduled without
  it. Before, the request went to the previous scheduler, which booked such
  an operation for no time or across a day it could not work in.

### Fixed

- The other algorithms (`Production`, `Dynamic`, `CpSat`, `Hybrid`, and
  `GeneticAlgorithm` on a request that splits or overlaps operations) do not
  read the whole request, and their schedules said nothing about what they
  left out. Each schedule is now judged by the default scheduler's check and
  says where it breaks the request: a violation per break, as
  `UnfilledRequirement` (a worker or other requirement not booked, or an
  operation not scheduled), `EarliestStart`, `Precedence`, `Capacity`, or the
  new `WorkingTime` (outside a calendar or work window) and `Duration`
  (shorter than its time). On 100 random requests, 78 of the production and
  dynamic schedulers' schedules break the request, all of them now saying so.
- `Hybrid` could return an empty schedule: when CP-SAT found nothing in its
  time limit, its makespan of 0 beat the GA's. It now takes the schedule
  that breaks the request less, then the shorter, and its GA phase is the
  `GeneticAlgorithm` search.
- `GeneticAlgorithm` no longer leaves workers out and starts jobs before
  their earliest start: on 100 random requests mixing alternatives,
  efficiencies, workers, set-ups, priorities, due dates and release times,
  79 of its schedules did one or both (no violation was reported). None of
  the new ones does, and their makespan is 6 % shorter than the default
  scheduler's on average.
- An operation without resources that runs into a break no longer starts
  over after it: it pauses and resumes, as operations with resources always
  have. Before, the work done before the break was thrown away while the
  reported start stayed before it, so the operation and its job ended up to
  the length of that work later.
- A request whose operation has a daily work window that never meets its
  equipment's calendar (night hours on day-shift equipment) no longer hangs
  the engine: splitting its work into tasks looked for working time without
  end.
- An operation with a daily work window past midnight that cannot finish
  before the window closes resumes in the next window. Before, the previous
  scheduler could book its equipment from its start until a window more than
  a day later.

## [1.4.0] - 2026-10-18

### Changed

- **The default scheduler (a request without `algorithm`, or with
  `"Simple"`) now places operations with the u-schedule dispatcher, so its
  schedules change.** The
  request is stated in u-schedule's terms — operations with their resource
  requirements, equipment efficiency and worker proficiency as speeds, crews,
  worker load factors as shares of a worker, linked resources, set-up
  matrices, site transitions as transport times between equipment, shift
  calendars, rule switching (`DispatchingConfig.MultiLayer`) decision by
  decision, each operation's materials — scheduled there, and read back into the same response: one
  assignment per resource with its site, the operation split at its
  calendar's breaks into tasks, the material and due-date violations. What
  changes:
  - An operation takes the resource on which it can **start earliest**, using
    an idle gap the resource has before its last booking; at the same start,
    the one that processes it fastest, then the first listed. Before, it took
    the resource that became free soonest after its last booking (plus
    set-up), whether or not the job was ready then.
  - **A worker is never booked beyond what they can do at once.** A worker
    taken whole no longer overlaps work they hold at a load factor; the
    previous scheduler could book both, and on 300 random requests mixing
    alternatives, efficiencies, workers, set-ups, due dates, release times,
    rules, rule switching, materials and calendars, 42 of its schedules held a resource
    beyond its capacity. None of the new ones does.
  - On a resource with a set-up matrix, the matrix's set-up replaces the
    operation's own set-up time instead of the larger of the two being taken.
  - On those 300 requests the makespan is shorter in 135, longer in 23 and
    the same in 142, and the total lateness against due dates is 14 % lower.
  A request using what the new path does not state yet — operation splitting
  or overlap, operation time windows or daily work windows, outsourcing,
  pegging, an operation without resources, a target site
  that keeps none of an operation's equipment — is scheduled as before.

## [1.3.1] - 2026-10-18

### Fixed

- **A request carrying a `SkillMatrix`, `CertificationMatrix`,
  `WorkerTimeOverride`, `CrewManager` or `MaterialManager` was refused by the
  engine** with `JSON parse error: invalid type: sequence, expected a map` (or
  `missing field`): the SDK sends these as lists of entries, the engine read
  them as maps keyed by a pair, which JSON cannot express. The engine now
  reads and writes the SDK's shapes, so these sections reach the scheduler.
- **Sequence-dependent set-up times never applied through the SDK**: `Job`
  did not send `ProductName`, so every set-up matrix lookup missed. It is now
  sent as `product_name`.
- The engine's certification vocabulary is the SDK's: levels `None`,
  `Basic`, `Advanced`, `Expert`, `Master` and targets `OperationType`,
  `Equipment`, `Product`. `Basic` scales processing time by 0.8 in the engine
  as it does in the SDK (was 0.7).

### Known limitations

These SDK fields are accepted and not yet applied by the engine:
`Operation.Dependencies` (operations of a job run in `Sequence` order only),
`Job.IsSplittable` (splitting is per operation) and `Crew.WithEquipment`.

## [1.3.0] - 2026-10-17

### Changed

- **The default (`Simple`) scheduler decides one operation at a time instead
  of one job at a time, so its schedules change.** Every unfinished job offers
  its next operation, placed at its earliest start; the earliest start is the
  decision time and the offers that can start then compete. The dispatching
  rule (or, with none, the job priority — lower value first) picks one on a
  context filled for that decision: the time, each job's work left, when it
  joined the queue, how many other waiting jobs want its next machine, the
  competitors' average operation and each resource's utilization. Before, jobs
  were sorted once on an empty context and each was booked whole: LWKR behaved
  as SPT, MWKR as LPT, WINQ and LPUL as input order, CR and ATC could not see
  the clock, and a machine idled for a job that was not ready while another
  waited. On Taillard's 40 job-shop instances (`engine/examples/taillard.rs`:
  one equipment per machine, no workers, calendars or set-ups) the mean
  makespan gap to the best known bound was 805–809 % whichever rule ran — a
  job was booked from its first operation to its last before the next was
  looked at, so with differing routings the schedule came out almost serial
  and the rules could not help — and is now 21.9 % with MWKR, 28.4 % FIFO,
  30.3 % SPT, 47.9 % LWKR and 42.0 % with no rule (every job had the same
  priority). A schedule you rely on may now differ in the order operations
  take a shared resource, their start times and the makespan; the placement
  of one operation — resource choice, efficiency, skills, calendars,
  set-ups, materials, crews, sites — is the same code as before.
- A job's `earliest_start` is kept: none of its operations starts before it.
  It used to be ignored.
- Violations for due dates are reported in input order of the jobs (they were
  in the order the rule sorted them).

### Fixed

- `DispatchingConfig.MultiLayer`, which the SDK sends, was dropped without a
  word. It is now used: at each decision the strategy picks the rule —
  `default_rule` or the first (highest `priority`) switch rule whose condition
  holds on the decision's state (time, delayed waiting jobs, queue length,
  most urgent priority, a resource's utilization), or the weighted `layers`.
  A switch condition is read as the SDK sends it (`{ "type": "TimeAfter",
  "threshold": 3600000 }`, `{ "type": "UtilizationAbove", "resource_id":
  "EQP-1", "threshold": 0.8 }`, `{ "type": "Always" }`); a name it does not
  know, a missing `resource_id` or a fractional count is refused.

## [1.2.1] - 2026-10-14

### Fixed

- The `CpSat` scheduler reported `Optimal` for any schedule it found and
  `Infeasible` whenever it found none, whether or not its search had finished.
  It now reports `Optimal` / `Infeasible` only when the branch-and-bound search
  ran to completion within the time limit, and `Feasible` (best schedule found)
  or `Timeout` (none found) when the limit cut it off. The documentation no
  longer calls it CP-SAT or "exact": it is this engine's own branch and bound.

### Changed

- The engine depends on `u-schedule` 0.16 and `u-metaheur` 0.8 (`u-schedule` 0.7
  and `u-metaheur` 0.4 before; their configuration builders now refuse an
  out-of-range value instead of clamping it, and the engine passes none). `u-schedule` 0.11's WSPT and ATC read a task's weight instead of
  deriving it from its priority; the engine now hands them the weight its
  priority convention (lower is more urgent) always meant, `1000 / (p + 1)`,
  so the dispatching order does not change. A negative priority now counts as
  0 for that weight; it used to produce an infinite or negative one.

## [1.2.0] - 2026-09-15

### Added

- The four what-if scenario types that were declared but refused since 1.1.0
  now do what their names say. `WhatIfScenario.AddJob` appends a copy of the
  job to the scenario request (a duplicate id is refused), `RemoveJob` drops
  the job and every dependency other operations had on its operations,
  `ChangeDueDate` sets the job's due date, and `ChangeSetupTime` scales the
  target resource's sequence-dependent setup matrix — default and entries —
  by a multiplier, and is refused for a resource without a matrix, since a
  scenario that changes nothing would report the baseline's numbers as its
  own. The scenario request now carries its own copy of the setup matrices so
  that scaling one never touches the baseline.
- `Operation.WithDependencies(params string[] operationIds)` — the builder
  the `Dependencies` list never had.

## [1.1.0] - 2026-09-10

### Added

- `samples/` — runnable CLI inputs, each small enough to check by hand, with the
  input schema documented alongside them. The README described a samples
  directory and three build scripts that did not exist; the scripts are gone
  from it and the samples now do.
- `Operation.WithWorkerCandidates(count, ids)` in the SDK, and
  `Operation::with_worker_candidates` in the engine — the worker counterpart of
  `WithEquipment`. Worker candidates could previously be set through JSON and
  FFI input but not through either builder, which is why the defect below was
  invisible to every test and visible only to callers outside the API.

### Fixed

- An operation that names worker candidates got them in the order they were
  written, not by when they were free. With two operators available, a second
  operation would take the one already busy and wait for them, serialising work
  that had idle capacity on both sides — a two-machine, two-operator cell ran at
  half its throughput. Equipment selection already chose the earliest-available
  candidate, and so did worker selection when no candidate list was given; only
  the listed-candidates path differed. Reachable through JSON and FFI input
  only: the builder API could not express worker candidates, which is why no
  test had ever covered that branch.
- A what-if scenario no longer starts from a different problem than its
  baseline. Building the scenario's copy of a request rebuilt each resource
  requirement through the builders, and the worker branch carried only the
  count across — so a worker-candidate restriction vanished and the load factor
  reset to 1.0. The comparison the whole feature exists to make was against a
  problem the caller never described. Requirements are now copied whole, with
  their own candidate lists rather than shared ones.
- The same clone dropped most of every object it copied, not only the worker
  requirements: it rebuilt each job, operation and resource through the
  builders, so only what a builder happens to carry survived — 6 of a job's 24
  fields, 5 of an operation's 26, 3 of a resource's 18. Dependencies, materials,
  time windows, transit times, capabilities, capacity and unavailable periods
  were all absent from the scenario, and each of them changes a schedule. The
  clone copies now instead of rebuilding, so a field added to a model cannot
  quietly fall out of it again.
- Four of the nine declared what-if scenario types — `AddJob`, `RemoveJob`,
  `ChangeDueDate`, `ChangeSetupTime` — had no implementation and fell straight
  through, so the scenario returned the baseline unchanged and was reported as
  a success. That is exactly what a caller sees when a real change turns out
  not to matter, and a what-if that cannot separate those two readings is worse
  than one that refuses. They now fail with a message naming the supported
  types. Implementing them is a separate piece of work; `ChangeSetupTime` in
  particular needs the setup matrices to be copied rather than shared.

## [1.0.3] - 2026-09-07

### Added

- `UAPS.CLI`'s first run downloads the native engine for the current platform,
  and that was written down nowhere. A .NET tool package is runtime-identifier
  neutral, so unlike the SDK package it cannot carry the engine binaries
  itself. The README now states this, names the cache directory, and gives two
  ways to avoid the download.

### Fixed

- The offline first-run path reported `A task was canceled` instead of the
  guidance written for it. `HttpClient` surfaces its own timeout as a
  cancellation rather than an `HttpRequestException`, so that case escaped the
  only `catch`. It is now caught and guarded on the caller's token, so a
  genuine caller-initiated cancellation still propagates unchanged.

### Changed

- The engine binary in these packages is rebuilt against `rand` 0.10 and now
  declares `rust-version = "1.87"`, verified by building on that toolchain. No
  public signature is added or removed, which is why this is a patch release.
- Assertions in the test suite move from `FluentAssertions` 7.0.0 to
  `AwesomeAssertions` 9.6.0. Version 8 of the former changed from Apache 2.0 to
  a proprietary licence; the community fork keeps an OSI licence and a path to
  current releases. Test-only — no shipped code is affected.
- Test tooling: `coverlet.collector` 10.0.1, `Microsoft.NET.Test.Sdk` 18.9.0,
  `xunit` 2.9.3, `xunit.runner.visualstudio` 4.0.0.
- CI installs the .NET SDK version the projects actually target. It had pinned
  9.0.x against `net10.0` projects and passed only because the runner image
  happens to also ship .NET 10.

## [1.0.2] - 2026-09-03

`UAPS.SDK` bundles the native engine binaries in the package under
`runtimes/{rid}/native/` instead of downloading them on first use. Release
distribution consolidated into this repository.

## [1.0.1] - 2026-09-03

## [1.0.0] - 2026-09-03
