//! Parameters of the random-key genetic search over dispatching orders
//! ([`SimpleScheduler::search`](super::SimpleScheduler::search)).

/// Genetic search parameters for manufacturing scheduling.
///
/// A domain-specific parameter set that maps to the manufacturing scheduler's
/// needs, with fields like `time_limit_ms` that are specific to production
/// scheduling constraints.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct GaParams {
    /// Population size.
    pub population_size: usize,
    /// Maximum generations.
    pub max_generations: usize,
    /// Elite ratio (0.0 ~ 1.0).
    pub elite_ratio: f64,
    /// Convergence check: stagnant generation count.
    pub convergence_generations: usize,
    /// Time limit in milliseconds (None = no limit).
    pub time_limit_ms: Option<i64>,
    /// Places a generation's schedules on several threads: as many as the
    /// machine has cores, or `RAYON_NUM_THREADS`. Off, a search keeps to one,
    /// as a host that schedules several requests at once wants.
    #[serde(default)]
    pub parallel: bool,
}

/// The weight of total tardiness against makespan a search has when the request
/// names none: makespan plus a tenth of the total tardiness.
pub const DEFAULT_TARDINESS_WEIGHT: f64 = 0.1 / 1.1;

/// How a genetic search went, and what it was worth over the dispatching rule.
///
/// Costs are in milliseconds, `(1 - w)` x the time from the plan's start to its
/// last end + `w` x the total tardiness of the jobs, `w` the
/// [`tardiness_weight`](Self::tardiness_weight).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SearchReport {
    /// Generations the search ran.
    pub generations: usize,
    /// Why it stopped.
    pub stop_reason: u_metaheur::StopReason,
    /// The weight of total tardiness against makespan it minimized, 0 to 1.
    pub tardiness_weight: f64,
    /// The cost of the schedule it returned — never above
    /// [`dispatching_cost`](Self::dispatching_cost).
    pub cost: f64,
    /// The cost of the schedule the request's dispatching rule gives on its own.
    pub dispatching_cost: f64,
}

/// A schedule a search found, and how the search went.
#[derive(Debug, Clone)]
pub struct Searched {
    pub schedule: super::Schedule,
    pub report: SearchReport,
}

impl Default for GaParams {
    fn default() -> Self {
        Self {
            population_size: 100,
            max_generations: 500,
            elite_ratio: 0.1,
            convergence_generations: 30,
            time_limit_ms: None,
            parallel: false,
        }
    }
}

impl GaParams {
    /// Balanced preset for medium-sized problems (30-200 ops).
    pub fn balanced() -> Self {
        Self {
            population_size: 100,
            max_generations: 300,
            elite_ratio: 0.1,
            convergence_generations: 30,
            time_limit_ms: Some(30_000),
            parallel: false,
        }
    }
}
