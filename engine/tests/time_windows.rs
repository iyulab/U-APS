//! An operation's time window as the default scheduler reads it: the earliest
//! start holds the operation (the first one holds its job), and a window that
//! also carries a latest start or an end bound says those are not applied.

use uaps_engine::*;

const MINUTE: i64 = 60_000;

fn op(id: &str, sequence: i32, minutes: i64) -> Operation {
    Operation::new(id, "J1", sequence)
        .with_time(0, minutes * MINUTE, 0)
        .with_equipment(vec!["E1".to_string()])
}

fn start_of(schedule: &Schedule, op: &str) -> i64 {
    schedule
        .assignments
        .iter()
        .find(|a| a.operation_id == op)
        .unwrap_or_else(|| panic!("{op} is assigned"))
        .start_ms
}

fn unfilled(schedule: &Schedule) -> Vec<&str> {
    schedule
        .violations
        .iter()
        .filter(|v| matches!(v.constraint_type, ConstraintType::UnfilledRequirement))
        .map(|v| v.target_id.as_str())
        .collect()
}

#[test]
fn an_earliest_start_holds_the_first_and_a_later_operation() {
    let job = Job::new("J1")
        .with_operation(op("O1", 1, 10).with_earliest_start(30 * MINUTE))
        .with_operation(op("O2", 2, 10).with_earliest_start(90 * MINUTE));
    let schedule = SimpleScheduler::new()
        .schedule(&ScheduleRequest::new(
            vec![job],
            vec![Resource::equipment("E1")],
        ))
        .expect("schedules");
    assert_eq!(start_of(&schedule, "O1"), 30 * MINUTE);
    assert_eq!(start_of(&schedule, "O2"), 90 * MINUTE);
    assert!(unfilled(&schedule).is_empty(), "{:?}", schedule.violations);
}

#[test]
fn a_latest_bound_is_reported_as_not_applied() {
    let job = Job::new("J1").with_operation(
        op("O1", 1, 10).with_time_window(OperationTimeWindow::bounded(0, 5 * MINUTE)),
    );
    let schedule = SimpleScheduler::new()
        .schedule(&ScheduleRequest::new(
            vec![job],
            vec![Resource::equipment("E1")],
        ))
        .expect("schedules");
    assert_eq!(unfilled(&schedule), ["O1"]);
}

#[test]
fn every_algorithm_keeps_the_transit_time_to_the_next_operation() {
    let moved = |id, sequence| {
        let mut o = op(id, sequence, 10);
        o.transit_time_ms = 5 * MINUTE;
        o
    };
    for algorithm in [
        SchedulingAlgorithm::Simple,
        SchedulingAlgorithm::GeneticAlgorithm,
        SchedulingAlgorithm::Production,
        SchedulingAlgorithm::Dynamic,
        SchedulingAlgorithm::CpSat,
        SchedulingAlgorithm::Auto,
        SchedulingAlgorithm::Hybrid,
    ] {
        // The last operation has nowhere to be moved to.
        let job = Job::new("J1")
            .with_operation(moved("O1", 1))
            .with_operation(moved("O2", 2));
        let mut engine = SchedulingEngine::new(EngineConfig {
            algorithm,
            ..EngineConfig::default()
        });
        let schedule = engine
            .schedule(&[job], &[Resource::equipment("E1")], 0)
            .expect("schedules")
            .schedule;
        assert_eq!(start_of(&schedule, "O2"), 15 * MINUTE, "{algorithm:?}");
        assert_eq!(schedule.makespan_ms, 25 * MINUTE, "{algorithm:?}");
        assert!(schedule.violations.is_empty(), "{algorithm:?}");
    }
}

#[test]
fn a_transit_time_to_an_overlapping_operation_is_reported_as_not_applied() {
    let mut first = op("O1", 1, 10);
    first.transit_time_ms = 5 * MINUTE;
    first.overlap_config = Some(OverlapConfig {
        min_predecessor_completion: 0.5,
        ..OverlapConfig::default()
    });
    let mut second = op("O2", 2, 10);
    second.required_resources.clear();
    let job = Job::new("J1").with_operation(first).with_operation(second);
    let schedule = SimpleScheduler::new()
        .schedule(&ScheduleRequest::new(
            vec![job],
            vec![Resource::equipment("E1")],
        ))
        .expect("schedules");
    assert_eq!(start_of(&schedule, "O2"), 5 * MINUTE);
    assert_eq!(unfilled(&schedule), ["O1"]);
}

#[test]
fn every_algorithm_starts_the_plan_when_it_is_asked_to() {
    for algorithm in [
        SchedulingAlgorithm::Simple,
        SchedulingAlgorithm::GeneticAlgorithm,
        SchedulingAlgorithm::Production,
        SchedulingAlgorithm::Dynamic,
        SchedulingAlgorithm::CpSat,
        SchedulingAlgorithm::Auto,
        SchedulingAlgorithm::Hybrid,
    ] {
        for start in [0, 1_767_600_000_000] {
            let mut job = Job::new("J1").with_operation(op("O1", 1, 10));
            // Released before the plan starts: the start still holds it.
            job.earliest_start = Some(uaps_engine::Timestamp::from_millis(start / 2));
            let job = job.with_operation(op("O2", 2, 10));
            let mut engine = SchedulingEngine::new(EngineConfig {
                algorithm,
                ..EngineConfig::default()
            });
            let result = engine
                .schedule(&[job], &[Resource::equipment("E1")], start)
                .expect("schedules");
            assert_eq!(start_of(&result.schedule, "O1"), start, "{algorithm:?}");
            assert_eq!(
                result.schedule.makespan_ms,
                start + 20 * MINUTE,
                "{algorithm:?}"
            );
            assert!(result.schedule.violations.is_empty(), "{algorithm:?}");
            assert_eq!(result.kpi.average_utilization, 1.0, "{algorithm:?}");
        }
    }
}
