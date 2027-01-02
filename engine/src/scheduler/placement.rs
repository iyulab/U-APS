//! [`SimpleScheduler`]'s placement on u-schedule.
//!
//! The request is stated as a u-schedule problem ([`crate::adapter`]),
//! scheduled by its `SimpleScheduler`, and read back into this engine's
//! [`Schedule`]: an assignment per resource with its site (a linked resource
//! u-schedule books as a companion is not reported, as before), the
//! operation's work as tasks — one for each stretch it actually runs in,
//! between the pauses where its resources (and its own hours) do not all
//! work (an operation without resources on `NONE`, in its own hours) — and
//! the material and due-date violations.

use std::collections::{BTreeSet, HashMap, HashSet};

use u_metaheur::brkga::BrkgaConfig;
use u_schedule::models::joint_working_spans;
use u_schedule::scheduler::{DispatchSearch, SimpleScheduler as USScheduler};

use super::{
    Assignment, AssignmentPart, ConstraintType, Schedule, ScheduleError, SearchReport, Searched,
    SimpleScheduler, Violation,
};
use crate::adapter::{job_ready_ms, material_delays, outsourced, to_problem, MaterialDelay};
use crate::models::{SplitReason, Task, WorkingWindowEndReason};
use crate::{ResourceKind, ScheduleRequest};

/// Schedules `request` on u-schedule, or says why it cannot.
pub(super) fn schedule(request: &ScheduleRequest) -> Result<Schedule, ScheduleError> {
    place(request, |scheduler, problem, start| {
        Ok(Placed::decided(scheduler.schedule(problem, start)))
    })
}

/// A placement on u-schedule, and whether its dispatcher decided it: only then
/// is the order of its assignments the order of decisions.
struct Placed {
    schedule: u_schedule::models::Schedule,
    decided: bool,
}

impl Placed {
    fn decided(schedule: u_schedule::models::Schedule) -> Self {
        Self {
            schedule,
            decided: true,
        }
    }

    fn other(schedule: u_schedule::models::Schedule) -> Self {
        Self {
            schedule,
            decided: false,
        }
    }
}

/// Schedules `request` with the best dispatching order a random-key search
/// finds (u-schedule's `DispatchSearch`, `config`'s budget), weighing total
/// tardiness by `tardiness_weight` against makespan.
pub(super) fn search(
    request: &ScheduleRequest,
    config: BrkgaConfig,
    tardiness_weight: f64,
) -> Result<Searched, ScheduleError> {
    let mut report = None;
    let schedule = place(request, |scheduler, problem, start| {
        let found = DispatchSearch::new(scheduler, config)
            .with_tardiness_weight(tardiness_weight)
            .search(problem, start)
            .map_err(ScheduleError::Settings)?;
        // The search counts makespan on the plan's clock, the report from its start.
        let until_start = (1.0 - tardiness_weight) * start as f64;
        report = Some(SearchReport {
            generations: found.generations,
            stop_reason: found.stop_reason,
            tardiness_weight,
            cost: found.cost - until_start,
            dispatching_cost: found.dispatching_cost - until_start,
        });
        Ok(Placed::decided(found.schedule))
    })?;
    Ok(Searched {
        schedule,
        report: report.expect("a placed request was searched"),
    })
}

/// `(1 - w)` x the time from `start` to the last end + `w` x the total
/// tardiness of the jobs, in ms — the cost the searches minimize.
fn cost(
    schedule: &u_schedule::models::Schedule,
    problem: &u_schedule::Problem,
    start: i64,
    tardiness_weight: f64,
) -> f64 {
    let index = schedule.index();
    let tardiness: i64 = problem
        .tasks()
        .iter()
        .filter_map(|t| Some(t.tardiness_ms(index.task_completion_time(&t.id)?)))
        .sum();
    (1.0 - tardiness_weight) * (schedule.makespan_ms() - start) as f64
        + tardiness_weight * tardiness as f64
}

/// `problem` with every task released no earlier than `start`. The models that
/// take no start time of their own — the operation-sequence search, the exact
/// solver, the check — would otherwise place or accept work from time zero,
/// whatever the date the plan starts on.
fn released_from(problem: &u_schedule::Problem, start: i64) -> u_schedule::Problem {
    let tasks = problem
        .tasks()
        .iter()
        .cloned()
        .map(|mut t| {
            if start > 0 {
                t.release_time = Some(t.release_time.map_or(start, |r| r.max(start)));
            }
            t
        })
        .collect();
    u_schedule::Problem::new(tasks, problem.resources().to_vec())
        .expect("a later release leaves a stated problem well-formed")
}

/// Schedules `request` with u-schedule's operation-sequence genetic algorithm
/// (`SchedulingGaProblem`: an operation-sequence and machine-assignment
/// chromosome decoded into an active schedule, local search on the critical
/// path), `config`'s budget, weighing total tardiness by `tardiness_weight`.
/// Only for a request the exact model states whole (the engine's
/// `cp_unstated` is empty): the chromosome states an operation on one machine
/// among its candidates after its job's previous one and its dependencies,
/// from its release -- the same class. Never worse than the request's own
/// dispatching rule.
pub(super) fn sequence_search(
    request: &ScheduleRequest,
    config: u_metaheur::ga::GaConfig,
    tardiness_weight: f64,
) -> Result<Searched, ScheduleError> {
    use u_metaheur::ga::GaRunner;
    use u_schedule::ga::SchedulingGaProblem;
    let mut report = None;
    let schedule = place(request, |scheduler, problem, start| {
        let ga = SchedulingGaProblem::new(&released_from(problem, start))
            .with_tardiness_weight(tardiness_weight)
            .map_err(|refused| ScheduleError::Refused(vec![refused]))?;
        let own = scheduler.schedule(problem, start);
        let dispatching_cost = cost(&own, problem, start, tardiness_weight);
        let found = GaRunner::run(&ga, &config).map_err(ScheduleError::Settings)?;
        let searched = ga.decode(&found.best);
        let searched_cost = cost(&searched, problem, start, tardiness_weight);
        let (placed, cost) = if searched_cost <= dispatching_cost {
            (Placed::other(searched), searched_cost)
        } else {
            (Placed::decided(own), dispatching_cost)
        };
        report = Some(SearchReport {
            generations: found.generations,
            stop_reason: found.stop_reason,
            tardiness_weight,
            cost,
            dispatching_cost,
        });
        Ok(placed)
    })?;
    Ok(Searched {
        schedule,
        report: report.expect("a placed request was searched"),
    })
}

/// The request's kept assignments as u-schedule pins. u-schedule pins an
/// operation whole — every resource it holds — and this engine's schedule
/// lists a resource held as another's companion on no row of its own, so each
/// pinned resource brings its companions' pins over the same interval. A part
/// of a split operation, and an operation that holds no resource (away at a
/// provider, or with nothing to hold), cannot be pinned: they are placed again.
/// A pin states the set-up it was kept with, as far as its interval has time
/// for it beside the work: what it says of its set-up is no reason to refuse it.
fn pins(
    request: &ScheduleRequest,
    problem: &u_schedule::Problem,
) -> Vec<u_schedule::models::Assignment> {
    use u_schedule::models::Assignment as Pin;
    let companions: HashMap<&str, &[String]> = problem
        .resources()
        .iter()
        .map(|r| (r.id.as_str(), r.companions.as_slice()))
        .collect();
    let split: BTreeSet<&str> = request
        .fixed_assignments
        .iter()
        .filter(|a| a.part.is_some())
        .map(|a| a.operation_id.as_str())
        .collect();
    let mut out: Vec<Pin> = Vec::new();
    for a in &request.fixed_assignments {
        let Some(held) = companions.get(a.resource_id.as_str()) else {
            continue; // not a resource of the problem: OUTSOURCE:*, NONE, a removed one
        };
        if split.contains(a.operation_id.as_str()) {
            continue;
        }
        for resource in std::iter::once(&a.resource_id).chain(held.iter()) {
            let pin = Pin::new(&a.operation_id, &a.job_id, resource, a.start_ms, a.end_ms)
                .with_setup(a.setup_ms);
            if !out
                .iter()
                .any(|p| p.activity_id == pin.activity_id && p.resource_id == pin.resource_id)
            {
                out.push(pin);
            }
        }
    }
    let time_beside_work = time_beside_work(problem, &out);
    for (pin, time) in out.iter_mut().zip(time_beside_work) {
        pin.setup_ms = pin.setup_ms.min(time.max(0));
    }
    out
}

/// For each of `assignments`, the working time of its interval beyond the
/// operation's processing on the resources it holds -- the time there is to set
/// up in. Negative where the work itself does not fit; none for an operation
/// `problem` does not have.
fn time_beside_work(
    problem: &u_schedule::Problem,
    assignments: &[u_schedule::models::Assignment],
) -> Vec<i64> {
    type Piece<'a> = (&'a str, Option<i32>);
    fn piece(a: &u_schedule::models::Assignment) -> Piece<'_> {
        (&a.activity_id, a.part.map(|p| p.index))
    }
    let activities: HashMap<&str, &u_schedule::models::Activity> = problem
        .tasks()
        .iter()
        .flat_map(|t| &t.activities)
        .map(|a| (a.id.as_str(), a))
        .collect();
    let resources: HashMap<&str, &u_schedule::models::Resource> = problem
        .resources()
        .iter()
        .map(|r| (r.id.as_str(), r))
        .collect();
    let mut held: HashMap<Piece, Vec<&str>> = HashMap::new();
    for a in assignments {
        held.entry(piece(a)).or_default().push(&a.resource_id);
    }
    assignments
        .iter()
        .map(|a| {
            let Some(&activity) = activities.get(a.activity_id.as_str()) else {
                return 0;
            };
            let on = &held[&piece(a)];
            let calendars: Vec<&u_schedule::models::Calendar> = on
                .iter()
                .filter_map(|r| resources.get(r)?.calendar.as_ref())
                .chain(activity.calendar.as_ref())
                .collect();
            let working: i64 = joint_working_spans(&calendars, a.start_ms, a.end_ms)
                .iter()
                .map(|(from, to)| to - from)
                .sum();
            // A companion of another resource held takes no time of its own.
            let runs_on = on.iter().copied().filter(|r| {
                !on.iter().any(|p| {
                    resources
                        .get(p)
                        .is_some_and(|p| p.companions.iter().any(|c| c == r))
                })
            });
            let work = match a.part {
                Some(part) => activity.part(part).duration_on(runs_on),
                None => activity.duration_on(runs_on),
            };
            working - work.process_ms - work.teardown_ms
        })
        .collect()
}

/// Where `schedule` leaves no time for a changeover `matrices` ask for. An
/// assignment is judged by the time it has beside its work
/// ([`time_beside_work`]), not by the set-up it states: a person who keeps an
/// operation in its place states its interval, seldom how that divides.
fn missing_changeovers(
    problem: &u_schedule::Problem,
    matrices: &u_schedule::models::TransitionMatrixCollection,
    schedule: &u_schedule::models::Schedule,
) -> Vec<u_schedule::models::Violation> {
    if matrices.is_empty() {
        return Vec::new();
    }
    let mut judged = u_schedule::models::Schedule::new();
    let time = time_beside_work(problem, &schedule.assignments);
    for (a, time) in schedule.assignments.iter().zip(time) {
        judged.add_assignment(a.clone().with_setup(time.max(0)));
    }
    u_schedule::scheduler::check_changeovers(
        &judged,
        &u_schedule::scheduler::FeasibilityInput {
            tasks: problem.tasks(),
            resources: problem.resources(),
            constraints: &[],
        },
        matrices,
    )
}

/// Schedules `request` exactly: u-schedule's `ScheduleCpBuilder` model of the
/// problem the dispatching scheduler places (an operation choosing among the
/// machines that may run it), solved by u-metaheur's `BranchAndBoundSolver`
/// within `time_limit_ms`, from `start_from` when one is given. Returns the
/// schedule read back as the dispatching scheduler's is, and the solver's
/// solution (its status says how the search ended).
pub(crate) fn exact(
    request: &ScheduleRequest,
    time_limit_ms: i64,
    start_from: Option<&Schedule>,
) -> Result<(Schedule, u_metaheur::cp::CpSolution), ScheduleError> {
    use u_metaheur::cp::{BranchAndBoundSolver, CpSolution, SolverConfig, SolverStatus};
    use u_schedule::cp::ScheduleCpBuilder;
    let mut solution = CpSolution::empty(SolverStatus::Unknown);
    let schedule = place(request, |_, problem, start| {
        let problem = &released_from(problem, start);
        let builder = ScheduleCpBuilder::new(problem);
        // Room for every operation one after another on its slowest machine,
        // after the latest release.
        let work: i64 = problem
            .tasks()
            .iter()
            .flat_map(|t| &t.activities)
            .map(|a| {
                a.eligible_resources(problem.resources())
                    .into_iter()
                    .map(|r| a.duration_on([r]).total_ms())
                    .max()
                    .unwrap_or_else(|| a.duration.total_ms())
            })
            .sum();
        let released = problem
            .tasks()
            .iter()
            .flat_map(|t| {
                t.release_time
                    .into_iter()
                    .chain(t.activities.iter().filter_map(|a| a.release_time))
            })
            .fold(start, i64::max);
        let mut solver = BranchAndBoundSolver::new();
        if let Some(schedule) = start_from {
            let mut stated = u_schedule::models::Schedule::new();
            for a in &schedule.assignments {
                stated.add_assignment(u_schedule::models::Assignment::new(
                    &a.operation_id,
                    &a.job_id,
                    &a.resource_id,
                    a.start_ms,
                    a.end_ms,
                ));
            }
            solver = solver.with_incumbent(builder.incumbent(&stated));
        }
        let config = SolverConfig {
            time_limit_ms,
            ..SolverConfig::default()
        };
        let (placed, found) = builder.solve(&solver, &config, released + 2 * work);
        solution = found;
        Ok(Placed::other(placed))
    })?;
    Ok((schedule, solution))
}

/// Where `schedule` — by any of this engine's algorithms — breaks `request`,
/// judged by u-schedule's check on the request as the default scheduler
/// states it: an operation without resources (`NONE`) or away at a provider
/// (`OUTSOURCE:…`) as time of its own, and a changeover its set-up matrices
/// ask for and the schedule has no time for ([`missing_changeovers`]).
/// Lateness is not a break (it is reported as such), nor is what the schedule
/// already reports unfilled.
pub(crate) fn breaks(
    request: &ScheduleRequest,
    schedule: &Schedule,
) -> Vec<u_schedule::models::Violation> {
    use u_schedule::models::{Assignment as USAssignment, TimeOnlySpan};
    let adapted = to_problem(request);
    let Ok(problem) = adapted.problem else {
        return Vec::new();
    };
    let problem = released_from(&problem, request.start_time_ms);
    let mut us = u_schedule::models::Schedule::new();
    for a in &schedule.assignments {
        if a.resource_id == "NONE" || a.resource_id.starts_with("OUTSOURCE:") {
            us.time_only.push(TimeOnlySpan::new(
                &a.operation_id,
                &a.job_id,
                a.start_ms,
                a.end_ms,
            ));
        } else {
            let mut assignment = USAssignment::new(
                &a.operation_id,
                &a.job_id,
                &a.resource_id,
                a.start_ms,
                a.end_ms,
            )
            .with_setup(a.setup_ms);
            if let Some(part) = a.part {
                assignment = assignment.with_part(u_schedule::models::Part {
                    index: part.index,
                    work_ms: part.work_ms,
                });
            }
            us.add_assignment(assignment);
        }
    }
    let reported: BTreeSet<&str> = schedule
        .violations
        .iter()
        .filter(|v| matches!(v.constraint_type, ConstraintType::UnfilledRequirement))
        .map(|v| v.target_id.as_str())
        .collect();
    u_schedule::scheduler::check_schedule(
        &us,
        &u_schedule::scheduler::FeasibilityInput {
            tasks: problem.tasks(),
            resources: problem.resources(),
            constraints: &[],
        },
    )
    .into_iter()
    .chain(missing_changeovers(
        &problem,
        &adapted.transition_matrices,
        &us,
    ))
    .filter(|v| v.violation_type != u_schedule::models::ViolationType::DeadlineMiss)
    .filter(|v| !reported.contains(v.entity_id.as_str()))
    .collect()
}

/// Reports in `schedule` where it breaks `request` ([`breaks`]), each as the
/// constraint it breaks.
pub(crate) fn report_breaks(request: &ScheduleRequest, schedule: &mut Schedule) {
    use u_schedule::models::ViolationType as V;
    for v in breaks(request, schedule) {
        let kind = match v.violation_type {
            V::RequirementUnfilled | V::SkillMismatch | V::UnknownActivity => {
                ConstraintType::UnfilledRequirement
            }
            V::EarlyStart => ConstraintType::EarliestStart,
            V::PrecedenceViolation | V::SynchronizeViolation => ConstraintType::Precedence,
            V::CapacityExceeded | V::JoinedRunningLoad | V::MixedLoad => ConstraintType::Capacity,
            V::ResourceUnavailable | V::TimeWindowViolation => ConstraintType::WorkingTime,
            V::DurationTooShort | V::SetupTooShort => ConstraintType::Duration,
            V::DeadlineMiss => continue,
            V::Custom(_) => ConstraintType::UnfilledRequirement,
        };
        schedule.add_violation(Violation::broken(kind, &v.entity_id, v.message));
    }
}

/// States `request` as a u-schedule problem, has `run` place it with the
/// request's scheduler, and reads the placement back.
fn place(
    request: &ScheduleRequest,
    run: impl FnOnce(USScheduler, &u_schedule::Problem, i64) -> Result<Placed, ScheduleError>,
) -> Result<Schedule, ScheduleError> {
    if request.decision_order.is_some() && request.dispatching_config.is_some() {
        return Err(ScheduleError::Conflict(
            "decision_order and dispatching_config both say which operation goes first -- leave one of them out",
        ));
    }
    let adapted = to_problem(request);
    let problem = adapted.problem.map_err(ScheduleError::Refused)?;
    let mut scheduler = USScheduler::new()
        .with_transition_matrices(adapted.transition_matrices.clone())
        .with_fixed_assignments(pins(request, &problem));
    if let Some(engine) = adapted.rule_engine {
        scheduler = scheduler.with_rule_engine(engine);
    }
    if let Some(policy) = adapted.rule_policy {
        scheduler = scheduler.with_rule_policy(policy);
    }
    if let Some(order) = &request.decision_order {
        scheduler = scheduler.with_decision_order(order.iter().cloned());
    }
    let Placed {
        schedule: placed,
        decided,
    } = run(scheduler, &problem, adapted.start_time_ms)?;
    let placed_index = placed.index();
    // An operation u-schedule could not place at all — no time in which its
    // resources (and its own hours) work together — is reported, and its job
    // goes on without it. A late job is reported below, as this engine words
    // it; anything else breaks the problem.
    let unplaced: BTreeSet<&str> = problem
        .tasks()
        .iter()
        .flat_map(|t| &t.activities)
        .map(|a| a.id.as_str())
        .filter(|id| {
            placed_index.assignments_for_activity_all(id).is_empty()
                && placed_index.time_only_for_activity(id).is_none()
        })
        .collect();
    let broken: Vec<u_schedule::models::Violation> = placed
        .violations
        .iter()
        .filter(|v| v.violation_type != u_schedule::models::ViolationType::DeadlineMiss)
        .filter(|v| !unplaced.contains(v.entity_id.as_str()))
        .cloned()
        .collect();
    if !broken.is_empty() {
        return Err(ScheduleError::Broken(broken));
    }

    let resources: HashMap<&str, &crate::Resource> = request
        .resources
        .iter()
        .map(|r| (r.id.as_str(), r))
        .collect();
    let calendars: HashMap<&str, &crate::Calendar> = request
        .calendars
        .iter()
        .map(|c| (c.id.as_str(), c))
        .collect();
    let operations: HashMap<&str, (&crate::Job, &crate::Operation)> = request
        .jobs
        .iter()
        .flat_map(|job| {
            job.operations
                .iter()
                .map(move |op| (op.id.as_str(), (job, op)))
        })
        .collect();
    let companions_of: HashMap<&str, &[String]> = problem
        .resources()
        .iter()
        .map(|r| (r.id.as_str(), r.companions.as_slice()))
        .collect();
    // The working time u-schedule placed each operation in.
    let us_calendars: HashMap<&str, &u_schedule::models::Calendar> = problem
        .resources()
        .iter()
        .filter_map(|r| Some((r.id.as_str(), r.calendar.as_ref()?)))
        .collect();

    let mut schedule = Schedule::new();
    if decided {
        let order = placed.decision_order();
        schedule.decision_order = order.into_iter().map(String::from).collect();
    }

    // Placements in the order u-schedule made them, one operation at a time
    // — by start, since it decides at the earliest start each time. An
    // operation without resources competes for nothing; it goes where its
    // start falls, as this engine records it, after the placements starting
    // no later (after the operation before it, too), jobs in input order.
    let job_index: HashMap<&str, usize> = request
        .jobs
        .iter()
        .enumerate()
        .map(|(i, j)| (j.id.as_str(), i))
        .collect();
    let mut order: Vec<(&str, (i64, usize))> = Vec::new();
    let mut listed: HashSet<&str> = HashSet::new();
    for a in &placed.assignments {
        if listed.insert(&a.activity_id) {
            order.push((&a.activity_id, (a.start_ms, job_index[a.task_id.as_str()])));
        }
    }
    let mut time_only: Vec<(&str, (i64, usize))> = placed
        .time_only
        .iter()
        .map(|s| {
            (
                s.activity_id.as_str(),
                (s.start_ms, job_index[s.task_id.as_str()]),
            )
        })
        .collect();
    time_only.sort_by_key(|&(_, key)| key);
    for (id, key) in time_only {
        // At a common start the decisions went by rule; jobs in input order
        // is how this engine breaks ties.
        let at = order
            .iter()
            .position(|&(_, k)| k > key)
            .unwrap_or(order.len());
        order.insert(at, (id, key));
    }
    let order: Vec<&str> = order.into_iter().map(|(id, _)| id).collect();
    let activities: HashMap<&str, &u_schedule::models::Activity> = problem
        .tasks()
        .iter()
        .flat_map(|t| &t.activities)
        .map(|a| (a.id.as_str(), a))
        .collect();
    // When each job reaches its next operation: its ready time, then the end
    // of the operation before.
    let mut reached: HashMap<&str, i64> = request
        .jobs
        .iter()
        .map(|j| (j.id.as_str(), job_ready_ms(request, j)))
        .collect();
    for op_id in order {
        let (job, op) = operations[op_id];
        // An operation's materials, checked when the job reaches it: waiting
        // for one that arrives later, or short of one.
        let mut at = reached[job.id.as_str()];
        for delay in material_delays(request, op, at) {
            match delay {
                MaterialDelay::Until { material_id, at_ms } if at_ms > at => {
                    schedule.add_violation(Violation::material_availability_violation(
                        &op.id,
                        &material_id,
                        at_ms - at,
                    ));
                    at = at_ms;
                }
                MaterialDelay::Until { .. } => {}
                MaterialDelay::Short {
                    material_id,
                    required,
                    available,
                } => schedule.add_violation(Violation::material_shortage_violation(
                    &op.id,
                    &material_id,
                    required,
                    available,
                )),
            }
        }
        if let Some(span) = placed_index.time_only_for_activity(op_id) {
            reached.insert(job.id.as_str(), span.end_ms);
            // Away at its provider: no tasks of this plant's own.
            if let Some((provider, _)) = outsourced(request, op) {
                schedule.add_assignment(Assignment::new(
                    op_id,
                    &job.id,
                    format!("OUTSOURCE:{provider}"),
                    span.start_ms,
                    span.end_ms,
                ));
                continue;
            }
            schedule.add_assignment(Assignment::new(
                op_id,
                &job.id,
                "NONE",
                span.start_ms,
                span.end_ms,
            ));
            let own: Vec<&u_schedule::models::Calendar> =
                activities[op_id].calendar.iter().collect();
            for task in tasks_of(
                job,
                op,
                joint_working_spans(&own, span.start_ms, span.end_ms),
                op.time.setup_ms,
                request.calendars.first(),
            ) {
                schedule.add_task(task);
            }
            continue;
        }
        // The operation whole, or each part of it a split placed — a part
        // holds its own resources over its own span.
        let mut parts: Vec<(
            Option<u_schedule::models::Part>,
            Vec<&u_schedule::models::Assignment>,
        )> = Vec::new();
        for &a in placed_index.assignments_for_activity_all(op_id) {
            match parts.iter_mut().find(|(p, _)| *p == a.part) {
                Some((_, group)) => group.push(a),
                None => parts.push((a.part, vec![a])),
            }
        }
        parts.sort_by_key(|(p, _)| p.map(|p| p.index));
        let mut pieces = Vec::new();
        let mut op_end = i64::MIN;
        for (part, all) in &parts {
            // A resource held as a companion of another the part runs on.
            let held: Vec<&u_schedule::models::Assignment> = all
                .iter()
                .copied()
                .filter(|a| {
                    !all.iter().any(|p| {
                        companions_of
                            .get(p.resource_id.as_str())
                            .is_some_and(|c| c.contains(&a.resource_id))
                    })
                })
                .collect();
            let (start, end) = (held[0].start_ms, held[0].end_ms);
            op_end = op_end.max(end);
            let setup = held.iter().map(|a| a.setup_ms).max().unwrap_or(0);
            for a in &held {
                let mut assignment =
                    Assignment::with_setup(op_id, &job.id, &a.resource_id, start, end, setup);
                assignment.site_id = resources
                    .get(a.resource_id.as_str())
                    .and_then(|r| r.site_id.clone());
                assignment.part = part.map(|p| AssignmentPart {
                    index: p.index,
                    work_ms: p.work_ms,
                });
                schedule.add_assignment(assignment);
            }

            // The work in the stretches it runs in: while every resource
            // held and the operation's own hours work together, as u-schedule
            // placed it.
            let primary = held[0].resource_id.as_str();
            let calendar = resources
                .get(primary)
                .and_then(|r| r.calendar_id.as_deref())
                .and_then(|id| calendars.get(id).copied());
            let joint: Vec<&u_schedule::models::Calendar> = all
                .iter()
                .filter_map(|a| us_calendars.get(a.resource_id.as_str()).copied())
                .chain(activities[op_id].calendar.as_ref())
                .collect();
            // u-aps names the workers it picked by requirement, not a crew's.
            let workers: Vec<String> = if op.crew_id.is_some() && is_crewed(request, op) {
                Vec::new()
            } else {
                held.iter()
                    .filter(|a| {
                        resources
                            .get(a.resource_id.as_str())
                            .is_some_and(|r| r.kind == ResourceKind::Worker)
                    })
                    .map(|a| a.resource_id.clone())
                    .collect()
            };
            for (span, setup, reason) in
                stretches(joint_working_spans(&joint, start, end), setup, calendar)
            {
                pieces.push((span, setup, reason, primary, workers.clone()));
            }
        }
        reached.insert(job.id.as_str(), op_end);
        let required = op
            .required_resources
            .iter()
            .find(|r| r.resource_type == crate::ResourceType::Worker)
            .map_or(0, |r| r.quantity as u32);
        let total = pieces.len() as u32;
        for (k, (span, setup, reason, primary, workers)) in pieces.into_iter().enumerate() {
            let mut task =
                task_of(job, op, k as u32, total, span, setup, reason).with_equipment(primary);
            if !workers.is_empty() {
                task = task.with_workers(workers, required);
            }
            schedule.add_task(task);
        }
    }

    // What could not be filled, in the order of the request.
    for (op_id, why) in &adapted.unfilled {
        schedule.add_violation(Violation::unfilled_requirement_violation(
            op_id,
            why.clone(),
        ));
    }
    for job in &request.jobs {
        for op in job
            .operations
            .iter()
            .filter(|o| unplaced.contains(o.id.as_str()))
        {
            let why = placed
                .violations
                .iter()
                .find(|v| v.entity_id == op.id)
                .map_or_else(String::new, |v| format!(": {}", v.message));
            schedule.add_violation(Violation::unfilled_requirement_violation(
                &op.id,
                format!("Operation {} could not be scheduled{why}", op.id),
            ));
        }
    }
    // What was kept stays where it stands; where that leaves no time to change
    // over to it, the schedule says so. Work placed here has its changeovers.
    if !request.fixed_assignments.is_empty() {
        for v in missing_changeovers(&problem, &adapted.transition_matrices, &placed) {
            schedule.add_violation(Violation::broken(
                ConstraintType::Duration,
                &v.entity_id,
                v.message,
            ));
        }
    }
    SimpleScheduler::check_due_dates(&mut schedule, &request.jobs);
    Ok(schedule)
}

/// `op`'s work as tasks, one per stretch of `spans` it runs in, in order:
/// `<operation>-T001`, `-T002`, … The set-up comes first, in as many
/// stretches as it takes; the rest of each stretch is processing. A stretch
/// that ends before the work does says why from `calendar` (the first
/// resource's) when the pause is that calendar's, else as the end of a shift.
fn tasks_of(
    job: &crate::Job,
    op: &crate::Operation,
    spans: Vec<(i64, i64)>,
    setup_ms: i64,
    calendar: Option<&crate::Calendar>,
) -> Vec<Task> {
    let stretches = stretches(spans, setup_ms, calendar);
    let total = stretches.len() as u32;
    stretches
        .into_iter()
        .enumerate()
        .map(|(k, (span, setup, reason))| task_of(job, op, k as u32, total, span, setup, reason))
        .collect()
}

/// Each of `spans` with the set-up it carries (the set-up first, in as many
/// stretches as it takes) and why it ends — as [`tasks_of`] reads them.
fn stretches(
    spans: Vec<(i64, i64)>,
    setup_ms: i64,
    calendar: Option<&crate::Calendar>,
) -> Vec<((i64, i64), i64, SplitReason)> {
    let last = spans.len().saturating_sub(1);
    let mut setup_left = setup_ms;
    spans
        .into_iter()
        .enumerate()
        .map(|(k, (begin, end))| {
            let setup = setup_left.min(end - begin);
            setup_left -= setup;
            let reason = if k == last {
                SplitReason::None
            } else {
                match calendar.and_then(|c| c.find_working_window_end(begin)) {
                    Some((at, WorkingWindowEndReason::BreakStart)) if at == end => {
                        SplitReason::BreakStart
                    }
                    Some((at, WorkingWindowEndReason::Holiday)) if at == end => {
                        SplitReason::Holiday
                    }
                    _ => SplitReason::ShiftEnd,
                }
            };
            ((begin, end), setup, reason)
        })
        .collect()
}

/// The `k`-th of `total` tasks of `op`: `<operation>-T00k+1` over `span`.
fn task_of(
    job: &crate::Job,
    op: &crate::Operation,
    k: u32,
    total: u32,
    (begin, end): (i64, i64),
    setup: i64,
    reason: SplitReason,
) -> Task {
    let mut task = Task::new(
        format!("{}-T{:03}", op.id, k + 1),
        &op.id,
        &job.id,
        begin,
        end,
    )
    .with_setup(setup)
    .with_process(end - begin - setup)
    .with_splittable(op.is_splittable || job.is_splittable)
    .with_split_info(k, total, reason);
    if let Some(name) = &job.product_name {
        task = task.with_product_name(name);
    }
    task
}

/// Whether `op`'s crew takes the operation (operational, as u-aps reads it).
fn is_crewed(request: &ScheduleRequest, op: &crate::Operation) -> bool {
    op.crew_id
        .as_deref()
        .and_then(|id| request.crew_manager.as_ref()?.get_crew(id))
        .is_some_and(|c| c.is_operational())
}
