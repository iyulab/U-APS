//! Rescheduling with the request: the strategy keeps assignments as pins and
//! the dispatching scheduler places the rest, so the result keeps the
//! request's unavailable slots — which the request-less strategies, shifting
//! assignments on their own, do not know.

use uaps_engine::*;

const HOUR: i64 = 3_600_000;

fn op(id: &str, job: &str, machine: &str, hours: i64) -> Operation {
    Operation::new(id, job, 1)
        .with_time(0, hours * HOUR, 0)
        .with_equipment(vec![machine.to_string()])
}

/// Two lots on M1 (2 h each) and one on M2 (3 h).
fn request(m1: Resource) -> ScheduleRequest {
    ScheduleRequest::new(
        vec![
            Job::new("A").with_operation(op("A-1", "A", "M1", 2)),
            Job::new("B").with_operation(op("B-1", "B", "M1", 2)),
            Job::new("C").with_operation(op("C-1", "C", "M2", 3)),
        ],
        vec![m1, Resource::equipment("M2")],
    )
    .with_start_time(0)
}

fn on(schedule: &Schedule, op: &str) -> Vec<(String, i64, i64)> {
    let mut rows: Vec<(String, i64, i64)> = schedule
        .assignments
        .iter()
        .filter(|a| a.operation_id == op)
        .map(|a| (a.resource_id.clone(), a.start_ms, a.end_ms))
        .collect();
    rows.sort();
    rows
}

#[test]
fn a_breakdown_keeps_the_unaffected_and_places_the_rest_outside_the_slot() {
    let before = SimpleScheduler::new()
        .schedule(&request(Resource::equipment("M1")))
        .expect("schedules");
    // M1 breaks down 1 h in, for 5 h: the caller's request now says so.
    let after = request(Resource::equipment("M1").with_unavailable(TimeSlot::new(HOUR, 6 * HOUR)));
    let event = ScheduleEvent::MachineBreakdown {
        resource_id: "M1".into(),
        start_ms: HOUR,
        duration_ms: 5 * HOUR,
    };
    for strategy in [
        Some(RescheduleStrategy::RightShift),
        Some(RescheduleStrategy::AOR),
        Some(RescheduleStrategy::Partial),
        None,
    ] {
        let result = Rescheduler::new()
            .reschedule_request(&before, &event, strategy, &after)
            .expect("reschedules");
        // C on M2 is not affected: kept exactly.
        assert_eq!(
            on(&result.schedule, "C-1"),
            on(&before, "C-1"),
            "{strategy:?}"
        );
        assert!(!result.affected_operations.contains(&"C-1".to_string()));
        // Nothing on M1 works inside the breakdown.
        for a in result
            .schedule
            .assignments
            .iter()
            .filter(|a| a.resource_id == "M1")
        {
            for t in result
                .schedule
                .tasks
                .iter()
                .filter(|t| t.operation_id == a.operation_id)
            {
                assert!(
                    t.plan_end_ms <= HOUR || t.plan_begin_ms >= 6 * HOUR,
                    "{strategy:?}: {} works {}..{} in the breakdown",
                    a.operation_id,
                    t.plan_begin_ms,
                    t.plan_end_ms
                );
            }
        }
        assert!(
            result.schedule.violations.is_empty(),
            "{:?}",
            result.schedule.violations
        );
    }
}

#[test]
fn a_full_reschedule_keeps_nothing_and_matches_scheduling_the_request() {
    let before = SimpleScheduler::new()
        .schedule(&request(Resource::equipment("M1")))
        .expect("schedules");
    let after = request(Resource::equipment("M1").with_unavailable(TimeSlot::new(HOUR, 6 * HOUR)));
    let event = ScheduleEvent::MachineBreakdown {
        resource_id: "M1".into(),
        start_ms: HOUR,
        duration_ms: 5 * HOUR,
    };
    let result = Rescheduler::new()
        .reschedule_request(&before, &event, Some(RescheduleStrategy::Full), &after)
        .expect("reschedules");
    let fresh = SimpleScheduler::new().schedule(&after).expect("schedules");
    for id in ["A-1", "B-1", "C-1"] {
        assert_eq!(on(&result.schedule, id), on(&fresh, id), "{id}");
    }
    assert_eq!(result.strategy_used, RescheduleStrategy::Full);
}

#[test]
fn a_kept_assignment_the_request_now_forbids_is_placed_again() {
    // C would be kept, but the caller's request makes M2 unavailable where C
    // sits: C is released and placed after the slot.
    let before = SimpleScheduler::new()
        .schedule(&request(Resource::equipment("M1")))
        .expect("schedules");
    let mut after = request(Resource::equipment("M1"));
    after.resources[1] = Resource::equipment("M2").with_unavailable(TimeSlot::new(0, HOUR));
    let event = ScheduleEvent::OperationDelay {
        operation_id: "A-1".into(),
        delay_ms: HOUR,
    };
    let result = Rescheduler::new()
        .reschedule_request(&before, &event, Some(RescheduleStrategy::AOR), &after)
        .expect("reschedules");
    assert!(result.affected_operations.contains(&"C-1".to_string()));
    for t in result
        .schedule
        .tasks
        .iter()
        .filter(|t| t.operation_id == "C-1")
    {
        assert!(
            t.plan_begin_ms >= HOUR,
            "C-1 works {}..{}",
            t.plan_begin_ms,
            t.plan_end_ms
        );
    }
    assert!(
        result.schedule.violations.is_empty(),
        "{:?}",
        result.schedule.violations
    );
}

/// One order with two steps on one machine (step 2 depends on step 1), 30 minutes each.
fn two_step_request(m1: Resource, written_down: bool) -> ScheduleRequest {
    const MIN: i64 = 60_000;
    let step = |id: &str, seq: i32| {
        Operation::new(id, "P", seq)
            .with_time(0, 30 * MIN, 0)
            .with_equipment(vec!["M1".to_string()])
    };
    // The order inside a job holds without being written down; a dependency list says it too.
    let second = if written_down {
        step("P-2", 2).with_dependencies(vec!["P-1".to_string()])
    } else {
        step("P-2", 2)
    };
    ScheduleRequest::new(
        vec![Job::new("P")
            .with_operation(step("P-1", 1))
            .with_operation(second)],
        vec![m1],
    )
    .with_start_time(0)
}

#[test]
fn a_breakdown_inside_an_early_step_also_moves_the_later_steps_of_the_order() {
    for written_down in [true, false] {
        later_steps_move_with_the_affected_one(written_down);
    }
}

fn later_steps_move_with_the_affected_one(written_down: bool) {
    // Step 1 sits 0:00-0:30, step 2 sits 0:30-1:00. A breakdown 0:10-0:20 touches only step 1:
    // step 2 does not overlap it. Keeping step 2 where it was while step 1 is pushed past the
    // breakdown would put step 2 before its predecessor ends — the plan would break its own
    // precedence. The steps that follow an affected one move with it.
    const MIN: i64 = 60_000;
    let before = SimpleScheduler::new()
        .schedule(&two_step_request(Resource::equipment("M1"), written_down))
        .expect("schedules");
    let after = two_step_request(
        Resource::equipment("M1").with_unavailable(TimeSlot::new(10 * MIN, 20 * MIN)),
        written_down,
    );
    let event = ScheduleEvent::MachineBreakdown {
        resource_id: "M1".into(),
        start_ms: 10 * MIN,
        duration_ms: 10 * MIN,
    };
    for strategy in [
        Some(RescheduleStrategy::RightShift),
        Some(RescheduleStrategy::AOR),
        Some(RescheduleStrategy::Partial),
    ] {
        let result = Rescheduler::new()
            .reschedule_request(&before, &event, strategy, &after)
            .unwrap_or_else(|e| {
                panic!("{strategy:?} (dependencies written down: {written_down}): {e}")
            });
        let end_of = |op: &str| {
            result
                .schedule
                .assignments
                .iter()
                .filter(|a| a.operation_id == op)
                .map(|a| a.end_ms)
                .max()
                .unwrap()
        };
        let start_of = |op: &str| {
            result
                .schedule
                .assignments
                .iter()
                .filter(|a| a.operation_id == op)
                .map(|a| a.start_ms)
                .min()
                .unwrap()
        };
        assert!(
            start_of("P-2") >= end_of("P-1"),
            "{strategy:?}: step 2 starts {} before step 1 ends {}",
            start_of("P-2"),
            end_of("P-1")
        );
        assert!(
            result.affected_operations.contains(&"P-2".to_string()),
            "{strategy:?}: the later step is placed again with the affected one"
        );
        assert!(
            result.schedule.violations.is_empty(),
            "{strategy:?}: {:?}",
            result.schedule.violations
        );
    }
}

/// Steps of a job, each `(machines, hours)`, uninterruptible.
fn chain(job: &str, steps: &[(&[&str], i64)]) -> Job {
    steps
        .iter()
        .enumerate()
        .fold(Job::new(job), |j, (k, (machines, hours))| {
            let mut step = Operation::new(format!("{job}-{}", k + 1), job, k as i32 + 1)
                .with_time(0, hours * HOUR, 0)
                .with_equipment(machines.iter().map(|m| m.to_string()).collect());
            step.interruptible = false;
            j.with_operation(step)
        })
}

const LOCAL: [RescheduleStrategy; 3] = [
    RescheduleStrategy::RightShift,
    RescheduleStrategy::AOR,
    RescheduleStrategy::Partial,
];

#[test]
fn a_maintenance_moves_what_follows_the_operation_it_pushes_back() {
    // A-1 on M1 0..2, A-2 on M2 2..4; M1 is maintained 1..3.
    let jobs = || vec![chain("A", &[(&["M1"], 2), (&["M2"], 2)])];
    let request = |m1: Resource| {
        ScheduleRequest::new(jobs(), vec![m1, Resource::equipment("M2")]).with_start_time(0)
    };
    let before = SimpleScheduler::new()
        .schedule(&request(Resource::equipment("M1")))
        .expect("schedules");
    let after = request(Resource::equipment("M1").with_unavailable(TimeSlot::new(HOUR, 3 * HOUR)));
    let event = ScheduleEvent::MaintenanceScheduled {
        resource_id: "M1".into(),
        start_ms: HOUR,
        duration_ms: 2 * HOUR,
    };
    for strategy in LOCAL {
        let result = Rescheduler::new()
            .reschedule_request(&before, &event, Some(strategy), &after)
            .expect("reschedules");
        assert_eq!(
            on(&result.schedule, "A-1"),
            [("M1".to_string(), 3 * HOUR, 5 * HOUR)]
        );
        assert_eq!(
            on(&result.schedule, "A-2"),
            [("M2".to_string(), 5 * HOUR, 7 * HOUR)]
        );
        assert_eq!(result.affected_operations, ["A-1", "A-2"]);
        assert!(result.schedule.violations.is_empty());
    }
}

/// What the request forbids beyond the event moves with what follows it too: a
/// slot the event does not name, a machine that is no longer a candidate.
#[test]
fn what_follows_a_released_assignment_is_released_with_it() {
    let event = ScheduleEvent::OperationDelay {
        operation_id: "B-1".into(),
        delay_ms: 0,
    };
    let request = |first: &[&str], m1: Resource| {
        ScheduleRequest::new(
            vec![
                chain("A", &[(first, 2), (&["M2"], 2)]),
                chain("B", &[(&["M4"], 1)]),
            ],
            vec![
                m1,
                Resource::equipment("M2"),
                Resource::equipment("M3").with_unavailable(TimeSlot::new(0, 3 * HOUR)),
                Resource::equipment("M4"),
            ],
        )
        .with_start_time(0)
    };
    let before = SimpleScheduler::new()
        .schedule(&request(&["M1", "M3"], Resource::equipment("M1")))
        .expect("schedules");
    assert_eq!(on(&before, "A-1"), [("M1".to_string(), 0, 2 * HOUR)]);
    let slot = Resource::equipment("M1").with_unavailable(TimeSlot::new(HOUR, 3 * HOUR));
    for (after, machine) in [
        (request(&["M1"], slot), "M1"),
        (request(&["M3"], Resource::equipment("M1")), "M3"),
    ] {
        for strategy in LOCAL {
            let result = Rescheduler::new()
                .reschedule_request(&before, &event, Some(strategy), &after)
                .unwrap_or_else(|e| panic!("{machine} {strategy:?}: {e}"));
            assert_eq!(
                on(&result.schedule, "A-1"),
                [(machine.to_string(), 3 * HOUR, 5 * HOUR)]
            );
            assert_eq!(
                on(&result.schedule, "A-2"),
                [("M2".to_string(), 5 * HOUR, 7 * HOUR)]
            );
        }
    }
}

/// Whatever the event moves, a local strategy ends in a schedule the request
/// admits: random flexible jobs, a slot on a random machine.
#[test]
fn a_local_strategy_always_reaches_a_schedule() {
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n) as i64
    };
    let machines = ["M1", "M2", "M3"];
    for case in 0..60 {
        let jobs: Vec<Job> = (0..5)
            .map(|j| {
                let steps: Vec<(Vec<&str>, i64)> = (0..3)
                    .map(|_| {
                        let first = next(3) as usize;
                        let mut on = vec![machines[first]];
                        if next(2) == 0 {
                            on.push(machines[(first + 1) % 3]);
                        }
                        (on, 1 + next(4))
                    })
                    .collect();
                let steps: Vec<(&[&str], i64)> =
                    steps.iter().map(|(m, h)| (m.as_slice(), *h)).collect();
                chain(&format!("J{j}"), &steps)
            })
            .collect();
        let hit = next(3) as usize;
        let (from, hours) = (next(12) * HOUR, 1 + next(6));
        let request = |slot: Option<TimeSlot>| {
            let resources = machines
                .iter()
                .enumerate()
                .map(|(i, m)| match slot.clone() {
                    Some(slot) if i == hit => Resource::equipment(*m).with_unavailable(slot),
                    _ => Resource::equipment(*m),
                })
                .collect();
            ScheduleRequest::new(jobs.clone(), resources).with_start_time(0)
        };
        let before = SimpleScheduler::new()
            .schedule(&request(None))
            .expect("schedules");
        let after = request(Some(TimeSlot::new(from, from + hours * HOUR)));
        let (resource_id, start_ms, duration_ms) = (machines[hit].into(), from, hours * HOUR);
        let event = if case % 2 == 0 {
            ScheduleEvent::MachineBreakdown {
                resource_id,
                start_ms,
                duration_ms,
            }
        } else {
            ScheduleEvent::MaintenanceScheduled {
                resource_id,
                start_ms,
                duration_ms,
            }
        };
        for strategy in LOCAL {
            let result = Rescheduler::new()
                .reschedule_request(&before, &event, Some(strategy), &after)
                .unwrap_or_else(|e| panic!("case {case} {strategy:?}: {e}"));
            assert_eq!(result.schedule.assignments.len(), 15);
            assert!(result.schedule.violations.is_empty(), "case {case}");
        }
    }
}

#[test]
fn a_reschedule_keeps_the_requests_own_pins() {
    let pin = Assignment::new("C-1", "C", "M2", 10 * HOUR, 13 * HOUR);
    let pinned = |m1: Resource| request(m1).with_fixed_assignments(vec![pin.clone()]);
    let before = SimpleScheduler::new()
        .schedule(&pinned(Resource::equipment("M1")))
        .expect("schedules");
    let after = pinned(Resource::equipment("M1").with_unavailable(TimeSlot::new(HOUR, 6 * HOUR)));
    let event = ScheduleEvent::MachineBreakdown {
        resource_id: "M1".into(),
        start_ms: HOUR,
        duration_ms: 5 * HOUR,
    };
    for strategy in LOCAL.into_iter().chain([RescheduleStrategy::Full]) {
        let result = Rescheduler::new()
            .reschedule_request(&before, &event, Some(strategy), &after)
            .expect("reschedules");
        assert_eq!(
            on(&result.schedule, "C-1"),
            [("M2".to_string(), 10 * HOUR, 13 * HOUR)],
            "{strategy:?}"
        );
    }
}
