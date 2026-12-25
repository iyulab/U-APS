namespace UAPS.SDK.Models;

/// <summary>
/// 작업 시간 구조
/// </summary>
public record OperationTime(
    long SetupMs,
    long ProcessMs,
    long WaitMs
)
{
    public long TotalMs => SetupMs + ProcessMs + WaitMs;
}

/// <summary>
/// 자원 유형
/// </summary>
public enum ResourceType
{
    Equipment,
    Worker
}

/// <summary>
/// 자원 요구사항
/// </summary>
public record ResourceRequirement
{
    public ResourceType ResourceType { get; init; }
    public int Quantity { get; init; } = 1;
    public List<string> Candidates { get; init; } = [];
    /// <summary>
    /// 인력 부하계수 (0.1~1.0, Worker 유형에만 적용)
    /// 1.0 = 전담, 0.5 = 2개 공정 동시 담당 가능
    /// </summary>
    public double LoadFactor { get; init; } = 1.0;
}

/// <summary>
/// Operation - 단일 공정 단계
/// </summary>
public class Operation
{
    // ===== Engine Properties (→ Rust) =====

    public string Id { get; set; } = string.Empty;
    public string JobId { get; set; } = string.Empty;
    public int Sequence { get; set; }
    /// <summary>
    /// 작업 유형 (스킬 매트릭스 매핑용)
    /// </summary>
    public string? OperationType { get; set; }
    public OperationTime Time { get; set; } = new(0, 0, 0);
    /// <summary>
    /// 자원별 작업 시간 — 자원 id 마다 그 자원에서 걸리는 시간(<c>null</c> 인 항목은 <see cref="Time"/>).
    /// 그 자원에서의 시간을 그대로 말하므로 설비 효율 · 작업자 숙련도 · <c>WorkerTimeOverride</c> 를
    /// 그 위에 다시 적용하지 않는다. 기계마다 가공 시간이 다른 유연 공장을 적는 자리. 키는 이 공정의
    /// 자원 요구가 받을 수 있는 자원이어야 한다(엔진 검증).
    /// </summary>
    public Dictionary<string, TimeOverrideEntry> ResourceTimes { get; set; } = [];
    public List<ResourceRequirement> RequiredResources { get; set; } = [];
    /// <summary>
    /// 로트 분할 허용 (<c>SplitConfig</c>와 함께 — 공정을 나눠 여러 설비에서). 근무 시간 밖에서 멈췄다
    /// 잇는 것은 <see cref="IsInterruptible"/> 이 정한다.
    /// </summary>
    public bool IsSplittable { get; set; }
    /// <summary>
    /// 근무 시간 밖(휴식 · 자원의 불가용 구간)에서 멈췄다 이어 갈 수 있는가(기본 <c>true</c>).
    /// <c>false</c> 면 한 번 시작하면 끝날 때까지 쉬지 않는 공정(경화 · 열처리 배치)이라, 휴식이나
    /// 불가용 구간에 걸리지 않도록 그 앞이나 뒤에 통째로 놓인다 — 한 근무 구간 안에 들어가야 한다.
    /// </summary>
    public bool IsInterruptible { get; set; } = true;
    public bool AllowParallel { get; set; }
    /// <summary>
    /// 이 시각 전에는 시작하지 않는다. <see cref="TimeWindow"/> 의 <c>EarliestStartMs</c> 와 같은 뜻이고,
    /// 둘 다 있으면 늦은 쪽이 선다.
    /// </summary>
    public DateTime? EarliestStart { get; set; }
    /// <summary>
    /// 같은 작업의 다음 공정까지 옮기는 시간. 다음 공정은 이 공정이 끝나고 적어도 이만큼 뒤에
    /// 시작한다. 자원을 잡지 않으며 휴식 · 비근무 시간에도 흐른다. 다음 공정이 이 공정과 겹치도록
    /// 설정했으면(<c>OverlapConfig</c>) 적용하지 않고 결과의 <c>Violations</c> 가 그렇다고 말한다.
    /// </summary>
    public long TransitTimeMs { get; set; }
    public List<string> Dependencies { get; set; } = [];
    /// <summary>
    /// 자원 가동률에 세는가(기본 <c>true</c>). <c>false</c> 면 자원은 차지하지만 KPI 의 가동률에서 빠진다.
    /// </summary>
    public bool AffectsUtilization { get; set; } = true;
    /// <summary>
    /// 작업자 필요 여부 (false = 무인공정)
    /// </summary>
    public bool RequiresOperator { get; set; } = true;
    /// <summary>
    /// 자재 요구사항 목록
    /// </summary>
    public List<MaterialRequirement> MaterialRequirements { get; set; } = [];

    /// <summary>
    /// Crew/Team ID (for crew-based scheduling)
    /// </summary>
    public string? CrewId { get; set; }

    /// <summary>
    /// Outsourcing configuration (if this operation is outsourced)
    /// </summary>
    public OutsourcingConfig? OutsourcingConfig { get; set; }

    /// <summary>
    /// Time window constraints (Phase 11)
    /// </summary>
    public OperationTimeWindow? TimeWindow { get; set; }

    /// <summary>
    /// 일일 작업시간 제약 (매일 반복되는 허용 시간대)
    /// </summary>
    public DailyWorkWindow? DailyWorkWindow { get; set; }

    /// <summary>
    /// PERT 3-point estimation for duration (Phase 11)
    /// </summary>
    public PertDuration? PertDuration { get; set; }

    // ===== SDK-Only Properties (분석용) =====

    public string Name { get; set; } = string.Empty;
    public string ProcessCode { get; set; } = string.Empty;
    public string Description { get; set; } = string.Empty;
    public List<string> InspectionItems { get; set; } = [];
    public List<string> DefectTypes { get; set; } = [];
    public string WorkInstructionId { get; set; } = string.Empty;
    public decimal StandardCost { get; set; }

    // ===== Computed =====

    public long TotalTimeMs => Time.TotalMs;

    // ===== Builder Methods =====

    public static Operation Create(string id, string jobId, int sequence) => new()
    {
        Id = id,
        JobId = jobId,
        Sequence = sequence
    };

    public Operation WithTime(long setupMs, long processMs, long waitMs)
    {
        Time = new OperationTime(setupMs, processMs, waitMs);
        return this;
    }

    /// <summary>
    /// 이 공정이 <paramref name="resourceId"/> 에서 걸리는 시간(<see cref="ResourceTimes"/>). 효율 · 숙련도를
    /// 다시 적용하지 않는다.
    /// </summary>
    public Operation WithTimeOn(string resourceId, TimeOverrideEntry time)
    {
        ResourceTimes[resourceId] = time;
        return this;
    }

    public Operation WithEquipment(params string[] equipmentIds)
    {
        RequiredResources.Add(new ResourceRequirement
        {
            ResourceType = ResourceType.Equipment,
            Quantity = 1,
            Candidates = [.. equipmentIds]
        });
        return this;
    }

    /// <summary>
    /// 선행 공정 — 이 공정은 나열한 공정들이 모두 끝난 뒤에 시작한다.
    /// </summary>
    public Operation WithDependencies(params string[] operationIds)
    {
        Dependencies.AddRange(operationIds);
        return this;
    }

    public Operation WithWorkers(int count)
    {
        RequiredResources.Add(new ResourceRequirement
        {
            ResourceType = ResourceType.Worker,
            Quantity = count,
            Candidates = [],
            LoadFactor = 1.0
        });
        return this;
    }

    /// <summary>
    /// 작업자 요구사항 추가 (부하계수 포함)
    /// </summary>
    public Operation WithWorkersLoad(int count, double loadFactor)
    {
        RequiredResources.Add(new ResourceRequirement
        {
            ResourceType = ResourceType.Worker,
            Quantity = count,
            Candidates = [],
            LoadFactor = Math.Clamp(loadFactor, 0.1, 1.0)
        });
        return this;
    }

    /// <summary>
    /// 작업자 요구사항 추가 (후보 지정) — <see cref="WithEquipment"/>의 작업자 짝.
    /// </summary>
    /// <remarks>
    /// 후보를 비워 두면 Worker 유형 자원 전체가 대상이 되고, 그것이
    /// <see cref="WithWorkers"/>와 같아진다. 후보를 채우면 스케줄러는 그 안에서
    /// 가장 빨리 자유로워지는 자원을 고른다 — 적힌 순서가 아니다.
    /// 후보와 부하계수를 함께 쓰려면 <see cref="ResourceRequirement"/>를 직접 만든다.
    /// </remarks>
    public Operation WithWorkerCandidates(int count, params string[] candidateIds)
    {
        RequiredResources.Add(new ResourceRequirement
        {
            ResourceType = ResourceType.Worker,
            Quantity = count,
            Candidates = [.. candidateIds],
            LoadFactor = 1.0
        });
        return this;
    }

    /// <summary>
    /// 무인공정 설정
    /// </summary>
    public Operation Unmanned()
    {
        RequiresOperator = false;
        return this;
    }

    /// <summary>
    /// 자재 요구사항 추가
    /// </summary>
    public Operation WithMaterial(string materialId, double quantity)
    {
        MaterialRequirements.Add(MaterialRequirement.Create(materialId, quantity));
        return this;
    }

    /// <summary>
    /// 자재 요구사항 추가 (가용일 포함)
    /// </summary>
    public Operation WithMaterial(string materialId, double quantity, DateTime availableFrom)
    {
        MaterialRequirements.Add(MaterialRequirement.Create(materialId, quantity).WithAvailability(availableFrom));
        return this;
    }

    /// <summary>
    /// 자재 요구사항 객체 추가
    /// </summary>
    public Operation WithMaterialRequirement(MaterialRequirement requirement)
    {
        MaterialRequirements.Add(requirement);
        return this;
    }

    /// <summary>
    /// Crew/Team 설정 (조 단위 일괄 할당)
    /// </summary>
    public Operation WithCrew(string crewId)
    {
        CrewId = crewId;
        return this;
    }

    /// <summary>
    /// 외주 공정 설정
    /// </summary>
    public Operation WithOutsourcing(OutsourcingConfig config)
    {
        OutsourcingConfig = config;
        return this;
    }

    /// <summary>
    /// 외주 공정 설정 (간편)
    /// </summary>
    public Operation WithOutsourcing(string providerId, int leadTimeDays = 0)
    {
        var config = Models.OutsourcingConfig.Create(providerId);
        if (leadTimeDays > 0)
            config.WithLeadTimeDays(leadTimeDays);
        OutsourcingConfig = config;
        return this;
    }

    /// <summary>
    /// 시간 윈도우 제약 설정 (Phase 11)
    /// </summary>
    public Operation WithTimeWindow(OperationTimeWindow timeWindow)
    {
        TimeWindow = timeWindow;
        return this;
    }

    /// <summary>
    /// 최소 시작 시간 설정 (Phase 11)
    /// </summary>
    /// <summary>
    /// 한 번 시작하면 끝날 때까지 멈추지 않는 공정으로 둔다(<see cref="IsInterruptible"/> = <c>false</c>).
    /// </summary>
    public Operation Uninterruptible()
    {
        IsInterruptible = false;
        return this;
    }

    public Operation WithEarliestStart(long earliestStartMs)
    {
        TimeWindow = OperationTimeWindow.WithEarliestStart(earliestStartMs);
        return this;
    }

    /// <summary>
    /// 마감 시간 설정 (Phase 11)
    /// </summary>
    public Operation WithDeadline(long latestEndMs)
    {
        TimeWindow = OperationTimeWindow.WithDeadline(latestEndMs);
        return this;
    }

    /// <summary>
    /// 시간 범위 제약 설정 (Phase 11)
    /// </summary>
    public Operation WithTimeBounds(long earliestStartMs, long latestEndMs)
    {
        TimeWindow = OperationTimeWindow.Bounded(earliestStartMs, latestEndMs);
        return this;
    }

    /// <summary>
    /// 일일 작업시간 제약 설정 — 후보 설비 가운데 달력이 있는 첫 설비의 달력(없으면 요청의 첫 달력)의 시간대로 읽고,
    /// 시간대가 없으면 UTC 다.
    /// </summary>
    public Operation WithDailyWorkWindow(TimeSpan begin, TimeSpan end)
    {
        DailyWorkWindow = Models.DailyWorkWindow.FromTimeSpan(begin, end);
        return this;
    }

    /// <summary>
    /// PERT 3-point estimation 설정 (Phase 11)
    /// </summary>
    public Operation WithPert(long optimisticMs, long mostLikelyMs, long pessimisticMs)
    {
        PertDuration = new PertDuration(optimisticMs, mostLikelyMs, pessimisticMs);
        return this;
    }

    /// <summary>
    /// Check if this operation has time window constraints (Phase 11)
    /// </summary>
    public bool HasTimeWindow => TimeWindow?.IsConstrained ?? false;

    /// <summary>
    /// Check if this operation has PERT estimation (Phase 11)
    /// </summary>
    public bool HasPert => PertDuration != null;

    /// <summary>
    /// Get effective process time (PERT mean or fixed) (Phase 11)
    /// </summary>
    public long EffectiveProcessMs => PertDuration != null
        ? (long)Math.Round(PertDuration.MeanMs)
        : Time.ProcessMs;

    /// <summary>
    /// Get process time at confidence level (Phase 11)
    /// z_scores: 0.0=50%, 1.0=85%, 1.645=95%, 2.326=99%
    /// </summary>
    public long ProcessMsAtConfidence(double zScore) => PertDuration != null
        ? (long)Math.Round(PertDuration.AtConfidence(zScore))
        : Time.ProcessMs;

    // ===== Engine DTO Conversion =====

    public OperationDto ToEngineDto() => new()
    {
        Id = Id,
        JobId = JobId,
        Sequence = Sequence,
        OperationType = OperationType,
        Time = new OperationTimeDto
        {
            SetupMs = Time.SetupMs,
            ProcessMs = Time.ProcessMs,
            WaitMs = Time.WaitMs
        },
        ResourceTimes = ResourceTimes.Count == 0 ? null : ResourceTimes.ToDictionary(
            kv => kv.Key,
            kv => new ResourceTimeDto { SetupMs = kv.Value.SetupMs, ProcessMs = kv.Value.ProcessMs, WaitMs = kv.Value.WaitMs }),
        RequiredResources = RequiredResources.Select(r => new ResourceRequirementDto
        {
            ResourceType = r.ResourceType.ToString(),
            Quantity = r.Quantity,
            Candidates = r.Candidates,
            LoadFactor = r.LoadFactor
        }).ToList(),
        MaterialRequirements = MaterialRequirements.Select(m => m.ToDto()).ToList(),
        IsSplittable = IsSplittable,
        Interruptible = IsInterruptible,
        AllowParallel = AllowParallel,
        Dependencies = Dependencies,
        RequiresOperator = RequiresOperator,
        CrewId = CrewId,
        OutsourcingConfig = OutsourcingConfig?.ToDto(),
        TransitTimeMs = TransitTimeMs,
        TimeWindow = EngineTimeWindow(),
        PertDuration = PertDuration,
        DailyWorkWindow = DailyWorkWindow != null ? new DailyWorkWindowDto
        {
            BeginMinute = DailyWorkWindow.BeginMinute,
            EndMinute = DailyWorkWindow.EndMinute,
        } : null,
    };

    /// <summary>The time window with <see cref="EarliestStart"/> in it: the later of the two starts.</summary>
    private OperationTimeWindow? EngineTimeWindow()
    {
        if (EarliestStart is not { } start) return TimeWindow;
        var startMs = new DateTimeOffset(start.ToUniversalTime()).ToUnixTimeMilliseconds();
        return new OperationTimeWindow
        {
            EarliestStartMs = Math.Max(startMs, TimeWindow?.EarliestStartMs ?? startMs),
            LatestStartMs = TimeWindow?.LatestStartMs,
            EarliestEndMs = TimeWindow?.EarliestEndMs,
            LatestEndMs = TimeWindow?.LatestEndMs,
            IsHard = TimeWindow?.IsHard ?? true,
            PenaltyPerMs = TimeWindow?.PenaltyPerMs ?? 0,
        };
    }

    /// <summary>
    /// 이 공정의 독립된 사본. 사본을 고쳐도 원본은 변하지 않는다.
    /// </summary>
    /// <remarks>
    /// <see cref="Resource.DeepClone"/>과 같은 이유로 통째 복사한다 — 26개 필드 중
    /// 다섯 개만 옮기던 재구성 방식이 의존관계·자재·시간창을 시나리오에서
    /// 지우고 있었다.
    /// <see cref="MaterialRequirement"/>는 참조가 공유된다: 자체 컬렉션이 없고
    /// 어떤 시나리오도 그것을 수정하지 않는다. 수정하는 시나리오가 생기면
    /// 그때 이 목록도 원소 단위로 복사해야 한다.
    /// </remarks>
    internal Operation DeepClone()
    {
        var clone = (Operation)MemberwiseClone();
        clone.RequiredResources = [.. RequiredResources.Select(r => r with { Candidates = [.. r.Candidates] })];
        clone.Dependencies = [.. Dependencies];
        clone.ResourceTimes = ResourceTimes.ToDictionary(
            kv => kv.Key,
            kv => new TimeOverrideEntry { SetupMs = kv.Value.SetupMs, ProcessMs = kv.Value.ProcessMs, WaitMs = kv.Value.WaitMs });
        clone.MaterialRequirements = [.. MaterialRequirements];
        clone.InspectionItems = [.. InspectionItems];
        clone.DefectTypes = [.. DefectTypes];
        return clone;
    }
}

/// <summary>
/// Engine DTO (Rust로 전송)
/// </summary>
public class OperationDto
{
    public string Id { get; set; } = string.Empty;
    public string JobId { get; set; } = string.Empty;
    public int Sequence { get; set; }
    public string? OperationType { get; set; }
    public OperationTimeDto Time { get; set; } = new();
    public Dictionary<string, ResourceTimeDto>? ResourceTimes { get; set; }
    public List<ResourceRequirementDto> RequiredResources { get; set; } = [];
    public List<MaterialRequirementDto> MaterialRequirements { get; set; } = [];
    public bool IsSplittable { get; set; }
    public bool Interruptible { get; set; } = true;
    public bool AllowParallel { get; set; }
    public List<string> Dependencies { get; set; } = [];
    public bool RequiresOperator { get; set; } = true;
    public string? CrewId { get; set; }
    public OutsourcingConfigDto? OutsourcingConfig { get; set; }
    public long TransitTimeMs { get; set; }
    public OperationTimeWindow? TimeWindow { get; set; }
    public PertDuration? PertDuration { get; set; }
    public DailyWorkWindowDto? DailyWorkWindow { get; set; }
}

/// <summary>An operation's time on one resource: <c>null</c> fields keep the operation's own.</summary>
public class ResourceTimeDto
{
    public long? SetupMs { get; set; }
    public long? ProcessMs { get; set; }
    public long? WaitMs { get; set; }
}

public class OperationTimeDto
{
    public long SetupMs { get; set; }
    public long ProcessMs { get; set; }
    public long WaitMs { get; set; }
}

public class ResourceRequirementDto
{
    public string ResourceType { get; set; } = string.Empty;
    public int Quantity { get; set; }
    public List<string> Candidates { get; set; } = [];
    public double LoadFactor { get; set; } = 1.0;
}

/// <summary>
/// 일일 작업시간 제약 — 특정 공정이 하루 중 허용되는 시간대
/// </summary>
public class DailyWorkWindow
{
    /// <summary>작업 시작 가능 시각 (자정부터 분, 예: 540=09:00)</summary>
    public int BeginMinute { get; set; }

    /// <summary>작업 종료 시각 (자정부터 분, 예: 1080=18:00)</summary>
    public int EndMinute { get; set; }

    public static DailyWorkWindow FromTimeSpan(TimeSpan begin, TimeSpan end) => new()
    {
        BeginMinute = (int)begin.TotalMinutes,
        EndMinute = (int)end.TotalMinutes,
    };
}

public class DailyWorkWindowDto
{
    public int BeginMinute { get; set; }
    public int EndMinute { get; set; }
}
