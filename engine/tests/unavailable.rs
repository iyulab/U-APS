//! A resource's unavailable slots and an operation that cannot pause: the
//! scheduler keeps every operation's work out of the slots, and runs an
//! uninterruptible one whole before or after them.

use uaps_engine::*;

const HOUR: i64 = 3_600_000;

/// An oven down for maintenance 08:00–16:00; lot A (6 h, from 06:00) and
/// lot B (8 h, from 12:00).
fn oven_request(a: Operation, b: Operation) -> ScheduleRequest {
    let lot = |id: &str, op: Operation| Job::new(id).with_operation(op);
    ScheduleRequest::new(
        vec![lot("A", a), lot("B", b)],
        vec![Resource::equipment("OVEN").with_unavailable(TimeSlot::new(8 * HOUR, 16 * HOUR))],
    )
    .with_start_time(0)
}

fn lot_op(job: &str, from: i64, hours: i64) -> Operation {
    Operation::new(format!("{job}-1"), job, 1)
        .with_time(0, hours * HOUR, 0)
        .with_equipment(vec!["OVEN".to_string()])
        .with_earliest_start(from * HOUR)
}

fn worked_spans(schedule: &Schedule, op: &str) -> Vec<(i64, i64)> {
    let mut spans: Vec<(i64, i64)> = schedule
        .tasks
        .iter()
        .filter(|t| t.operation_id == op)
        .map(|t| (t.plan_begin_ms, t.plan_end_ms))
        .collect();
    spans.sort_unstable();
    spans
}

#[test]
fn no_work_falls_in_a_resources_unavailable_slot() {
    let request = oven_request(lot_op("A", 6, 6), lot_op("B", 12, 8));
    let schedule = SimpleScheduler::new()
        .schedule(&request)
        .expect("schedules");
    for op in ["A-1", "B-1"] {
        let spans = worked_spans(&schedule, op);
        assert!(!spans.is_empty(), "{op} is scheduled");
        for (begin, end) in spans {
            assert!(
                end <= 8 * HOUR || begin >= 16 * HOUR,
                "{op} works {begin}..{end}, inside the maintenance"
            );
        }
    }
    // A pauses at the maintenance: 06–08 and then 16–20.
    assert_eq!(
        worked_spans(&schedule, "A-1"),
        [(6 * HOUR, 8 * HOUR), (16 * HOUR, 20 * HOUR)]
    );
}

#[test]
fn an_uninterruptible_operation_runs_whole_after_the_slot() {
    let request = oven_request(lot_op("A", 6, 6).uninterruptible(), lot_op("B", 12, 8));
    let schedule = SimpleScheduler::new()
        .schedule(&request)
        .expect("schedules");
    let a = worked_spans(&schedule, "A-1");
    // 06–08 is two hours, too short for six: A runs whole from 16:00.
    assert_eq!(a.len(), 1, "one stretch, got {a:?}");
    let (begin, end) = a[0];
    assert!(
        begin >= 16 * HOUR,
        "A starts after the maintenance, at {begin}"
    );
    assert_eq!(end - begin, 6 * HOUR);
}

#[test]
fn interruptible_is_the_default_and_round_trips() {
    let op = Operation::new("O", "J", 1);
    assert!(op.interruptible);
    let json = serde_json::to_value(&op).expect("serializes");
    let back: Operation = serde_json::from_value(json.clone()).expect("reads back");
    assert!(back.interruptible);
    // An older request without the field reads as interruptible.
    let mut older = json;
    older
        .as_object_mut()
        .expect("an object")
        .remove("interruptible");
    let read: Operation = serde_json::from_value(older).expect("reads");
    assert!(read.interruptible);
}

#[test]
fn an_uninterruptible_operation_waits_for_the_first_stretch_long_enough() {
    // 10 h of work; for 40 days the oven is free only 08:00–14:00 (6 h), so
    // the first stretch that holds it whole is the one after the slots end.
    let mut oven = Resource::equipment("OVEN");
    for day in 0..40 {
        let d = day * 24 * HOUR;
        oven = oven
            .with_unavailable(TimeSlot::new(d, d + 8 * HOUR))
            .with_unavailable(TimeSlot::new(d + 14 * HOUR, d + 24 * HOUR));
    }
    let request = ScheduleRequest::new(
        vec![Job::new("A").with_operation(lot_op("A", 0, 10).uninterruptible())],
        vec![oven],
    )
    .with_start_time(0);
    let schedule = SimpleScheduler::new()
        .schedule(&request)
        .expect("schedules");
    assert_eq!(
        worked_spans(&schedule, "A-1"),
        [(40 * 24 * HOUR, 40 * 24 * HOUR + 10 * HOUR)],
        "one stretch, at the first gap long enough"
    );

    // Interruptible, the same work is done in the 6 h stretches of days 0 and 1.
    let mut oven = Resource::equipment("OVEN");
    for day in 0..40 {
        let d = day * 24 * HOUR;
        oven = oven
            .with_unavailable(TimeSlot::new(d, d + 8 * HOUR))
            .with_unavailable(TimeSlot::new(d + 14 * HOUR, d + 24 * HOUR));
    }
    let request = ScheduleRequest::new(
        vec![Job::new("A").with_operation(lot_op("A", 0, 10))],
        vec![oven],
    )
    .with_start_time(0);
    let schedule = SimpleScheduler::new()
        .schedule(&request)
        .expect("schedules");
    assert_eq!(
        worked_spans(&schedule, "A-1"),
        [(8 * HOUR, 14 * HOUR), (32 * HOUR, 36 * HOUR)]
    );
}

/// A slot without an end: what fits before it runs, what only that machine can
/// run is reported, and the rest goes elsewhere.
#[test]
fn a_slot_without_an_end_takes_the_machine_away_for_good() {
    let hour = 3_600_000;
    let calendar = || Calendar::default_day().with_utc_offsets(UtcOffsets::utc());
    for with_calendar in [false, true] {
        for interruptible in [false, true] {
            let lot = |id: &str, hours: i64, machines: &[&str]| {
                let mut op = Operation::new(format!("{id}-1"), id, 1)
                    .with_time(0, hours * hour, 0)
                    .with_equipment(machines.iter().map(|m| m.to_string()).collect());
                op.interruptible = interruptible;
                Job::new(id).with_operation(op)
            };
            // 1970-01-05, a Monday, 08:00.
            let start = (4 * 24 + 8) * hour;
            let mut m1 = Resource::equipment("M1")
                .with_unavailable(TimeSlot::new(start + 2 * hour, i64::MAX));
            if with_calendar {
                m1.calendar_id = Some(calendar().id);
            }
            let request = ScheduleRequest::new(
                vec![
                    lot("SHORT", 2, &["M1"]),
                    lot("LONG", 3, &["M1"]),
                    lot("EITHER", 3, &["M1", "M2"]),
                ],
                vec![m1, Resource::equipment("M2")],
            )
            .with_calendar(calendar())
            .with_start_time(start);
            let schedule = SimpleScheduler::new()
                .schedule(&request)
                .expect("schedules");
            let on = |op: &str| {
                schedule
                    .assignments
                    .iter()
                    .find(|a| a.operation_id == op)
                    .map(|a| (a.resource_id.as_str(), a.start_ms - start))
            };
            assert_eq!(on("SHORT-1"), Some(("M1", 0)));
            assert_eq!(on("LONG-1"), None);
            assert_eq!(on("EITHER-1"), Some(("M2", 0)));
            assert!(schedule.violations.iter().any(|v| v.target_id == "LONG-1"));
        }
    }
}

/// A daily window that never meets the working hours: nowhere to run, said so.
#[test]
fn a_daily_window_outside_the_shifts_is_reported() {
    let mut op = Operation::new("O1", "J1", 1)
        .with_time(0, 3_600_000, 0)
        .with_daily_work_window(DailyWorkWindow::from_hm(1, 0, 3, 0));
    op.interruptible = false;
    let request = ScheduleRequest::new(vec![Job::new("J1").with_operation(op)], vec![])
        .with_calendar(Calendar::default_day());
    let schedule = SimpleScheduler::new()
        .schedule(&request)
        .expect("schedules");
    assert!(
        schedule.assignments.is_empty(),
        "{:?}",
        schedule.assignments
    );
    assert!(schedule.violations.iter().any(|v| v.target_id == "O1"));
}

/// Slots further ahead than a calendar is laid out (366 days): the request used to be refused as if each started after
/// its own end. The slots before that still hold, with shifts of its own or without.
#[test]
fn a_slot_more_than_a_year_ahead_does_not_refuse_the_request() {
    let year = 366 * 24 * HOUR;
    for calendar in [None, Some(Calendar::default_day())] {
        let mut oven = Resource::equipment("OVEN")
            .with_unavailable(TimeSlot::new(8 * HOUR, 16 * HOUR))
            .with_unavailable(TimeSlot::new(year, year + HOUR))
            .with_unavailable(TimeSlot::new(year + 24 * HOUR, year + 32 * HOUR));
        let mut request = oven_request(lot_op("A", 6, 6), lot_op("B", 12, 8));
        if let Some(calendar) = calendar {
            oven.calendar_id = Some(calendar.id.clone());
            request = request.with_calendar(calendar);
        }
        request.resources = vec![oven];
        let schedule = SimpleScheduler::new()
            .schedule(&request)
            .expect("schedules");
        for op in ["A-1", "B-1"] {
            let spans = worked_spans(&schedule, op);
            assert!(!spans.is_empty(), "{op} is scheduled");
            assert!(spans
                .iter()
                .all(|&(begin, end)| end <= 8 * HOUR || begin >= 16 * HOUR));
        }
    }
}
