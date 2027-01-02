//! The dispatching scheduler on random requests that mix what the golden
//! scenarios test one at a time: alternative equipment at different
//! efficiencies, workers whole or at a load factor, set-up matrices,
//! priorities, due dates, release times, dispatching rules and rule
//! switching, materials, shift calendars and daily work windows, operations
//! without resources, target sites, outsourcing, lot splitting and overlap.
//! Each schedule is judged
//! by u-schedule's own feasibility check.

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use uaps_engine::*;

const HOUR: i64 = 3_600_000;
/// 2024-01-22 (Monday) 00:00 UTC.
const MONDAY: i64 = 1_705_881_600_000;

/// Which features a random request may use.
#[derive(Debug, Clone, Copy, Default)]
struct Features {
    alternatives: bool,
    efficiency: bool,
    workers: bool,
    setups: bool,
    priority: bool,
    due: bool,
    release: bool,
    rule: bool,
    calendar: bool,
    switching: bool,
    materials: bool,
    time_only: bool,
    daily: bool,
    sites: bool,
    outsourcing: bool,
    split: bool,
    overlap: bool,
    transit: bool,
}

impl Features {
    const ALL: Features = Features {
        split: true,
        overlap: true,
        transit: true,
        alternatives: true,
        efficiency: true,
        workers: true,
        setups: true,
        priority: true,
        due: true,
        release: true,
        rule: true,
        calendar: true,
        switching: true,
        materials: true,
        time_only: true,
        daily: true,
        sites: true,
        outsourcing: true,
    };
}

fn random_request(rng: &mut SmallRng, f: Features) -> ScheduleRequest {
    let n_equipment = rng.random_range(1..=4);
    let n_workers = if f.workers {
        rng.random_range(0..=3)
    } else {
        0
    };
    let products = ["P1", "P2", "P3"];
    let calendared = f.calendar && rng.random_bool(0.6);

    let mut resources: Vec<Resource> = (0..n_equipment)
        .map(|e| {
            let mut r = Resource::equipment(format!("E{e}"));
            if f.efficiency && rng.random_bool(0.4) {
                r = r.with_efficiency([0.5, 0.8, 1.25, 2.0][rng.random_range(0..4)]);
            }
            if calendared && rng.random_bool(0.6) {
                r = r.with_calendar("DAY");
            }
            if f.sites && rng.random_bool(0.8) {
                r = r.with_site(["S1", "S2"][rng.random_range(0..2)]);
            }
            r
        })
        .collect();
    resources.extend((0..n_workers).map(|w| Resource::worker(format!("W{w}"))));

    let jobs: Vec<Job> = (0..rng.random_range(1..=6))
        .map(|j| {
            let id = format!("J{j}");
            let mut job = Job::new(&id);
            if f.priority {
                job = job.with_priority(rng.random_range(0..4));
            }
            if rng.random_bool(0.5) {
                job = job.with_product(products[rng.random_range(0..products.len())]);
            }
            if f.due && rng.random_bool(0.4) {
                let due = MONDAY + rng.random_range(1..12) * HOUR;
                job = job.with_due_date(uaps_engine::Timestamp::from_millis(due));
            }
            if f.sites && rng.random_bool(0.4) {
                // S3 keeps no equipment.
                job = job.with_site(["S1", "S2", "S3"][rng.random_range(0..3)]);
            }
            if f.release && rng.random_bool(0.3) {
                job.earliest_start = Some(uaps_engine::Timestamp::from_millis(
                    MONDAY + rng.random_range(0..4) * HOUR,
                ));
            }
            for k in 0..rng.random_range(1..=3) {
                let mut candidates: Vec<String> =
                    (0..n_equipment).map(|e| format!("E{e}")).collect();
                let keep = if f.alternatives {
                    rng.random_range(1..=candidates.len())
                } else {
                    1
                };
                while candidates.len() > keep {
                    let i = rng.random_range(0..candidates.len());
                    candidates.remove(i);
                }
                let mut op = Operation::new(format!("{id}-{k}"), &id, k + 1).with_time(
                    rng.random_range(0..3) * 60_000,
                    rng.random_range(1..12) * 10 * 60_000,
                    0,
                );
                // A step that holds nothing (a cure, a wait).
                let time_only = f.time_only && rng.random_bool(0.25);
                if !time_only {
                    op = op.with_equipment(candidates);
                }
                if f.materials && rng.random_bool(0.4) {
                    let mut need = MaterialRequirement::new(
                        ["STEEL", "BOLT"][rng.random_range(0..2)],
                        f64::from(rng.random_range(1..6)),
                    );
                    if rng.random_bool(0.5) {
                        need = need.with_availability(uaps_engine::Timestamp::from_millis(
                            MONDAY + rng.random_range(0..6) * HOUR,
                        ));
                    }
                    op = op.with_material(need);
                }
                if f.outsourcing && rng.random_bool(0.2) {
                    // Sent to a provider: its own lead time, the provider's, or
                    // (no provider listed) the processing time.
                    let mut away = OutsourcingConfig::new(["P1", "P2"][rng.random_range(0..2)]);
                    if rng.random_bool(0.5) {
                        away = away.with_lead_time_ms(rng.random_range(1..48) * HOUR);
                    }
                    op = op.with_outsourcing(away);
                }
                if f.transit && rng.random_bool(0.3) {
                    op.transit_time_ms = rng.random_range(1..=9) * 20 * 60_000;
                }
                if f.daily && rng.random_bool(0.3) {
                    // Hours of the day it may run in — some past midnight —
                    // and whether its work may be split at their ends.
                    let window = match rng.random_range(0..3) {
                        0 => DailyWorkWindow::from_hm(9, 0, 15, 0),
                        1 => DailyWorkWindow::from_hm(6, 30, 11, 0),
                        _ => DailyWorkWindow::from_hm(22, 0, 6, 0),
                    };
                    op = op.with_daily_work_window(window);
                }
                if f.split && !time_only && rng.random_bool(0.3) {
                    // Lot splitting over its candidates, by its own settings
                    // or the default.
                    op.is_splittable = true;
                    if rng.random_bool(0.5) {
                        op.split_config = Some(SplitConfig {
                            min_split_size_ms: rng.random_range(0..3) * 10 * 60_000,
                            max_splits: rng.random_range(1..=3),
                            split_setup_overhead_ms: rng.random_range(0..3) * 5 * 60_000,
                        });
                    }
                }
                if f.overlap && rng.random_bool(0.3) {
                    // The next operation may start once this one is that far.
                    op.overlap_config = Some(OverlapConfig {
                        min_predecessor_completion: [0.0, 0.25, 0.5, 1.0][rng.random_range(0..4)],
                        transfer_batch_size: 1,
                    });
                }
                if !time_only && n_workers > 0 && rng.random_bool(0.5) {
                    op = if rng.random_bool(0.5) {
                        op.with_workers_load(1, [0.25, 0.5][rng.random_range(0..2)])
                    } else {
                        op.with_workers(1)
                    };
                }
                job = job.with_operation(op);
            }
            if f.split && rng.random_bool(0.15) {
                job = job.splittable();
            }
            job
        })
        .collect();

    let mut request = ScheduleRequest::new(jobs, resources).with_start_time(MONDAY);
    if f.setups && rng.random_bool(0.6) {
        let mut matrices = SetupMatrixCollection::new();
        for e in 0..n_equipment {
            if rng.random_bool(0.6) {
                matrices = matrices.with_matrix(
                    SetupMatrix::new(format!("E{e}"))
                        .with_default_setup(rng.random_range(0..3) * 60_000)
                        .with_setup("P1", "P2", 5 * 60_000)
                        .with_setup("P2", "P1", 7 * 60_000),
                );
            }
        }
        request = request.with_setup_matrices(matrices);
    }
    if f.rule && rng.random_bool(0.7) {
        use DispatchingRuleName as R;
        let rules = [
            R::Spt,
            R::Lpt,
            R::Edd,
            R::Mwkr,
            R::Lwkr,
            R::Fifo,
            R::Priority,
            R::Cr,
            R::Wspt,
            R::Atc,
            R::Mst,
            R::Sro,
            R::Winq,
            R::Lpul,
        ];
        request = request.with_dispatching_rule(rules[rng.random_range(0..rules.len())]);
    }
    if f.materials {
        let mut materials = MaterialManager::new();
        materials.add_material(Material::new("STEEL", "Steel").with_stock(10.0));
        materials.add_material(Material::new("BOLT", "Bolt").with_stock(2.0));
        request = request.with_material_manager(materials);
    }
    if f.switching && rng.random_bool(0.5) {
        use DispatchingRuleName as R;
        let condition = match rng.random_range(0..3) {
            0 => RuleSwitchCondition::TimeAfter {
                threshold_ms: MONDAY + rng.random_range(1..4) * HOUR,
            },
            1 => RuleSwitchCondition::DelayedJobsExceed {
                count: rng.random_range(1..3),
            },
            _ => RuleSwitchCondition::QueueLengthAbove {
                threshold: rng.random_range(2..5),
            },
        };
        let multi = MultiLayerDispatchingConfig::new(R::Spt)
            .with_switch_rule(RuleSwitchRule::new(condition, R::Edd).with_priority(1));
        request = request.with_dispatching_config(DispatchingConfig::multi_layer(multi));
    }
    if f.outsourcing && rng.random_bool(0.6) {
        let mut providers = OutsourcingManager::new();
        providers
            .add_provider(OutsourcingProvider::new("P1", "Plating").with_lead_time_ms(20 * HOUR));
        request = request.with_outsourcing_manager(providers);
    }
    if calendared {
        let weekdays = vec![
            DayOfWeek::Monday,
            DayOfWeek::Tuesday,
            DayOfWeek::Wednesday,
            DayOfWeek::Thursday,
            DayOfWeek::Friday,
        ];
        request = request.with_calendar(
            Calendar::new("DAY", "Day shift")
                .with_shift(Shift::new(
                    "day",
                    Time::new(8, 0),
                    Time::new(17, 0),
                    weekdays,
                ))
                .with_break(BreakTime::new(Time::new(12, 0), Time::new(13, 0))),
        );
    }
    request
}

/// The engine's schedule in u-schedule's terms, for its feasibility check:
/// an assignment per resource, an operation without resources (`NONE`) or
/// away at a provider (`OUTSOURCE:…`) as a time-only span.
fn as_u_schedule(s: &Schedule) -> u_schedule::models::Schedule {
    use u_schedule::models::{Assignment as USAssignment, TimeOnlySpan};
    let mut us = u_schedule::models::Schedule::new();
    for a in &s.assignments {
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
    us
}

/// The operations a schedule itself reports it could not fill or place
/// (`UnfilledRequirement`) — the previous scheduler reports none.
fn reported_unfilled(s: &Schedule) -> std::collections::BTreeSet<String> {
    s.violations
        .iter()
        .filter(|v| matches!(v.constraint_type, ConstraintType::UnfilledRequirement))
        .map(|v| v.target_id.clone())
        .collect()
}

/// Each operation with a transit time, the operation after it in its job, and
/// that time.
fn transits(request: &ScheduleRequest) -> Vec<(&str, &str, i64)> {
    let mut found = vec![];
    for job in &request.jobs {
        let mut ops: Vec<_> = job.operations.iter().collect();
        ops.sort_by_key(|o| o.sequence);
        for pair in ops.windows(2) {
            if pair[0].transit_time_ms > 0 {
                found.push((
                    pair[0].id.as_str(),
                    pair[1].id.as_str(),
                    pair[0].transit_time_ms,
                ));
            }
        }
    }
    found
}

/// Every random request is scheduled, and the schedule keeps it: no
/// resource beyond its capacity, every operation after the one before it and
/// in working time — judged by u-schedule's own check, as the engine's
/// schedule is read back — apart from the operations it reports it could
/// not fill or place.
#[test]
fn schedules_keep_random_requests() {
    use u_schedule::scheduler::{check_schedule, FeasibilityInput};

    let mut rng = SmallRng::seed_from_u64(7);
    let (mut split, mut moved) = (0, 0);
    for case in 0..200 {
        let request = random_request(&mut rng, Features::ALL);
        let schedule = SimpleScheduler::new()
            .schedule(&request)
            .unwrap_or_else(|e| panic!("case {case}: {e}"));
        split += usize::from(schedule.assignments.iter().any(|a| a.part.is_some()));
        let problem = uaps_engine::adapter::to_problem(&request)
            .problem
            .expect("adapted");
        let reported = reported_unfilled(&schedule);
        let broken: Vec<_> = check_schedule(
            &as_u_schedule(&schedule),
            &FeasibilityInput {
                tasks: problem.tasks(),
                resources: problem.resources(),
                constraints: &[],
            },
        )
        .into_iter()
        .filter(|v| v.violation_type != u_schedule::models::ViolationType::DeadlineMiss)
        .filter(|v| !reported.contains(&v.entity_id))
        .collect();
        assert!(broken.is_empty(), "case {case}: {broken:?}");
        // The transit times, read from the request itself.
        for (before, after, ms) in transits(&request) {
            if reported.contains(before) || reported.contains(after) {
                continue;
            }
            let placed = &schedule.assignments;
            let end = placed.iter().filter(|a| a.operation_id == before);
            let end = end.map(|a| a.end_ms).max().expect("placed");
            let start = placed.iter().filter(|a| a.operation_id == after);
            let start = start.map(|a| a.start_ms).min().expect("placed");
            assert!(
                start >= end + ms,
                "case {case}: {before} -> {after}: {end} + {ms} > {start}"
            );
            moved += 1;
        }
    }
    assert!(moved >= 50, "{moved} transit times checked");
    // Lot splitting is exercised, not merely allowed.
    assert!(split >= 10, "{split} of 200 schedules split an operation");
}

/// The order a schedule lists its decisions in gives the schedule back, for
/// every shape of request — split and overlapping operations, providers,
/// crews, set-ups, sites; and it gives the rest of it back around what has
/// started, kept as it is.
#[test]
fn the_decision_order_of_a_schedule_gives_it_back() {
    let rows = |s: &Schedule| {
        let mut rows: Vec<_> = s
            .assignments
            .iter()
            .map(|a| {
                (
                    a.operation_id.clone(),
                    a.resource_id.clone(),
                    a.start_ms,
                    a.end_ms,
                )
            })
            .collect();
        rows.sort();
        rows
    };
    let mut rng = SmallRng::seed_from_u64(11);
    let (mut kept, mut by_rule_alone) = (0, 0);
    for case in 0..200 {
        let request = random_request(&mut rng, Features::ALL);
        let plan = SimpleScheduler::new().schedule(&request).expect("placed");
        let mut follow = request.clone();
        follow.dispatching_config = None;
        by_rule_alone += usize::from(
            rows(&SimpleScheduler::new().schedule(&follow).expect("placed")) != rows(&plan),
        );
        follow.decision_order = Some(plan.decision_order.clone());
        let again = SimpleScheduler::new().schedule(&follow).expect("placed");
        assert_eq!(rows(&again), rows(&plan), "case {case}");
        assert_eq!(again.decision_order, plan.decision_order, "case {case}");

        // What had started by the middle of the plan is kept. A part of a split
        // operation and an operation without a resource cannot be.
        let from = request.start_time_ms;
        let now = from + (plan.makespan_ms - from) / 2;
        let started: Vec<_> = plan
            .assignments
            .iter()
            .filter(|a| a.start_ms < now)
            .cloned()
            .collect();
        let whole = started.iter().all(|a| {
            a.part.is_none() && a.resource_id != "NONE" && !a.resource_id.starts_with("OUTSOURCE:")
        });
        if started.is_empty() || !whole {
            continue;
        }
        follow.fixed_assignments = started;
        let rest = SimpleScheduler::new().schedule(&follow).expect("placed");
        assert_eq!(rows(&rest), rows(&plan), "case {case}: the rest");
        // Kept with the set-up it had, and every changeover has its time.
        let setups = |s: &Schedule| s.assignments.iter().map(|a| a.setup_ms).sum::<i64>();
        assert_eq!(setups(&rest), setups(&plan), "case {case}: set-ups");
        let short = |v: &&Violation| v.constraint_type == ConstraintType::Duration;
        assert!(!rest.violations.iter().any(|v| short(&v)), "case {case}");
        kept += 1;
    }
    assert!(kept >= 15, "{kept} of 200 plans carried on");
    // Without the order the schedule is another one often enough to tell.
    assert!(by_rule_alone >= 20, "{by_rule_alone} of 200 differ");
}

#[test]
fn an_order_and_a_rule_together_are_refused() {
    let request = ScheduleRequest::new(vec![], vec![])
        .with_dispatching_rule(uaps_engine::DispatchingRuleName::Edd)
        .with_decision_order(vec![]);
    let refused = SimpleScheduler::new()
        .schedule(&request)
        .expect_err("refused");
    assert!(refused.to_string().contains("decision_order"), "{refused}");
}

/// A job is reported late when the last of its work ends late, in whichever
/// part of a split operation that is, and by as much.
#[test]
fn a_job_is_late_when_its_last_part_is() {
    const MINUTE: i64 = 60_000;
    let on = |id: &str, equipment: &[&str], minutes: i64| {
        Operation::new(format!("{id}-0"), id, 1)
            .with_time(0, minutes * MINUTE, 0)
            .with_equipment(equipment.iter().map(|e| e.to_string()).collect())
    };
    // Two halves of half an hour, no smaller: E0 is free at once, E1 ten
    // minutes later, so the halves end at 30 and 40.
    let mut split = on("SPLIT", &["E0", "E1"], 60);
    split.is_splittable = true;
    split.split_config = Some(SplitConfig {
        min_split_size_ms: 30 * MINUTE,
        max_splits: 2,
        split_setup_overhead_ms: 0,
    });
    let late_by = |due: i64| {
        let jobs = vec![
            Job::new("FIRST")
                .with_priority(10)
                .with_operation(on("FIRST", &["E1"], 10)),
            Job::new("SPLIT")
                .with_due_date(Timestamp::from_millis(MONDAY + due * MINUTE))
                .with_operation(split.clone()),
        ];
        let mut request =
            ScheduleRequest::new(jobs, ["E0", "E1"].map(Resource::equipment).to_vec());
        request.start_time_ms = MONDAY;
        let plan = SimpleScheduler::new().schedule(&request).expect("placed");
        let mut ends: Vec<i64> = plan
            .assignments
            .iter()
            .filter(|a| a.job_id == "SPLIT")
            .map(|a| (a.end_ms - MONDAY) / MINUTE)
            .collect();
        ends.sort_unstable();
        assert_eq!(ends, [30, 40]);
        plan.violations
            .iter()
            .filter(|v| matches!(v.constraint_type, ConstraintType::DueDate))
            .count()
    };
    assert_eq!(late_by(40), 0);
    assert_eq!(late_by(35), 1);
}

/// The other algorithms (`SchedulingEngine` with `algorithm` set) on random
/// requests using only what every one of them reads — alternatives,
/// efficiencies, workers, set-ups, priorities, due dates, release times —
/// judged by the same check: how many schedules break the request, and how.
#[test]
#[ignore = "measurement: run with --ignored --nocapture"]
fn algorithms_on_random_requests() {
    use u_schedule::scheduler::{check_schedule, FeasibilityInput};

    let features = Features {
        alternatives: true,
        efficiency: true,
        workers: true,
        setups: true,
        priority: true,
        due: true,
        release: true,
        split: std::env::var("UAPS_MEASURE_SPLIT").is_ok(),
        overlap: std::env::var("UAPS_MEASURE_SPLIT").is_ok(),
        ..Features::default()
    };
    let algorithms = [
        SchedulingAlgorithm::Simple,
        SchedulingAlgorithm::GeneticAlgorithm,
        SchedulingAlgorithm::Production,
        SchedulingAlgorithm::Dynamic,
        SchedulingAlgorithm::CpSat,
        SchedulingAlgorithm::Hybrid,
    ];
    // UAPS_MEASURE_ALGORITHMS=CpSat,Hybrid picks the algorithms — CP-SAT and
    // Hybrid run only when named (each request takes CP-SAT's time limit).
    let only = std::env::var("UAPS_MEASURE_ALGORITHMS").ok();
    let cases: usize = std::env::var("UAPS_MEASURE_CASES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(100);
    for algorithm in algorithms {
        let named = |names: &String| names.split(',').any(|n| n == format!("{algorithm:?}"));
        let slow = matches!(
            algorithm,
            SchedulingAlgorithm::CpSat | SchedulingAlgorithm::Hybrid
        );
        if only.as_ref().map_or(slow, |names| !named(names)) {
            continue;
        }
        let mut rng = SmallRng::seed_from_u64(20261018);
        let started = std::time::Instant::now();
        let (mut broken, mut silent, mut failed, mut makespan) = (0, 0, 0, 0i64);
        let mut kinds: std::collections::BTreeMap<String, usize> = Default::default();
        for _ in 0..cases {
            let request = random_request(&mut rng, features);
            let config = EngineConfig {
                algorithm,
                ga_params: Some(GaParams {
                    population_size: 20,
                    max_generations: 20,
                    ..GaParams::default()
                }),
                setup_matrices: request.setup_matrices.clone(),
                validate_input: false,
                ..EngineConfig::default()
            };
            let mut engine = SchedulingEngine::new(config);
            let Ok(result) =
                engine.schedule(&request.jobs, &request.resources, request.start_time_ms)
            else {
                failed += 1;
                continue;
            };
            let schedule = result.schedule;
            let end = schedule.assignments.iter().map(|a| a.end_ms).max();
            makespan += end.map_or(0, |e| e - request.start_time_ms);
            let problem = uaps_engine::adapter::to_problem(&request)
                .problem
                .expect("adapted");
            // What the schedule says about itself, apart from lateness.
            let said: std::collections::BTreeSet<&str> = schedule
                .violations
                .iter()
                .filter(|v| !matches!(v.constraint_type, ConstraintType::DueDate))
                .map(|v| v.target_id.as_str())
                .collect();
            let violations: Vec<_> = check_schedule(
                &as_u_schedule(&schedule),
                &FeasibilityInput {
                    tasks: problem.tasks(),
                    resources: problem.resources(),
                    constraints: &[],
                },
            )
            .into_iter()
            .filter(|v| v.violation_type != u_schedule::models::ViolationType::DeadlineMiss)
            .collect();
            for v in &violations {
                *kinds.entry(format!("{:?}", v.violation_type)).or_default() += 1;
            }
            broken += usize::from(!violations.is_empty());
            silent += usize::from(
                violations
                    .iter()
                    .any(|v| !said.contains(v.entity_id.as_str())),
            );
        }
        eprintln!(
            "{algorithm:>16?}: broken {broken:>3}/{cases} (unreported {silent}) · failed {failed} · mean makespan {:.1} h · {:.1} s · {kinds:?}",
            makespan as f64 / 3.6e6 / cases as f64,
            started.elapsed().as_secs_f64()
        );
    }
}
