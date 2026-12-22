using AwesomeAssertions;
using UAPS.SDK.Client;
using UAPS.SDK.Models;
using Xunit;

namespace UAPS.SDK.Tests.Client;

/// <summary>The scheduling properties of an operation reach the engine.</summary>
public class OperationPropertiesTests
{
    private const long Hour = 3_600_000;

    private static Schedule Plan(params Operation[] operations)
    {
        var job = Job.Create("J1");
        foreach (var o in operations) job.WithOperation(o);
        using var client = new SchedulerClient();
        return client.Schedule(new ScheduleRequest { Jobs = [job], Resources = [Resource.Equipment("M1")] }).Schedule!;
    }

    private static Operation Op(string id, int sequence) =>
        Operation.Create(id, "J1", sequence).WithTime(0, Hour, 0).WithEquipment("M1");

    [Theory]
    [InlineData(null, 5)]
    [InlineData(3, 5)]
    [InlineData(8, 8)]
    public void EarliestStart_holds_the_operation_and_the_later_of_it_and_the_window_wins(int? windowHour, int expectedHour)
    {
        var second = Op("O2", 2);
        second.EarliestStart = DateTimeOffset.FromUnixTimeMilliseconds(5 * Hour).UtcDateTime;
        if (windowHour is { } h) second.WithEarliestStart(h * Hour);

        Plan(Op("O1", 1), second).GetAssignmentForOperation("O2")!.StartMs.Should().Be(expectedHour * Hour);
    }

    [Fact]
    public void EarliestStart_keeps_the_other_bounds_of_the_window()
    {
        var op = Op("O1", 1);
        op.EarliestStart = DateTimeOffset.FromUnixTimeMilliseconds(5 * Hour).UtcDateTime;
        op.TimeWindow = OperationTimeWindow.WithDeadline(9 * Hour).AsSoft(2);

        op.ToEngineDto().TimeWindow.Should().BeEquivalentTo(OperationTimeWindow.Bounded(5 * Hour, 9 * Hour).AsSoft(2));
        op.TimeWindow.EarliestStartMs.Should().BeNull();
    }

    [Fact]
    public void A_transit_time_holds_the_next_operation()
    {
        var first = Op("O1", 1);
        first.TransitTimeMs = Hour;

        var plan = Plan(first, Op("O2", 2));
        plan.GetAssignmentForOperation("O2")!.StartMs.Should().Be(2 * Hour);
        plan.Violations.Should().BeEmpty();
    }
}
