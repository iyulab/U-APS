//! A schedule that leaves no time for a changeover says so: when the work was
//! placed by an algorithm that does not read set-up matrices, and when it was
//! kept where a person or an earlier plan put it. Kept work is judged by the
//! time it has beyond its processing, so it need not state its set-up.

use uaps_engine::cp::CpSatConfig;
use uaps_engine::*;

const MINUTE: i64 = 60_000;

/// An hour's work of `product` on M1.
fn lot(product: &str) -> Job {
    Job::new(product).with_product(product).with_operation(
        Operation::new(format!("{product}-1"), product, 1)
            .with_time(0, 60 * MINUTE, 0)
            .with_equipment(vec!["M1".to_string()]),
    )
}

/// No set-up before the first product or between equals, half an hour from one
/// to another.
fn matrices() -> SetupMatrixCollection {
    let mut matrix = SetupMatrix::new("M1");
    for (from, to) in [
        ("A", "B"),
        ("B", "A"),
        ("A", "C"),
        ("C", "A"),
        ("B", "C"),
        ("C", "B"),
    ] {
        matrix = matrix.with_setup(from, to, 30 * MINUTE);
    }
    SetupMatrixCollection::new().with_matrix(matrix)
}

fn request(products: &[&str]) -> ScheduleRequest {
    ScheduleRequest::new(
        products.iter().map(|p| lot(p)).collect(),
        vec![Resource::equipment("M1")],
    )
    .with_setup_matrices(matrices())
    .with_start_time(0)
}

fn kept(product: &str, from: i64, to: i64) -> Assignment {
    Assignment::new(
        format!("{product}-1"),
        product,
        "M1",
        from * MINUTE,
        to * MINUTE,
    )
}

fn short_of_time(schedule: &Schedule) -> Vec<&str> {
    schedule
        .violations
        .iter()
        .filter(|v| v.constraint_type == ConstraintType::Duration)
        .map(|v| v.target_id.as_str())
        .collect()
}

fn with_pins(products: &[&str], pins: Vec<Assignment>) -> Schedule {
    SimpleScheduler::new()
        .schedule(&request(products).with_fixed_assignments(pins))
        .expect("kept work is not refused for a changeover")
}

#[test]
fn kept_work_with_no_time_for_its_changeover_is_reported_where_it_stands() {
    let schedule = with_pins(&["A", "B"], vec![kept("A", 0, 60), kept("B", 60, 120)]);
    assert_eq!(short_of_time(&schedule), ["B-1"]);
    let b = schedule.assignment_for_operation("B-1").expect("kept");
    assert_eq!((b.start_ms, b.end_ms), (60 * MINUTE, 120 * MINUTE));
}

#[test]
fn kept_work_with_time_for_its_changeover_is_not_reported_whether_or_not_it_states_one() {
    let unstated = kept("B", 60, 150);
    let mut stated = unstated.clone();
    stated.setup_ms = 30 * MINUTE;
    for b in [unstated, stated] {
        let schedule = with_pins(&["A", "B"], vec![kept("A", 0, 60), b]);
        assert!(schedule.violations.is_empty(), "{:?}", schedule.violations);
    }
}

#[test]
fn pauses_in_the_shift_are_no_time_for_a_changeover() {
    // B is kept over 90 minutes of which M1 is down for 30.
    let pins = vec![kept("A", 0, 60), kept("B", 60, 150)];
    let mut request = request(&["A", "B"]).with_fixed_assignments(pins);
    request.resources =
        vec![Resource::equipment("M1").with_unavailable(TimeSlot::new(80 * MINUTE, 110 * MINUTE))];
    let schedule = SimpleScheduler::new().schedule(&request).expect("kept");
    assert_eq!(short_of_time(&schedule), ["B-1"]);
}

#[test]
fn work_placed_ahead_of_kept_work_is_told_when_it_takes_its_changeover_away() {
    // C goes into the gap; B was kept with no time beyond its processing, and
    // follows C now.
    let schedule = with_pins(&["B", "C"], vec![kept("B", 300, 360)]);
    let c = schedule.assignment_for_operation("C-1").expect("placed");
    assert!(c.start_ms < 300 * MINUTE, "the gap is taken");
    assert_eq!(short_of_time(&schedule), ["B-1"]);
}

#[test]
fn kept_work_keeps_the_setup_it_states() {
    let plan = SimpleScheduler::new()
        .schedule(&request(&["A", "B"]))
        .expect("schedules");
    let setups = |s: &Schedule| {
        let mut rows: Vec<_> = s
            .assignments
            .iter()
            .map(|a| (a.operation_id.clone(), a.setup_ms))
            .collect();
        rows.sort();
        rows
    };
    assert!(plan.assignments.iter().any(|a| a.setup_ms == 30 * MINUTE));
    let again = with_pins(&["A", "B"], plan.assignments.clone());
    assert_eq!(setups(&again), setups(&plan));
    let in_tasks = |s: &Schedule| s.tasks.iter().map(|t| t.setup_ms).sum::<i64>();
    assert_eq!(in_tasks(&again), in_tasks(&plan));
    assert!(again.violations.is_empty());
}

#[test]
fn the_exact_solver_says_which_changeovers_it_left_out() {
    let request = request(&["A", "B"]);
    let mut engine =
        SchedulingEngine::cpsat(CpSatConfig::default()).with_setup_matrices(matrices());
    let schedule = engine
        .schedule(&request.jobs, &request.resources, 0)
        .expect("schedules")
        .schedule;
    assert_eq!(
        short_of_time(&schedule).len(),
        1,
        "{:?}",
        schedule.violations
    );
}

/// A breakdown moves A away from between its neighbours: what was kept behind
/// it would follow another product with no time to change over, so it is placed
/// again rather than left short.
#[test]
fn a_reschedule_places_again_what_lost_its_changeover() {
    // The third job makes A too: behind A it needs no changeover, behind B it
    // does.
    let mut tight = request(&["A", "B", "C"]);
    tight.jobs[2].product_name = Some("A".into());
    let plan = SimpleScheduler::new()
        .schedule(&tight.clone().with_fixed_assignments(vec![
            kept("B", 0, 60),
            kept("A", 60, 150),
            kept("C", 150, 210),
        ]))
        .expect("schedules");
    assert!(plan.violations.is_empty(), "{:?}", plan.violations);
    let mut after = tight;
    after.resources =
        vec![Resource::equipment("M1").with_unavailable(TimeSlot::new(60 * MINUTE, 150 * MINUTE))];
    let event = ScheduleEvent::MachineBreakdown {
        resource_id: "M1".into(),
        start_ms: 60 * MINUTE,
        duration_ms: 90 * MINUTE,
    };
    let result = Rescheduler::new()
        .reschedule_request(&plan, &event, Some(RescheduleStrategy::RightShift), &after)
        .expect("reschedules");
    assert_eq!(result.schedule.assignments.len(), 3);
    assert!(
        result.schedule.violations.is_empty(),
        "{:?}",
        result.schedule.violations
    );
}
