# Samples

Runnable inputs for the CLI. Each one is small enough to check by hand, which is
the point: if the scheduler's answer surprises you, the arithmetic is right here.

```powershell
dotnet tool install -g UAPS.CLI      # or build sdk/UAPS.CLI yourself
uaps samples/001-single-job.json out.json
```

| Sample | What it shows |
|---|---|
| `001-single-job.json` | The smallest input the scheduler accepts. One job, three operations in sequence, a dedicated machine for each — so the makespan is exactly the sum of the setup and process times, and any other answer is a bug. |
| `002-competing-jobs.json` | Three jobs contending for one lathe. The machine is the constraint, so every dispatching rule produces the same makespan; what changes is *which* job finishes late. Run it twice with `--rule SPT` and `--rule EDD` and compare the per-job tardiness in the output, not the makespan. |
| `003-equipment-and-worker.json` | An operation needing a machine *and* an operator at once, with two of each available. Both jobs should start at time zero: there is idle capacity on both sides. If they run one after the other, the scheduler reused one operator instead of taking the free one. |
| `004-machines-with-their-own-times.json` | One operation two machines can run, in different times (`resourceTimes`): the scheduler puts it on the faster one, so the makespan is that machine's time — 5 minutes, not 10. A second job of the same kind then takes the other machine rather than waiting, finishing at 10 minutes. |
| `005-shifts-and-a-start-time.json` | Two hours of work on a press that keeps a day shift, starting on a Friday at 16:00 (UTC). One hour fits before the shift ends at 17:00; the rest waits for Monday 08:00, so the work ends on Monday at 09:00. |

Times are in milliseconds. `dueDateMs` is measured from the epoch, and
`options.startTimeMs` sets where the schedule begins — both are zero-based in the first four samples,
so a due date of `3600000` means "one hour after the schedule starts".

## Input shape

```jsonc
{
  "jobs": [{
    "id": "JOB-1",
    "productName": "Bracket",     // optional
    "priority": 100,              // default 100
    "quantity": 1,                // default 1
    "dueDateMs": 3600000,         // or "dueDate": "1970-01-01T01:00:00Z"
    "operations": [{
      "id": "OP-1",
      "sequence": 1,              // operations run in this order within a job
      "setupMs": 300000,
      "processMs": 600000,
      "waitMs": 0,
      "resourceTimes": {          // optional: the time on a particular resource
        "CUT-1": { "processMs": 450000 }   // fields left out keep the operation's own
      },
      "requiredResources": [
        { "resourceType": "Equipment", "quantity": 1, "candidates": ["CUT-1"] }
      ]
    }]
  }],
  "resources": [
    { "id": "CUT-1", "type": "Equipment", "capability": "cutting", "efficiency": 1.0 }
  ],
  "options": { "startTimeMs": 0 }
}
```

`resourceType` and `type` are `Equipment` or `Worker`. An empty or absent
`candidates` list means any resource of that type will do. `resourceTimes` states
the operation's time on a resource outright — that resource's `efficiency` is not
applied on top.

Those are the keys most inputs need. The file can also hold every other part of a
scheduling request, under the names the SDK uses, in camelCase:

| Key | Holds |
|---|---|
| `calendars` | Shifts, breaks, holidays and one-date exceptions, optionally in a `timeZone` (`"Asia/Seoul"`; UTC without it). A resource keeps one by `calendarId`. |
| `setupMatrices` | `{ "matrices": [{ "resourceId", "defaultSetupMs", "entries": [{ "fromProduct", "toProduct", "setupMs" }] }] }` |
| `skillMatrix`, `certificationMatrix`, `workerTimeOverride`, `crewManager` | What each worker can do, how fast, and who works together |
| `materialManager`, `outsourcingManager` | Stock and bills of materials; vendors and their lead times |
| `dispatchingConfig` | The rule to schedule by (`{ "primaryRule": "EDD", "tieBreaker": "SPT" }`). `--rule` and `--strategy` on the command line take its place. |

On an operation: `operationType`, `dependencies`, `isSplittable`, `isInterruptible`,
`timeWindow`, `dailyWorkWindow`, `materialRequirements`, `crewId` and the rest of the
SDK's `Operation`. On a resource: `name`, `capabilities` (a list — `capability` is the
short form for one), `capacity`, `unavailable` and the rest of `Resource`.

`uaps` names a key it does not know on standard error and reads the rest. The SDK reads
and writes the same format — `ScheduleRequestJson.Read` and `ScheduleRequestJson.Write` —
so a request built in code can be written out and run with `uaps`.
