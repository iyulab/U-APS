using AwesomeAssertions;
using UAPS.SDK.Client;
using UAPS.SDK.Helpers;
using UAPS.SDK.Models;
using Xunit;

namespace UAPS.SDK.Tests.Client;

/// <summary>
/// SchedulerClient 통합 테스트
/// 참고: 실제 테스트는 Rust DLL 빌드 후 가능
/// </summary>
public class SchedulerClientTests
{
    [Fact]
    public void Schedule_SingleJob_ShouldReturnAssignments()
    {
        // Arrange
        using var client = new SchedulerClient();

        var job = Job.Create("JOB-001")
            .WithOperation(
                Operation.Create("OP-001", "JOB-001", 1)
                    .WithTime(0, 30000, 0)
                    .WithEquipment("EQP-001")
            );

        var resource = Resource.Equipment("EQP-001");

        var request = new ScheduleRequest
        {
            Jobs = [job],
            Resources = [resource],
            StartTimeMs = 0
        };

        // Act
        var result = client.Schedule(request);

        // Assert
        result.Success.Should().BeTrue(result.Error ?? "No error message");
        result.Schedule.Should().NotBeNull();
        result.Schedule!.Assignments.Should().HaveCount(1);
        result.Schedule.MakespanMs.Should().Be(30000);
    }

    [Fact]
    public void Schedule_MultipleJobs_ShouldRespectPriority()
    {
        // Arrange
        using var client = new SchedulerClient();

        var jobHigh = Job.Create("JOB-HIGH")
            .WithPriority(1)
            .WithOperation(
                Operation.Create("OP-HIGH", "JOB-HIGH", 1)
                    .WithTime(0, 30000, 0)
                    .WithEquipment("EQP-001")
            );

        var jobLow = Job.Create("JOB-LOW")
            .WithPriority(10)
            .WithOperation(
                Operation.Create("OP-LOW", "JOB-LOW", 1)
                    .WithTime(0, 20000, 0)
                    .WithEquipment("EQP-001")
            );

        var resource = Resource.Equipment("EQP-001");

        var request = new ScheduleRequest
        {
            Jobs = [jobLow, jobHigh],
            Resources = [resource]
        };

        // Act
        var result = client.Schedule(request);

        // Assert
        result.Success.Should().BeTrue();

        var opHigh = result.Schedule!.GetAssignmentForOperation("OP-HIGH");
        var opLow = result.Schedule.GetAssignmentForOperation("OP-LOW");

        opHigh!.StartMs.Should().Be(0); // 우선순위 높은 것 먼저
        opLow!.StartMs.Should().Be(30000);
    }

    [Fact]
    public void Schedule_WithHelpers_ShouldWork()
    {
        // Arrange
        using var client = new SchedulerClient();

        var order = ProductionHelpers.CreateOrder("PO-2501-001", priority: 1)
            .WithQuantity(100);

        order.WithOperation(
            ProductionHelpers.CreateProcessStepMinutes(1, 15, 45, 5, "EQP-CNC-001")
        );

        var machine = ProductionHelpers.CreateEquipment("EQP-CNC-001", "CNC 1호기");

        var request = new ScheduleRequest
        {
            Jobs = [order],
            Resources = [machine]
        };

        // Act
        var result = client.Schedule(request);

        // Assert
        result.Success.Should().BeTrue();
        result.Schedule!.MakespanMs.Should().Be(65 * 60 * 1000); // 65분
    }

    [Fact]
    public void GetVersion_ShouldReturnEngineVersion()
    {
        // Arrange
        using var client = new SchedulerClient();

        // Act
        var version = client.GetVersion();

        // Assert
        version.Should().NotBeNullOrEmpty();
        version.Should().MatchRegex(@"\d+\.\d+\.\d+");
    }
}

/// <summary>
/// 단위 테스트 (DLL 불필요)
/// </summary>
public class ScheduleResultTests
{
    [Fact]
    public void Schedule_ShouldFindAssignmentByOperation()
    {
        // Arrange
        var schedule = new Schedule
        {
            Assignments =
            [
                new Assignment { OperationId = "OP-001", ResourceId = "EQP-001", StartMs = 0, EndMs = 1000 },
                new Assignment { OperationId = "OP-002", ResourceId = "EQP-001", StartMs = 1000, EndMs = 2000 }
            ],
            MakespanMs = 2000
        };

        // Act
        var found = schedule.GetAssignmentForOperation("OP-001");
        var notFound = schedule.GetAssignmentForOperation("OP-999");

        // Assert
        found.Should().NotBeNull();
        found!.StartMs.Should().Be(0);
        notFound.Should().BeNull();
    }

    [Fact]
    public void Schedule_ShouldFindAssignmentsByResource()
    {
        // Arrange
        var schedule = new Schedule
        {
            Assignments =
            [
                new Assignment { OperationId = "OP-001", ResourceId = "EQP-001", StartMs = 0, EndMs = 1000 },
                new Assignment { OperationId = "OP-002", ResourceId = "EQP-002", StartMs = 0, EndMs = 1500 },
                new Assignment { OperationId = "OP-003", ResourceId = "EQP-001", StartMs = 1000, EndMs = 2000 }
            ]
        };

        // Act
        var eqp1Assignments = schedule.GetAssignmentsForResource("EQP-001").ToList();

        // Assert
        eqp1Assignments.Should().HaveCount(2);
    }

    [Fact]
    public void Assignment_ShouldCalculateDuration()
    {
        // Arrange
        var assignment = new Assignment
        {
            StartMs = 1000,
            EndMs = 5000
        };

        // Assert
        assignment.DurationMs.Should().Be(4000);
    }

    /// <summary>
    /// 다층 전략이 SDK 가 보내는 모양 그대로 엔진에 읽힌다: 첫 결정(t = 0)은 기본 규칙
    /// LPT 로 가장 긴 작업을, 10 s 이후의 결정은 TimeAfter 전환 규칙으로 SPT 를 쓴다.
    /// 엔진 쪽 같은 시나리오는 Rust 시험이 고정하고, 이 시험은 SDK 의 DTO 변환이 그
    /// JSON 모양을 실제로 내는지를 고정한다.
    /// </summary>
    [Fact]
    public void Schedule_SplittableJob_RunsInPartsOnItsEquipment()
    {
        using var client = new SchedulerClient();
        var job = Job.Create("A").WithOperation(
            Operation.Create("A-1", "A", 1)
                .WithTime(0, 8 * 3_600_000, 0)
                .WithEquipment("EQP-001", "EQP-002"));
        job.IsSplittable = true;
        var request = new ScheduleRequest
        {
            Jobs = [job],
            Resources = [Resource.Equipment("EQP-001"), Resource.Equipment("EQP-002")]
        };

        var result = client.Schedule(request);

        result.Success.Should().BeTrue(result.Error ?? "No error message");
        var parts = result.Schedule!.Assignments.Where(a => a.OperationId == "A-1").ToList();
        parts.Should().HaveCount(2);
        parts.Select(a => a.ResourceId).Should().BeEquivalentTo(["EQP-001", "EQP-002"]);
        parts.Select(a => a.Part!.Index).Should().BeEquivalentTo([0, 1]);
        parts.Sum(a => a.Part!.WorkMs).Should().Be(8 * 3_600_000);
        parts.Max(a => a.EndMs).Should().Be(4 * 3_600_000);
    }

    [Fact]
    public void Schedule_MultiLayerStrategy_SwitchesRulesAtTheDecision()
    {
        // Arrange
        using var client = new SchedulerClient();

        static Job JobOf(string id, long ms) =>
            Job.Create(id).WithOperation(
                Operation.Create($"{id}-1", id, 1)
                    .WithTime(0, ms, 0)
                    .WithEquipment("EQP-001"));

        var request = new ScheduleRequest
        {
            Jobs = [JobOf("A", 20000), JobOf("B", 30000), JobOf("C", 10000), JobOf("D", 40000)],
            Resources = [Resource.Equipment("EQP-001")],
            DispatchingConfig = new DispatchingConfig
            {
                PrimaryRule = "FIFO",
                MultiLayer = new MultiLayerDispatchingConfig
                {
                    DefaultRule = "LPT",
                    SwitchRules =
                    [
                        new RuleSwitchRule
                        {
                            Condition = RuleSwitchCondition.TimeAfter(10000),
                            TargetRule = "SPT",
                            Priority = 1
                        }
                    ]
                }
            }
        };

        // Act
        var result = client.Schedule(request);

        // Assert: t = 0 LPT -> D; t = 40 s SPT -> C, then A, then B
        result.Success.Should().BeTrue(result.Error ?? "No error message");
        long Start(string op) => result.Schedule!.GetAssignmentForOperation(op)!.StartMs;
        Start("D-1").Should().Be(0);
        Start("C-1").Should().Be(40000);
        Start("A-1").Should().Be(50000);
        Start("B-1").Should().Be(70000);
    }

    /// <summary>Two orders compete for M1; EDD takes the later-listed one first, the order of the request the other.</summary>
    private static ScheduleRequest TwoOrders() => new()
    {
        Jobs =
        [
            Job.Create("LATE").WithDueDate(DateTimeOffset.FromUnixTimeMilliseconds(900_000).UtcDateTime)
                .WithOperation(Operation.Create("LATE-1", "LATE", 1).WithTime(0, 30_000, 0).WithEquipment("M1")),
            Job.Create("SOON").WithDueDate(DateTimeOffset.FromUnixTimeMilliseconds(90_000).UtcDateTime)
                .WithOperation(Operation.Create("SOON-1", "SOON", 1).WithTime(0, 30_000, 0).WithEquipment("M1"))
                .WithOperation(Operation.Create("SOON-2", "SOON", 2).WithTime(0, 30_000, 0).WithEquipment("M1")),
        ],
        Resources = [Resource.Equipment("M1")],
        StartTimeMs = 0,
        DispatchingConfig = new DispatchingConfig { PrimaryRule = "EDD" },
    };

    [Fact]
    public void Schedule_DecisionOrder_CarriesThePlanOnWhenTimesSlip()
    {
        using var client = new SchedulerClient();
        var request = TwoOrders();
        var plan = client.Schedule(request).Schedule!;
        plan.DecisionOrder.Should().Equal("SOON-1", "SOON-2", "LATE-1");

        // The first step took twice as long: what started is kept, the rest follows the plan's order.
        request.DispatchingConfig = null;
        request.DecisionOrder = plan.DecisionOrder;
        request.FixedAssignments = [new Assignment { OperationId = "SOON-1", ResourceId = "M1", StartMs = 0, EndMs = 60_000 }];
        var carried = client.Schedule(request);

        carried.Success.Should().BeTrue(carried.Error ?? "");
        long StartOf(string id) => carried.Schedule!.Assignments.Single(a => a.OperationId == id).StartMs;
        StartOf("SOON-1").Should().Be(0);
        StartOf("SOON-2").Should().Be(60_000);
        StartOf("LATE-1").Should().Be(90_000);
    }

    /// <summary>An hour each of A and B on M1, half an hour to change over from one to the other.</summary>
    private static ScheduleRequest TwoProducts() => new()
    {
        Jobs =
        [
            new Job { Id = "A", ProductName = "A" }.WithOperation(Operation.Create("A-1", "A", 1).WithTime(0, 3_600_000, 0).WithEquipment("M1")),
            new Job { Id = "B", ProductName = "B" }.WithOperation(Operation.Create("B-1", "B", 1).WithTime(0, 3_600_000, 0).WithEquipment("M1")),
        ],
        Resources = [Resource.Equipment("M1")],
        StartTimeMs = 0,
        SetupMatrices = new SetupMatrixCollection()
            .WithMatrix(new SetupMatrix { ResourceId = "M1" }.WithSymmetricSetup("A", "B", 1_800_000)),
    };

    [Fact]
    public void Schedule_KeptAssignments_KeepTheirSetup()
    {
        using var client = new SchedulerClient();
        var request = TwoProducts();
        var plan = client.Schedule(request).Schedule!;
        plan.Assignments.Select(a => a.SetupMs).Should().Equal(0, 1_800_000);

        request.FixedAssignments = plan.Assignments;
        var kept = client.Schedule(request);

        kept.Success.Should().BeTrue(kept.Error ?? "");
        kept.Schedule!.Assignments.Select(a => a.SetupMs).Should().Equal(0, 1_800_000);
        kept.Schedule.Violations.Should().BeEmpty();
        new UAPS.SDK.Analytics.KpiCalculator(kept.Schedule, request.Jobs, request.Resources).Calculate()
            .ResourceUtilization.Single().SetupMinutes.Should().Be(30);
    }

    [Fact]
    public void Schedule_KeptAssignmentWithNoTimeForItsChangeover_IsReported()
    {
        using var client = new SchedulerClient();
        var request = TwoProducts();
        Assignment Kept(string operation, long start, long end) =>
            new() { OperationId = operation, ResourceId = "M1", StartMs = start, EndMs = end };

        request.FixedAssignments = [Kept("A-1", 0, 3_600_000), Kept("B-1", 3_600_000, 9_000_000)];
        client.Schedule(request).Schedule!.Violations.Should().BeEmpty("the interval has the half hour, stated or not");

        request.FixedAssignments = [Kept("A-1", 0, 3_600_000), Kept("B-1", 3_600_000, 7_200_000)];
        var result = client.Schedule(request);
        result.Success.Should().BeTrue(result.Error ?? "");
        var violation = result.Schedule!.Violations.Should().ContainSingle().Subject;
        violation.ConstraintType.Should().Be("Duration");
        violation.TargetId.Should().Be("B-1");
    }

    [Fact]
    public void Schedule_DecisionOrder_IsRefusedWithARuleOrAnAlgorithm()
    {
        using var client = new SchedulerClient();
        var request = TwoOrders();
        request.DecisionOrder = ["LATE-1"];

        var withARule = client.Schedule(request);
        withARule.Success.Should().BeFalse();
        withARule.Error.Should().Contain("decision_order");

        request.DispatchingConfig = null;
        request.Algorithm = SchedulingAlgorithm.GeneticAlgorithm;
        var withAnAlgorithm = client.Schedule(request);
        withAnAlgorithm.Success.Should().BeFalse();
        withAnAlgorithm.Error.Should().Contain("decision_order");
    }
}
