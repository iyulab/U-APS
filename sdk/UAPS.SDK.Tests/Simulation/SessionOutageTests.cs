using AwesomeAssertions;
using UAPS.SDK.Client;
using UAPS.SDK.Models;
using UAPS.SDK.Simulation;
using Xunit;

namespace UAPS.SDK.Tests.Simulation;

/// <summary>
/// A breakdown and an absent worker take the resource away for their time only, a recovery gives the rest of it back,
/// and an operation never runs on a machine outside its candidates because its own is gone.
/// </summary>
public class SessionOutageTests
{
    private const long Hour = 3_600_000;

    private static Assignment Of(Schedule s, string op) => s.Assignments.Single(a => a.OperationId == op);

    /// <summary>a1 (2 h on m), then a2 (2 h on n).</summary>
    private static ScheduleRequest TwoSteps() => new()
    {
        Jobs =
        [
            Job.Create("a")
                .WithOperation(Operation.Create("a1", "a", 1).WithTime(0, 2 * Hour, 0).WithEquipment("m").Uninterruptible())
                .WithOperation(Operation.Create("a2", "a", 2).WithTime(0, 2 * Hour, 0).WithEquipment("n").Uninterruptible()),
        ],
        Resources = [Resource.Equipment("m"), Resource.Equipment("n")],
        StartTimeMs = 0,
    };

    [Theory]
    [InlineData(RescheduleStrategy.RightShift)]
    [InlineData(RescheduleStrategy.AOR)]
    [InlineData(RescheduleStrategy.Partial)]
    [InlineData(RescheduleStrategy.Full)]
    public void An_operation_waits_out_the_breakdown_of_its_only_machine(RescheduleStrategy strategy)
    {
        ScheduleEvent[] events =
        [
            MachineBreakdownEvent.Create("m", Hour, 2 * Hour),
            MaintenanceScheduledEvent.Create("m", Hour, 2 * Hour),
        ];
        foreach (var e in events)
        {
            var after = SimulationSession.Create(TwoSteps()).ApplyEvent(e, strategy);

            Of(after, "a1").Should().BeEquivalentTo(new { ResourceId = "m", StartMs = 3 * Hour, EndMs = 5 * Hour });
            Of(after, "a2").Should().BeEquivalentTo(new { ResourceId = "n", StartMs = 5 * Hour, EndMs = 7 * Hour });
            after.Violations.Should().BeEmpty();
        }
    }

    [Fact]
    public void A_recovery_gives_back_the_rest_of_the_breakdown_and_leaves_the_maintenance()
    {
        var request = TwoSteps();
        request.Resources[0].WithUnavailable(new TimeSlot(20 * Hour, 21 * Hour));
        var session = SimulationSession.Create(request);
        session.ApplyEvent(MachineBreakdownEvent.Create("m", 0, 10 * Hour), RescheduleStrategy.Full);
        Of(session.CurrentSchedule!, "a1").StartMs.Should().Be(10 * Hour);

        var after = session.ApplyEvent(MachineRecoveredEvent.Create("m", 4 * Hour), RescheduleStrategy.Full);

        Of(after, "a1").StartMs.Should().Be(4 * Hour);
        session.Resources[0].Unavailable.Should().BeEquivalentTo(
            [new TimeSlot(20 * Hour, 21 * Hour), new TimeSlot(0, 4 * Hour)]);
        session.Reset().Resources[0].Unavailable.Should().Equal(new TimeSlot(20 * Hour, 21 * Hour));
    }

    [Fact]
    public void An_absent_worker_is_away_for_that_time_only()
    {
        var request = new ScheduleRequest
        {
            Jobs = [Job.Create("a").WithOperation(Operation.Create("a1", "a", 1).WithTime(0, 2 * Hour, 0).WithEquipment("m").WithWorkers(1).Uninterruptible())],
            Resources = [Resource.Equipment("m"), Resource.Worker("w")],
            StartTimeMs = 0,
        };

        var after = SimulationSession.Create(request)
            .ApplyEvent(new WorkerUnavailableEvent { WorkerId = "w", StartMs = Hour, DurationMs = 2 * Hour }, RescheduleStrategy.Full);

        after.Assignments.Select(a => (a.ResourceId, a.StartMs)).Should().BeEquivalentTo([("m", 3 * Hour), ("w", 3 * Hour)]);
    }

    [Fact]
    public void An_operation_whose_only_machine_is_disabled_is_reported_and_the_rest_is_scheduled()
    {
        var request = TwoSteps();
        request.Jobs.Add(Job.Create("b").WithOperation(Operation.Create("b1", "b", 1).WithTime(0, Hour, 0).WithEquipment("m", "n")));
        var session = SimulationSession.Create(request);

        var after = session.DisableResource("m").Reschedule();

        after.Assignments.Should().NotContain(a => a.OperationId == "a1").And.NotContain(a => a.ResourceId == "m");
        after.Violations.Should().Contain(v => v.TargetId == "a1");
        Of(after, "b1").ResourceId.Should().Be("n");

        Of(session.EnableResource("m").Reschedule(), "a1").ResourceId.Should().Be("m");
    }

    [Fact]
    public void Kept_assignments_stay_and_the_rest_is_placed_around_them()
    {
        var request = TwoSteps();
        request.Jobs.Add(Job.Create("b").WithOperation(Operation.Create("b1", "b", 1).WithTime(0, 3 * Hour, 0).WithEquipment("m").Uninterruptible()));
        request.FixedAssignments = [new Assignment { OperationId = "b1", ResourceId = "m", StartMs = Hour, EndMs = 4 * Hour }];
        using var client = new SchedulerClient();

        var plan = client.Schedule(request).Schedule!;

        Of(plan, "b1").StartMs.Should().Be(Hour);
        Of(plan, "a1").StartMs.Should().Be(4 * Hour);

        request.Algorithm = SchedulingAlgorithm.GeneticAlgorithm;
        var refused = client.Schedule(request);
        refused.Success.Should().BeFalse();
        refused.Error.Should().Contain("fixed_assignments");
    }

    [Theory]
    [InlineData(SchedulingAlgorithm.Simple)]
    [InlineData(SchedulingAlgorithm.GeneticAlgorithm)]
    [InlineData(SchedulingAlgorithm.Production)]
    [InlineData(SchedulingAlgorithm.Dynamic)]
    [InlineData(SchedulingAlgorithm.CpSat)]
    [InlineData(SchedulingAlgorithm.Auto)]
    [InlineData(SchedulingAlgorithm.Hybrid)]
    public void The_engine_runs_each_algorithm_the_request_names(SchedulingAlgorithm algorithm)
    {
        var request = TwoSteps();
        request.Algorithm = algorithm;
        request.TimeoutMs = 1_000;
        using var client = new SchedulerClient();

        var result = client.Schedule(request);

        result.Success.Should().BeTrue(result.Error ?? "");
        result.Schedule!.MakespanMs.Should().Be(4 * Hour);
    }

    /// <summary>One machine, a long job and a short urgent one: length does not care which is first, tardiness does.</summary>
    [Fact]
    public void A_search_minimizes_what_the_request_weighs_and_says_how_it_went()
    {
        var start = new DateTimeOffset(2026, 12, 28, 0, 0, 0, TimeSpan.Zero);
        Job Of(string id, long hours, int due) => Job.Create(id).WithDueDate(start.AddHours(due).UtcDateTime)
            .WithOperation(Operation.Create(id + "1", id, 1).WithTime(0, hours * Hour, 0).WithEquipment("m"));
        var request = new ScheduleRequest
        {
            Jobs = [Of("long", 6, 20), Of("urgent", 1, 1)],
            Resources = [Resource.Equipment("m")],
            StartTimeMs = start.ToUnixTimeMilliseconds(),
            Algorithm = SchedulingAlgorithm.GeneticAlgorithm,
            TimeoutMs = 2_000,
            TardinessWeight = 1,
            Parallel = true,
        };
        using var client = new SchedulerClient();

        var read = ScheduleRequestJson.Read(ScheduleRequestJson.Write(request));
        read.Parallel.Should().BeTrue();
        var result = client.Schedule(read);

        result.Success.Should().BeTrue(result.Error ?? "");
        var search = result.Search!;
        search.TardinessWeight.Should().Be(1);
        search.Cost.Should().Be(0);
        search.DispatchingCost.Should().BeGreaterThanOrEqualTo(search.Cost);
        search.Generations.Should().BePositive();
        search.StopReason.Should().BeOneOf(SearchStopReason.NoImprovement, SearchStopReason.TimeLimit, SearchStopReason.IterationLimit);

        request.TardinessWeight = 0;
        client.Schedule(request).Search!.Cost.Should().Be(7 * Hour);

        request.TardinessWeight = 1.5;
        client.Schedule(request).Error.Should().Contain("tardiness_weight");

        request.TardinessWeight = null;
        request.Algorithm = null;
        client.Schedule(request).Search.Should().BeNull();
    }

    /// <summary>13:00–15:00 is read on the calendar's wall clock, as its shifts are.</summary>
    [Fact]
    public void A_daily_work_window_is_read_in_the_calendars_time_zone()
    {
        var start = new DateTimeOffset(2026, 12, 28, 9, 0, 0, TimeSpan.FromHours(9)).ToUnixTimeMilliseconds();
        var request = new ScheduleRequest
        {
            Jobs = [Job.Create("a").WithOperation(Operation.Create("a1", "a", 1).WithTime(0, Hour, 0).WithEquipment("m")
                .WithDailyWorkWindow(TimeSpan.FromHours(13), TimeSpan.FromHours(15)))],
            Resources = [Resource.Equipment("m").WithCalendar("CAL")],
            Calendars = [Calendar.Create("CAL", "day").WithTimeZone("Asia/Seoul").WithShift(new Shift
                { Name = "D", Start = new TimeOfDay(9, 0), End = new TimeOfDay(23, 0), Days = [.. Enum.GetValues<DayOfWeekType>()] })],
            StartTimeMs = start,
        };
        using var client = new SchedulerClient();

        var plan = client.Schedule(request).Schedule!;

        Of(plan, "a1").StartMs.Should().Be(start + 4 * Hour);
    }
}
