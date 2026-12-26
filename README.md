# U-APS

**Advanced Production Scheduling** — Hybrid Rust/C# scheduling system

[![Release](https://img.shields.io/github/v/release/iyulab/U-APS)](https://github.com/iyulab/U-APS/releases)
[![License](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Overview

U-APS is a production scheduling system that combines a Rust optimization engine with a C# SDK.

```
Input (JSON/Excel) → Scheduling Engine → Output (JSON/Excel)
```

## Architecture

```
┌──────────────────────────────────────────────┐
│                   U-APS                       │
├──────────────────────────────────────────────┤
│  APS Engine (Rust)                            │
│  ├── 7 scheduling algorithms                 │
│  ├── FFI interface (5 C-ABI functions)       │
│  └── Built on u-schedule + u-metaheur        │
├──────────────────────────────────────────────┤
│  UAPS.SDK (C#)          │  UAPS.CLI (C#)     │
│  ├── Fluent API          │  ├── JSON I/O      │
│  ├── SchedulerClient     │  └── Excel I/O     │
│  └── NativeLoader        │                    │
└──────────────────────────┴────────────────────┘
```

## Installation

### CLI (Recommended)

```bash
# Install as dotnet tool
dotnet tool install -g UAPS.CLI

# Usage
uaps input.json output.json
uaps input.xlsx output.xlsx

# With dispatching strategy
uaps input.json output.json --strategy SPT
uaps input.json output.json --strategy EDD --tie-breaker FIFO
```

> **The first run of each version needs network access.** A .NET tool package is
> runtime-identifier neutral, so `UAPS.CLI` cannot carry the native engine the way
> `UAPS.SDK` does. On its first run the tool downloads the engine binary for your
> platform from GitHub Releases into
> `%LOCALAPPDATA%\UAPS\native\{version}` (Windows) or
> `~/.local/share/UAPS/native/{version}` (Linux, macOS), and every later run uses that copy offline. To install onto a machine
> without network access, fetch the binary for your platform from
> [GitHub Releases](https://github.com/iyulab/U-APS/releases) and place it in that
> directory, as `uaps_engine.dll` (`libuaps_engine.so`, `libuaps_engine.dylib`), before the first run, or use the SDK package instead — `UAPS.SDK` ships
> the engine inside the package for every supported platform and never downloads
> anything.

Or download standalone binaries from [GitHub Releases](https://github.com/iyulab/U-APS/releases).

### SDK

```bash
dotnet add package UAPS.SDK
```

```csharp
using UAPS.SDK.Client;
using UAPS.SDK.Interop;
using UAPS.SDK.Models;

await NativeLoader.EnsureLoadedAsync();

var job = Job.Create("J1")
    .WithPriority(1)
    .WithDueDate(DateTime.Now.AddHours(8));

job.Operations.Add(
    Operation.Create("O1", "J1", 1)
        .WithTime(0, 60_000, 0)
        .WithEquipment("M1")
        .WithMaterial("MAT-001", 10.0)
);

var resource = Resource.Equipment("M1").WithName("Machine 1");

var client = new SchedulerClient();
var request = new ScheduleRequest
{
    Jobs = [job],
    Resources = [resource],
    DispatchingConfig = new DispatchingConfig
    {
        PrimaryRule = "EDD",
        TieBreaker = "SPT"
    }
};
var result = client.Schedule(request);

Console.WriteLine($"Makespan: {result.Schedule.MakespanMs}ms");
```

## Features

### Scheduling Algorithms

| Algorithm | Type | Best For |
|-----------|------|----------|
| **Simple** | Dispatching rule | Fast baseline, small problems |
| **GeneticAlgorithm** | Search over the dispatching order (random keys); for a flexible job shop the exact model states whole, a search over operation sequences and machine choices | Better than Simple when there is time to search; keeps everything Simple keeps |
| **Production** | Search (as GeneticAlgorithm) | The engine's default algorithm; its own budget (`ProductionConfig.ga_params`) |
| **Dynamic** | Search (as GeneticAlgorithm) | Its own budget (`DynamicSchedulerConfig`); pegged materials are release times for every algorithm |
| **CpSat** | Branch and bound over active schedules (Giffler-Thompson; not OR-Tools CP-SAT) | Small problems — optimal when the search finishes within the time limit |
| **Hybrid** | GeneticAlgorithm, then CpSat from its schedule | CpSat improves on the GA's schedule or proves it optimal; keeps whichever breaks the request less, then the one of lower search cost |
| **Auto** | Adaptive | By size: `CpSat` only for a (flexible) job shop its model states whole, else the search |

### Dispatching Rules

| Rule | Description | Best For |
|------|-------------|----------|
| FIFO | First In First Out | Fair scheduling |
| SPT | Shortest Processing Time | Minimize avg flow time |
| LPT | Longest Processing Time | Load balancing |
| EDD | Earliest Due Date | Minimize tardiness |
| SLACK | Minimum Slack Time | Urgent jobs |
| CR | Critical Ratio | Balance due dates |
| PRIORITY | Job Priority | Explicit prioritization |
| LWKR | Least Work Remaining | Quick completions |
| MWKR | Most Work Remaining | Complex jobs first |
| MOPNR | Most Operations Remaining | Complex jobs first |
| RANDOM | Random | Baseline comparison |

### Constraint Management

- **Resource Constraints**: Equipment, workers, calendars, shifts
- **Material Constraints**: BOM, stock levels, safety stock, lead times
- **Time Constraints**: Due dates, earliest start, time windows
- **Setup Optimization**: Setup matrices (changeover times the search weighs)
- **Multi-Site Scheduling**: Site transitions with inter-site transit times

### Advanced Features

- **Skill Matrix**: Worker proficiency tracking with learning curves
- **Certification Matrix**: Worker certifications with expiry management
- **Crew Management**: Team assignments with shift schedules
- **Rescheduling Events**: 18 event types for dynamic adjustments
  - Equipment: Breakdown, Recovery, Maintenance, Efficiency change
  - Material: Shortage, Delay, Arrival
  - Worker: Unavailable, Available, Skill change
  - Quality: Defect, Inspection delay
  - Order: Delay, Urgent order, Cancellation, Due date/Quantity/Priority change

### Analytics

- **KPIs**: Makespan, utilization, tardiness, MCE
- **CTP (Capable-To-Promise)**: Delivery date promises
- **What-If Analysis**: Scenario comparison
- **Bottleneck Detection**: Resource utilization analysis

### FFI Interface

Five C-ABI functions for external consumption:

| Function | Purpose |
|----------|---------|
| `uaps_schedule()` | Schedule with algorithm selection + KPI + metrics |
| `uaps_validate()` | Pre-flight input validation |
| `uaps_reschedule()` | Event-driven rescheduling |
| `uaps_version()` | Engine version string |
| `uaps_free_string()` | Free allocated string memory |

## Building

### Requirements

- Rust 1.87+
- .NET 10.0+ SDK

### Commands

The two halves build independently.

```powershell
# Rust engine
cd engine
cargo build --release
cargo test

# C# SDK — build the engine first: the tests load the native library
cd sdk
dotnet build -c Release
dotnet test
```

## Project Structure

```
U-APS/
├── engine/                 # APS engine (Rust)
│   └── src/
│       ├── models/         # Job, Operation, Resource, Material, etc.
│       ├── scheduler/      # Scheduling algorithms, KPI, rescheduling
│       ├── cp/             # Constraint programming solver
│       ├── benchmark/      # Standard JSP/FJSSP instances
│       ├── validation.rs   # Input validation
│       └── ffi.rs          # C-ABI FFI interface
├── sdk/
│   ├── UAPS.SDK/           # C# SDK
│   │   ├── Models/         # Domain models
│   │   ├── Client/         # SchedulerClient
│   │   ├── Simulation/     # SimulationSession
│   │   └── Analytics/      # WhatIfSimulator
│   ├── UAPS.CLI/           # Command-line tool
│   ├── UAPS.Workbench/     # Blazor workbench
│   └── UAPS.SDK.Tests/     # C# tests
├── samples/                # Runnable CLI inputs
└── docs/                   # Documentation
```

## Samples

[`samples/`](samples/) holds runnable CLI inputs, each small enough to check by
hand. See [samples/README.md](samples/README.md) for what each one demonstrates
and for the input schema.

```powershell
uaps samples/001-single-job.json out.json
```

## Changelog

Release history is in [CHANGELOG.md](CHANGELOG.md). Both NuGet packages share
one version, `UAPSVersion`.

## License

MIT License — see [LICENSE](LICENSE).

## Dependencies

- [u-schedule](https://github.com/iyulab/u-schedule) — Scheduling framework
- [u-metaheur](https://github.com/iyulab/u-metaheur) — Metaheuristic optimization
- [u-numflow](https://github.com/iyulab/u-numflow) — Mathematical primitives
