//! Scale scenarios: synthetic shop floors of 20–500 jobs scheduled through
//! the public engine, each with a wall-clock budget.
//!
//! The two default-scale scenarios that finish in seconds run with the suite.
//! The rest spend a search budget or minutes of wall clock, so they run only
//! when asked, alone and in release:
//!
//! ```text
//! cargo test --release --test scale -- --ignored --test-threads=1
//! ```
//!
//! Under a parallel suite a budget measures the load of the other tests.

use std::time::Instant;

use rand::rngs::SmallRng;
use rand::{RngExt, SeedableRng};
use uaps_engine::*;

/// `job_count` jobs of `ops_per_job` operations over `resource_count`
/// machines; each operation may run on about half of the machines, and the
/// machines differ in efficiency.
fn scenario(
    job_count: usize,
    ops_per_job: usize,
    resource_count: usize,
) -> (Vec<Job>, Vec<Resource>) {
    let jobs = (0..job_count)
        .map(|j| {
            let job_id = format!("J{j:04}");
            (0..ops_per_job).fold(
                Job::new(&job_id)
                    .with_product(format!("PRODUCT-{}", j % 10))
                    .with_priority((j % 5) as i32 + 1),
                |job, o| {
                    let process_time = 5_000 + (j * 100 + o * 50) as i64 % 30_000;
                    let machines: Vec<String> = (0..resource_count)
                        .filter(|r| (j + o + r) % 3 != 0)
                        .take(resource_count / 2 + 1)
                        .map(|r| format!("M{r:02}"))
                        .collect();
                    job.with_operation(
                        Operation::new(format!("{job_id}-O{}", o + 1), &job_id, (o + 1) as i32)
                            .with_time(0, process_time, 0)
                            .with_equipment(machines),
                    )
                },
            )
        })
        .collect();
    let resources = (0..resource_count)
        .map(|r| {
            Resource::equipment(format!("M{r:02}")).with_efficiency(0.8 + (r as f64 * 0.02) % 0.2)
        })
        .collect();
    (jobs, resources)
}

fn ga(population_size: usize, max_generations: usize, time_limit_ms: Option<i64>) -> GaParams {
    GaParams {
        population_size,
        max_generations,
        time_limit_ms,
        ..Default::default()
    }
}

/// Schedules the scenario and returns the wall-clock milliseconds it took,
/// after checking that every job came back scheduled.
fn run(
    mut engine: SchedulingEngine,
    (job_count, ops_per_job, resource_count): (usize, usize, usize),
) -> u128 {
    let (jobs, resources) = scenario(job_count, ops_per_job, resource_count);
    let start = Instant::now();
    let result = engine
        .schedule(&jobs, &resources, 0)
        .expect("a generated scenario is a valid request");
    let elapsed = start.elapsed().as_millis();
    assert!(result.schedule.makespan_ms > 0);
    println!(
        "{job_count}J/{}O/{resource_count}R: {elapsed} ms, makespan {} ms",
        job_count * ops_per_job,
        result.schedule.makespan_ms
    );
    elapsed
}

fn within(budget_ms: u128, engine: SchedulingEngine, shape: (usize, usize, usize)) {
    let elapsed = run(engine, shape);
    assert!(
        elapsed < budget_ms,
        "{shape:?} took {elapsed} ms, budget {budget_ms} ms"
    );
}

#[test]
fn scenario_has_the_requested_shape() {
    let (jobs, resources) = scenario(10, 3, 5);
    assert_eq!(jobs.len(), 10);
    assert_eq!(resources.len(), 5);
    assert_eq!(jobs.iter().map(|j| j.operations.len()).sum::<usize>(), 30);
}

#[test]
fn production_schedules_100_jobs() {
    run(
        SchedulingEngine::production(ProductionConfig::default()),
        (100, 3, 10),
    );
}

#[test]
fn simple_schedules_500_jobs() {
    run(SchedulingEngine::simple(), (500, 2, 20));
}

#[test]
#[ignore = "wall-clock budget: run alone with --release --ignored"]
fn simple_500_jobs_within_10_s() {
    within(10_000, SchedulingEngine::simple(), (500, 2, 20));
}

#[test]
#[ignore = "wall-clock budget: run alone with --release --ignored"]
fn production_within_budget() {
    for (shape, budget_ms) in [
        ((100, 3, 10), 90_000),
        ((200, 3, 15), 180_000),
        ((300, 3, 20), 300_000),
        ((500, 3, 25), 600_000),
    ] {
        within(
            budget_ms,
            SchedulingEngine::production(ProductionConfig::default()),
            shape,
        );
    }
}

#[test]
#[ignore = "wall-clock budget: run alone with --release --ignored"]
fn genetic_within_budget() {
    within(
        90_000,
        SchedulingEngine::genetic(GaParams {
            elite_ratio: 0.1,
            convergence_generations: 20,
            ..ga(50, 100, None)
        }),
        (50, 3, 8),
    );
    within(
        120_000,
        SchedulingEngine::genetic(ga(50, 100, Some(120_000))),
        (100, 3, 10),
    );
    within(
        300_000,
        SchedulingEngine::genetic(ga(50, 50, Some(300_000))),
        (200, 3, 15),
    );
}

#[test]
#[ignore = "wall-clock budget: run alone with --release --ignored"]
fn cp_and_auto_within_budget() {
    within(
        120_000,
        SchedulingEngine::cpsat(CpSatConfig::default()),
        (20, 2, 5),
    );
    within(90_000, SchedulingEngine::auto(), (100, 3, 10));
}

/// `jobs` jobs of 5 to 8 steps with due dates on 8 machines, day and evening
/// shifts on weekdays.
fn shifts(seed: u64, jobs: usize) -> ScheduleRequest {
    const HOUR: i64 = 3_600_000;
    /// 2024-01-22 (Monday) 00:00 UTC.
    const MONDAY: i64 = 1_705_881_600_000;
    let mut rng = SmallRng::seed_from_u64(seed);
    let made = (0..jobs)
        .map(|j| {
            let id = format!("J{j}");
            let steps = rng.random_range(5..=8);
            let slack = rng.random_range(4..=12) * steps + jobs as i64 * rng.random_range(0..=3);
            (0..steps).fold(
                Job::new(&id).with_due_date(Timestamp::from_millis(MONDAY + slack * HOUR)),
                |job, k| {
                    let machines = (0..rng.random_range(1..=2))
                        .map(|_| format!("M{}", rng.random_range(0..8)))
                        .collect();
                    job.with_operation(
                        Operation::new(format!("{id}-{k}"), &id, k as i32 + 1)
                            .with_time(0, rng.random_range(20..240) * 60_000, 0)
                            .with_equipment(machines),
                    )
                },
            )
        })
        .collect();
    let calendar = |id: &str, hours: &[(u32, u32)]| {
        let weekdays = || {
            use DayOfWeek::*;
            vec![Monday, Tuesday, Wednesday, Thursday, Friday]
        };
        hours.iter().fold(Calendar::new(id, id), |c, &(from, to)| {
            let (from, to) = (Time::new(from as _, 0), Time::new(to as _, 0));
            c.with_shift(Shift::new("shift", from, to, weekdays()))
        })
    };
    let resources = (0..8)
        .map(|m| {
            let hours = if m % 3 == 0 { "LONG" } else { "DAY" };
            Resource::equipment(format!("M{m}")).with_calendar(hours)
        })
        .collect();
    let mut request = ScheduleRequest::new(made, resources)
        .with_calendar(calendar("DAY", &[(8, 17)]))
        .with_calendar(calendar("LONG", &[(8, 17), (17, 23)]))
        .with_dispatching_rule(DispatchingRuleName::Edd);
    request.start_time_ms = MONDAY;
    request
}

/// What the generations without a better schedule before a search stops are
/// worth, the default time limit cut to 10 s.
#[test]
#[ignore = "measurement: run alone with --release --ignored --nocapture"]
fn when_to_stop() {
    const LIMITS: [usize; 4] = [30, 60, 100, 0];
    let next = std::sync::atomic::AtomicUsize::new(0);
    let rows = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|threads| {
        for _ in 0..4 {
            threads.spawn(|| loop {
                let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if k >= 12 {
                    break;
                }
                let jobs = [10, 20, 40][k % 3];
                let request = shifts(200 + k as u64, jobs);
                let of = |convergence_generations: usize| {
                    let params = GaParams {
                        convergence_generations,
                        ..ga(100, 500, Some(10_000))
                    };
                    let (mut cost, mut generations, start) = (0.0, 0, Instant::now());
                    for _ in 0..3 {
                        let found = SimpleScheduler::new()
                            .search(&request, &params, DEFAULT_TARDINESS_WEIGHT)
                            .expect("a valid request");
                        cost += found.report.cost / 3.0;
                        generations += found.report.generations / 3;
                    }
                    (cost, generations, start.elapsed().as_secs_f64() / 3.0)
                };
                let found = LIMITS.map(of);
                println!("#{k} jobs={jobs} {found:?}");
                rows.lock().expect("no panic").push(found);
            });
        }
    });
    let rows = rows.into_inner().expect("no panic");
    for (n, limit) in LIMITS.iter().enumerate() {
        let ratios: Vec<f64> = rows.iter().map(|r| r[n].0 / r[0].0).collect();
        println!(
            "limit {limit}: mean ratio {:.4}, worse by over 1 %: {}, {:.1} s",
            ratios.iter().sum::<f64>() / ratios.len() as f64,
            ratios.iter().filter(|&&r| r > 1.01).count(),
            rows.iter().map(|r| r[n].2).sum::<f64>() / rows.len() as f64
        );
    }
}
