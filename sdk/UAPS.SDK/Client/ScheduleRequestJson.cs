using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using UAPS.SDK.Models;

namespace UAPS.SDK.Client;

/// <summary>
/// A <see cref="ScheduleRequest"/> as a JSON file: the format <c>uaps</c> reads, with every section and field of
/// the request. What is written reads back as the same request — the fields the engine does not use (names, codes,
/// costs) and a calendar's time zone included.
/// </summary>
/// <remarks>
/// Keys are camelCase (read in any case); comments and trailing commas are accepted. A key the format does not
/// have is reported rather than skipped, so a misspelled field cannot change a plan unnoticed.
/// </remarks>
public static class ScheduleRequestJson
{
    /// <summary>Writes <paramref name="request"/> as indented JSON. Fields at their default are left out.</summary>
    /// <exception cref="NotSupportedException">A calendar's time zone has no IANA name, so a file cannot name it.</exception>
    public static string Write(ScheduleRequest request)
    {
        ArgumentNullException.ThrowIfNull(request);
        return JsonSerializer.Serialize(ScheduleRequestDocument.From(request), ScheduleRequestJsonContext.Default.ScheduleRequestDocument);
    }

    /// <summary>Reads a request. A key the format does not have is refused.</summary>
    /// <exception cref="JsonException">The text is not a request in this format; the message says where.</exception>
    public static ScheduleRequest Read(string json)
    {
        var unknown = new List<string>();
        var request = Read(json, unknown.Add);
        return unknown.Count == 0
            ? request
            : throw new JsonException($"The schedule request has keys this format does not have: {string.Join(", ", unknown)}.");
    }

    /// <summary>
    /// Reads a request, passing the path of each key the format does not have (<c>$.jobs[0].colour</c>) to
    /// <paramref name="onUnknownKey"/> and reading the rest.
    /// </summary>
    /// <exception cref="JsonException">The text is not a request in this format; the message says where.</exception>
    public static ScheduleRequest Read(string json, Action<string> onUnknownKey)
    {
        ArgumentNullException.ThrowIfNull(json);
        ArgumentNullException.ThrowIfNull(onUnknownKey);

        var options = ScheduleRequestJsonContext.Default.Options;
        using var parsed = JsonDocument.Parse(json, new JsonDocumentOptions
        {
            CommentHandling = options.ReadCommentHandling,
            AllowTrailingCommas = options.AllowTrailingCommas,
        });
        ReportUnknownKeys(parsed.RootElement, ScheduleRequestJsonContext.Default.ScheduleRequestDocument, "$", onUnknownKey);

        var document = parsed.RootElement.Deserialize(ScheduleRequestJsonContext.Default.ScheduleRequestDocument)
            ?? throw new JsonException("The schedule request is null.");
        return document.ToRequest();
    }

    /// <summary>Walks the text beside the format's own type metadata, so the two cannot name different keys.</summary>
    private static void ReportUnknownKeys(JsonElement element, JsonTypeInfo type, string path, Action<string> report)
    {
        JsonTypeInfo Of(Type member) => type.Options.GetTypeInfo(member);

        switch (type.Kind, element.ValueKind)
        {
            case (JsonTypeInfoKind.Object, JsonValueKind.Object):
                foreach (var member in element.EnumerateObject())
                {
                    var known = type.Properties.FirstOrDefault(p => string.Equals(p.Name, member.Name, StringComparison.OrdinalIgnoreCase));
                    if (known is null) report($"{path}.{member.Name}");
                    else ReportUnknownKeys(member.Value, Of(known.PropertyType), $"{path}.{known.Name}", report);
                }
                break;
            case (JsonTypeInfoKind.Dictionary, JsonValueKind.Object):
                foreach (var member in element.EnumerateObject())
                {
                    var at = $"{path}['{member.Name}']";
                    if (member.Value.ValueKind == JsonValueKind.Null) throw new JsonException($"{at} is null.");
                    ReportUnknownKeys(member.Value, Of(type.ElementType!), at, report);
                }
                break;
            case (JsonTypeInfoKind.Enumerable, JsonValueKind.Array):
                var index = 0;
                foreach (var item in element.EnumerateArray())
                {
                    var at = $"{path}[{index++}]";
                    if (item.ValueKind == JsonValueKind.Null) throw new JsonException($"{at} is null.");
                    ReportUnknownKeys(item, Of(type.ElementType!), at, report);
                }
                break;
        }
    }
}

[JsonSourceGenerationOptions(
    PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase,
    PropertyNameCaseInsensitive = true,
    DefaultIgnoreCondition = JsonIgnoreCondition.WhenWritingNull,
    IgnoreReadOnlyProperties = true,
    RespectNullableAnnotations = true,
    ReadCommentHandling = JsonCommentHandling.Skip,
    AllowTrailingCommas = true,
    UseStringEnumConverter = true,
    WriteIndented = true)]
[JsonSerializable(typeof(ScheduleRequestDocument))]
internal sealed partial class ScheduleRequestJsonContext : JsonSerializerContext;

// The file's shape. Model types that are plain data are used as they are, so a property added to one is in the file
// without further work; the types below are the ones whose file shape differs from the model. The test
// ScheduleRequestJsonTests.Every_model_property_is_carried fails for a property that is added to the model only.

internal sealed class ScheduleRequestDocument
{
    public List<JobDocument>? Jobs { get; set; }
    public List<ResourceDocument>? Resources { get; set; }
    public List<CalendarDocument>? Calendars { get; set; }
    public SetupMatrixCollection? SetupMatrices { get; set; }
    public SkillMatrixDocument? SkillMatrix { get; set; }
    public CertificationMatrixDocument? CertificationMatrix { get; set; }
    public WorkerTimeOverrideDocument? WorkerTimeOverride { get; set; }
    public CrewManagerDocument? CrewManager { get; set; }
    public MaterialManager? MaterialManager { get; set; }
    public OutsourcingManagerDocument? OutsourcingManager { get; set; }
    public DispatchingConfig? DispatchingConfig { get; set; }
    public List<Assignment>? FixedAssignments { get; set; }
    public List<string>? DecisionOrder { get; set; }
    public OptionsDocument? Options { get; set; }

    public static ScheduleRequestDocument From(ScheduleRequest r) => new()
    {
        Jobs = [.. r.Jobs.Select(JobDocument.From)],
        Resources = [.. r.Resources.Select(ResourceDocument.From)],
        Calendars = r.Calendars.Count == 0 ? null : [.. r.Calendars.Select(CalendarDocument.From)],
        SetupMatrices = r.SetupMatrices,
        SkillMatrix = r.SkillMatrix is { } skills ? SkillMatrixDocument.From(skills) : null,
        CertificationMatrix = r.CertificationMatrix is { } certs ? new() { Certifications = [.. certs.Certifications] } : null,
        WorkerTimeOverride = r.WorkerTimeOverride is { } times ? WorkerTimeOverrideDocument.From(times) : null,
        CrewManager = r.CrewManager is { } crews ? new() { Crews = [.. crews.GetAllCrews()] } : null,
        MaterialManager = r.MaterialManager,
        OutsourcingManager = r.OutsourcingManager is { } vendors ? new() { Providers = [.. vendors.Providers] } : null,
        DispatchingConfig = r.DispatchingConfig,
        FixedAssignments = Items(r.FixedAssignments),
        DecisionOrder = Items(r.DecisionOrder),
        Options = new() { StartTimeMs = r.StartTimeMs, Algorithm = r.Algorithm, TimeoutMs = r.TimeoutMs, TardinessWeight = r.TardinessWeight, Parallel = r.Parallel ? true : null },
    };

    public ScheduleRequest ToRequest() => new()
    {
        Jobs = [.. (Jobs ?? []).Select(j => j.ToJob())],
        Resources = [.. (Resources ?? []).Select(r => r.ToResource())],
        Calendars = [.. (Calendars ?? []).Select(c => c.ToCalendar())],
        SetupMatrices = SetupMatrices,
        SkillMatrix = SkillMatrix?.ToMatrix(),
        CertificationMatrix = CertificationMatrix?.Certifications.Aggregate(new CertificationMatrix(), (m, c) => m.WithCertification(c)),
        WorkerTimeOverride = WorkerTimeOverride?.ToOverride(),
        CrewManager = CrewManager?.Crews.Aggregate(new CrewManager(), (m, c) => m.WithCrew(c)),
        MaterialManager = MaterialManager,
        OutsourcingManager = OutsourcingManager?.Providers.Aggregate(new OutsourcingManager(), (m, p) => m.WithProvider(p)),
        DispatchingConfig = DispatchingConfig,
        FixedAssignments = FixedAssignments ?? [],
        DecisionOrder = DecisionOrder ?? [],
        StartTimeMs = Options?.StartTimeMs ?? 0,
        Algorithm = Options?.Algorithm,
        TimeoutMs = Options?.TimeoutMs,
        TardinessWeight = Options?.TardinessWeight,
        Parallel = Options?.Parallel ?? false,
    };

    /// <summary>The value, or <c>null</c> — left out of the file — when it is what a reader assumes without it.</summary>
    internal static T? Unless<T>(T value, T assumed) where T : struct => value.Equals(assumed) ? null : value;

    internal static string? Text(string? value) => string.IsNullOrEmpty(value) ? null : value;

    internal static List<T>? Items<T>(List<T> value) => value.Count == 0 ? null : value;
}

internal sealed class OptionsDocument
{
    public long StartTimeMs { get; set; }
    public SchedulingAlgorithm? Algorithm { get; set; }
    public long? TimeoutMs { get; set; }
    public double? TardinessWeight { get; set; }
    public bool? Parallel { get; set; }
}

internal sealed class JobDocument
{
    private static readonly Job Default = new();

    public required string Id { get; set; }
    public string? ProductName { get; set; }
    public int? Priority { get; set; }
    public int? Quantity { get; set; }
    public DateTime? DueDate { get; set; }
    /// <summary>The due date in epoch milliseconds — read in place of <see cref="DueDate"/>; files are written with the date.</summary>
    public long? DueDateMs { get; set; }
    public DateTime? EarliestStart { get; set; }
    public bool? IsSplittable { get; set; }
    public string? OrderNumber { get; set; }
    public string? ProductCode { get; set; }
    public string? CustomerId { get; set; }
    public string? CustomerName { get; set; }
    public string? SalesOrder { get; set; }
    public decimal? UnitPrice { get; set; }
    public string? Notes { get; set; }
    public string? CreatedBy { get; set; }
    public DateTime? CreatedAt { get; set; }
    public List<OperationDocument>? Operations { get; set; }

    public static JobDocument From(Job j) => new()
    {
        Id = j.Id,
        ProductName = ScheduleRequestDocument.Text(j.ProductName),
        Priority = j.Priority,
        Quantity = j.Quantity,
        DueDate = j.DueDate?.ToUniversalTime(),
        EarliestStart = j.EarliestStart?.ToUniversalTime(),
        IsSplittable = ScheduleRequestDocument.Unless(j.IsSplittable, Default.IsSplittable),
        OrderNumber = ScheduleRequestDocument.Text(j.OrderNumber),
        ProductCode = ScheduleRequestDocument.Text(j.ProductCode),
        CustomerId = ScheduleRequestDocument.Text(j.CustomerId),
        CustomerName = ScheduleRequestDocument.Text(j.CustomerName),
        SalesOrder = ScheduleRequestDocument.Text(j.SalesOrder),
        UnitPrice = ScheduleRequestDocument.Unless(j.UnitPrice, Default.UnitPrice),
        Notes = ScheduleRequestDocument.Text(j.Notes),
        CreatedBy = ScheduleRequestDocument.Text(j.CreatedBy),
        CreatedAt = j.CreatedAt.ToUniversalTime(),
        Operations = [.. j.Operations.Select(OperationDocument.From)],
    };

    public Job ToJob() => new()
    {
        Id = Id,
        ProductName = ProductName ?? Default.ProductName,
        Priority = Priority ?? Default.Priority,
        Quantity = Quantity ?? Default.Quantity,
        DueDate = DueDateMs is { } ms ? DateTimeOffset.FromUnixTimeMilliseconds(ms).UtcDateTime : DueDate?.ToUniversalTime(),
        EarliestStart = EarliestStart?.ToUniversalTime(),
        IsSplittable = IsSplittable ?? Default.IsSplittable,
        OrderNumber = OrderNumber ?? Default.OrderNumber,
        ProductCode = ProductCode ?? Default.ProductCode,
        CustomerId = CustomerId ?? Default.CustomerId,
        CustomerName = CustomerName ?? Default.CustomerName,
        SalesOrder = SalesOrder ?? Default.SalesOrder,
        UnitPrice = UnitPrice ?? Default.UnitPrice,
        Notes = Notes ?? Default.Notes,
        CreatedBy = CreatedBy ?? Default.CreatedBy,
        CreatedAt = CreatedAt?.ToUniversalTime() ?? DateTime.UtcNow,
        Operations = [.. (Operations ?? []).Select(o => o.ToOperation(Id))],
    };
}

internal sealed class OperationDocument
{
    private static readonly Operation Default = new();

    public required string Id { get; set; }
    public int Sequence { get; set; }
    public string? OperationType { get; set; }
    public string? Name { get; set; }
    public long SetupMs { get; set; }
    public long ProcessMs { get; set; }
    public long WaitMs { get; set; }
    public Dictionary<string, TimeOverrideEntry>? ResourceTimes { get; set; }
    public List<ResourceRequirementDocument>? RequiredResources { get; set; }
    public List<string>? Dependencies { get; set; }
    public bool? IsSplittable { get; set; }
    public bool? IsInterruptible { get; set; }
    public bool? AllowParallel { get; set; }
    public bool? RequiresOperator { get; set; }
    public bool? AffectsUtilization { get; set; }
    public DateTime? EarliestStart { get; set; }
    public long? TransitTimeMs { get; set; }
    public List<MaterialRequirement>? MaterialRequirements { get; set; }
    public string? CrewId { get; set; }
    public OutsourcingConfig? OutsourcingConfig { get; set; }
    public TimeWindowDocument? TimeWindow { get; set; }
    public DailyWorkWindow? DailyWorkWindow { get; set; }
    public PertDurationDocument? PertDuration { get; set; }
    public string? ProcessCode { get; set; }
    public string? Description { get; set; }
    public List<string>? InspectionItems { get; set; }
    public List<string>? DefectTypes { get; set; }
    public string? WorkInstructionId { get; set; }
    public decimal? StandardCost { get; set; }

    public static OperationDocument From(Operation o) => new()
    {
        Id = o.Id,
        Sequence = o.Sequence,
        OperationType = o.OperationType,
        Name = ScheduleRequestDocument.Text(o.Name),
        SetupMs = o.Time.SetupMs,
        ProcessMs = o.Time.ProcessMs,
        WaitMs = o.Time.WaitMs,
        ResourceTimes = o.ResourceTimes.Count == 0 ? null : o.ResourceTimes,
        RequiredResources = [.. o.RequiredResources.Select(ResourceRequirementDocument.From)],
        Dependencies = ScheduleRequestDocument.Items(o.Dependencies),
        IsSplittable = ScheduleRequestDocument.Unless(o.IsSplittable, Default.IsSplittable),
        IsInterruptible = ScheduleRequestDocument.Unless(o.IsInterruptible, Default.IsInterruptible),
        AllowParallel = ScheduleRequestDocument.Unless(o.AllowParallel, Default.AllowParallel),
        RequiresOperator = ScheduleRequestDocument.Unless(o.RequiresOperator, Default.RequiresOperator),
        AffectsUtilization = ScheduleRequestDocument.Unless(o.AffectsUtilization, Default.AffectsUtilization),
        EarliestStart = o.EarliestStart?.ToUniversalTime(),
        TransitTimeMs = ScheduleRequestDocument.Unless(o.TransitTimeMs, Default.TransitTimeMs),
        MaterialRequirements = ScheduleRequestDocument.Items(o.MaterialRequirements),
        CrewId = o.CrewId,
        OutsourcingConfig = o.OutsourcingConfig,
        TimeWindow = o.TimeWindow is { } window ? TimeWindowDocument.From(window) : null,
        DailyWorkWindow = o.DailyWorkWindow,
        PertDuration = o.PertDuration is { } pert ? PertDurationDocument.From(pert) : null,
        ProcessCode = ScheduleRequestDocument.Text(o.ProcessCode),
        Description = ScheduleRequestDocument.Text(o.Description),
        InspectionItems = ScheduleRequestDocument.Items(o.InspectionItems),
        DefectTypes = ScheduleRequestDocument.Items(o.DefectTypes),
        WorkInstructionId = ScheduleRequestDocument.Text(o.WorkInstructionId),
        StandardCost = ScheduleRequestDocument.Unless(o.StandardCost, Default.StandardCost),
    };

    public Operation ToOperation(string jobId) => new()
    {
        Id = Id,
        JobId = jobId,
        Sequence = Sequence,
        OperationType = OperationType,
        Name = Name ?? Default.Name,
        Time = new OperationTime(SetupMs, ProcessMs, WaitMs),
        ResourceTimes = ResourceTimes ?? [],
        RequiredResources = [.. (RequiredResources ?? []).Select(r => r.ToRequirement())],
        Dependencies = Dependencies ?? [],
        IsSplittable = IsSplittable ?? Default.IsSplittable,
        IsInterruptible = IsInterruptible ?? Default.IsInterruptible,
        AllowParallel = AllowParallel ?? Default.AllowParallel,
        RequiresOperator = RequiresOperator ?? Default.RequiresOperator,
        AffectsUtilization = AffectsUtilization ?? Default.AffectsUtilization,
        EarliestStart = EarliestStart?.ToUniversalTime(),
        TransitTimeMs = TransitTimeMs ?? Default.TransitTimeMs,
        MaterialRequirements = MaterialRequirements ?? [],
        CrewId = CrewId,
        OutsourcingConfig = OutsourcingConfig,
        TimeWindow = TimeWindow?.ToWindow(),
        DailyWorkWindow = DailyWorkWindow,
        PertDuration = PertDuration?.ToPert(),
        ProcessCode = ProcessCode ?? Default.ProcessCode,
        Description = Description ?? Default.Description,
        InspectionItems = InspectionItems ?? [],
        DefectTypes = DefectTypes ?? [],
        WorkInstructionId = WorkInstructionId ?? Default.WorkInstructionId,
        StandardCost = StandardCost ?? Default.StandardCost,
    };
}

internal sealed class ResourceRequirementDocument
{
    private static readonly ResourceRequirement Default = new();

    public ResourceType ResourceType { get; set; }
    public int? Quantity { get; set; }
    public List<string>? Candidates { get; set; }
    public double? LoadFactor { get; set; }

    public static ResourceRequirementDocument From(ResourceRequirement r) => new()
    {
        ResourceType = r.ResourceType,
        Quantity = r.Quantity,
        Candidates = ScheduleRequestDocument.Items(r.Candidates),
        LoadFactor = ScheduleRequestDocument.Unless(r.LoadFactor, Default.LoadFactor),
    };

    public ResourceRequirement ToRequirement() => new()
    {
        ResourceType = ResourceType,
        Quantity = Quantity ?? Default.Quantity,
        Candidates = Candidates ?? [],
        LoadFactor = LoadFactor ?? Default.LoadFactor,
    };
}

internal sealed class TimeWindowDocument
{
    public long? EarliestStartMs { get; set; }
    public long? LatestStartMs { get; set; }
    public long? EarliestEndMs { get; set; }
    public long? LatestEndMs { get; set; }
    public bool? IsHard { get; set; }
    public double? PenaltyPerMs { get; set; }

    public static TimeWindowDocument From(OperationTimeWindow w) => new()
    {
        EarliestStartMs = w.EarliestStartMs,
        LatestStartMs = w.LatestStartMs,
        EarliestEndMs = w.EarliestEndMs,
        LatestEndMs = w.LatestEndMs,
        IsHard = w.IsHard,
        PenaltyPerMs = ScheduleRequestDocument.Unless(w.PenaltyPerMs, 0.0),
    };

    public OperationTimeWindow ToWindow() => new()
    {
        EarliestStartMs = EarliestStartMs,
        LatestStartMs = LatestStartMs,
        EarliestEndMs = EarliestEndMs,
        LatestEndMs = LatestEndMs,
        IsHard = IsHard ?? true,
        PenaltyPerMs = PenaltyPerMs ?? 0.0,
    };
}

internal sealed class PertDurationDocument
{
    public required long OptimisticMs { get; set; }
    public required long MostLikelyMs { get; set; }
    public required long PessimisticMs { get; set; }

    public static PertDurationDocument From(PertDuration p) => new()
    {
        OptimisticMs = p.OptimisticMs,
        MostLikelyMs = p.MostLikelyMs,
        PessimisticMs = p.PessimisticMs,
    };

    public PertDuration ToPert() => new(OptimisticMs, MostLikelyMs, PessimisticMs);
}

internal sealed class ResourceDocument
{
    private static readonly Resource Default = new();

    public required string Id { get; set; }
    public ResourceKind Type { get; set; }
    public string? Name { get; set; }
    /// <summary>One capability, as it stands — the short form of <see cref="Capabilities"/>.</summary>
    public string? Capability { get; set; }
    public List<string>? Capabilities { get; set; }
    public int? Capacity { get; set; }
    public double? Efficiency { get; set; }
    public string? CalendarId { get; set; }
    public List<TimeSlot>? Unavailable { get; set; }
    public string? LinkedResourceId { get; set; }
    public bool? IsRobot { get; set; }
    public string? Location { get; set; }
    public string? Manufacturer { get; set; }
    public string? Model { get; set; }
    public string? SerialNumber { get; set; }
    public DateTime? AcquisitionDate { get; set; }
    public string? Status { get; set; }
    public string? ManagerId { get; set; }
    public decimal? HourlyCost { get; set; }
    public string? EmployeeId { get; set; }
    public string? Department { get; set; }
    public string? Position { get; set; }
    public DateTime? HireDate { get; set; }
    public string? Contact { get; set; }
    public List<string>? Certifications { get; set; }
    public string? TeamId { get; set; }

    public static ResourceDocument From(Resource r) => new()
    {
        Id = r.Id,
        Type = r.Kind,
        Name = ScheduleRequestDocument.Text(r.Name),
        Capabilities = ScheduleRequestDocument.Items(r.Capabilities),
        Capacity = ScheduleRequestDocument.Unless(r.Capacity, Default.Capacity),
        Efficiency = r.Efficiency,
        CalendarId = ScheduleRequestDocument.Text(r.CalendarId),
        Unavailable = ScheduleRequestDocument.Items(r.Unavailable),
        LinkedResourceId = r.LinkedResourceId,
        IsRobot = ScheduleRequestDocument.Unless(r.IsRobot, Default.IsRobot),
        Location = ScheduleRequestDocument.Text(r.Location),
        Manufacturer = ScheduleRequestDocument.Text(r.Manufacturer),
        Model = ScheduleRequestDocument.Text(r.Model),
        SerialNumber = ScheduleRequestDocument.Text(r.SerialNumber),
        AcquisitionDate = r.AcquisitionDate,
        Status = ScheduleRequestDocument.Text(r.Status),
        ManagerId = ScheduleRequestDocument.Text(r.ManagerId),
        HourlyCost = ScheduleRequestDocument.Unless(r.HourlyCost, Default.HourlyCost),
        EmployeeId = ScheduleRequestDocument.Text(r.EmployeeId),
        Department = ScheduleRequestDocument.Text(r.Department),
        Position = ScheduleRequestDocument.Text(r.Position),
        HireDate = r.HireDate,
        Contact = ScheduleRequestDocument.Text(r.Contact),
        Certifications = ScheduleRequestDocument.Items(r.Certifications),
        TeamId = ScheduleRequestDocument.Text(r.TeamId),
    };

    public Resource ToResource() => new()
    {
        Id = Id,
        Kind = Type,
        Name = Name ?? Default.Name,
        Capabilities = (Capability, Capabilities) switch
        {
            (null, var list) => list ?? [],
            (var one, null) => [one],
            _ => throw new JsonException($"The resource '{Id}' has both 'capability' and 'capabilities'; give one of them."),
        },
        Capacity = Capacity ?? Default.Capacity,
        Efficiency = Efficiency ?? Default.Efficiency,
        CalendarId = CalendarId ?? Default.CalendarId,
        Unavailable = Unavailable ?? [],
        LinkedResourceId = LinkedResourceId,
        IsRobot = IsRobot ?? Default.IsRobot,
        Location = Location ?? Default.Location,
        Manufacturer = Manufacturer ?? Default.Manufacturer,
        Model = Model ?? Default.Model,
        SerialNumber = SerialNumber ?? Default.SerialNumber,
        AcquisitionDate = AcquisitionDate,
        Status = Status ?? Default.Status,
        ManagerId = ManagerId ?? Default.ManagerId,
        HourlyCost = HourlyCost ?? Default.HourlyCost,
        EmployeeId = EmployeeId ?? Default.EmployeeId,
        Department = Department ?? Default.Department,
        Position = Position ?? Default.Position,
        HireDate = HireDate,
        Contact = Contact ?? Default.Contact,
        Certifications = Certifications ?? [],
        TeamId = TeamId ?? Default.TeamId,
    };
}

internal sealed class CalendarDocument
{
    public required string Id { get; set; }
    public string? Name { get; set; }
    /// <summary>The IANA time zone the shifts, breaks and holidays are read in — left out for UTC.</summary>
    public string? TimeZone { get; set; }
    public List<Shift>? Shifts { get; set; }
    public List<BreakTime>? Breaks { get; set; }
    /// <summary>Epoch milliseconds of each holiday's UTC midnight.</summary>
    public List<long>? Holidays { get; set; }
    public List<CalendarException>? Exceptions { get; set; }

    public static CalendarDocument From(Calendar c) => new()
    {
        Id = c.Id,
        Name = ScheduleRequestDocument.Text(c.Name),
        TimeZone = c.TimeZone is { } zone ? IanaId(zone, c.Id) : null,
        Shifts = c.Shifts,
        Breaks = ScheduleRequestDocument.Items(c.Breaks),
        Holidays = ScheduleRequestDocument.Items(c.Holidays),
        Exceptions = ScheduleRequestDocument.Items(c.Exceptions),
    };

    public Calendar ToCalendar() => new()
    {
        Id = Id,
        Name = Name ?? string.Empty,
        TimeZone = TimeZone is { } id
            ? TimeZoneInfo.TryFindSystemTimeZoneById(id, out var zone)
                ? zone
                : throw new JsonException($"The calendar '{Id}' names a time zone this system does not know: '{id}'.")
            : null,
        Shifts = Shifts ?? [],
        Breaks = Breaks ?? [],
        Holidays = Holidays ?? [],
        Exceptions = Exceptions ?? [],
    };

    private static string IanaId(TimeZoneInfo zone, string calendarId) =>
        zone.HasIanaId ? zone.Id
        : TimeZoneInfo.TryConvertWindowsIdToIanaId(zone.Id, out var iana) ? iana
        : throw new NotSupportedException($"The time zone '{zone.Id}' of the calendar '{calendarId}' has no IANA name, so a file cannot name it.");
}

internal sealed class SkillMatrixDocument
{
    public double DefaultProficiency { get; set; } = 1.0;
    public List<SkillDocument> Proficiencies { get; set; } = [];

    public static SkillMatrixDocument From(SkillMatrix m)
    {
        var dto = m.ToDto();
        return new()
        {
            DefaultProficiency = dto.DefaultProficiency,
            Proficiencies = [.. dto.Entries.Select(e => new SkillDocument(e.WorkerId, e.OperationType, e.Proficiency))],
        };
    }

    public SkillMatrix ToMatrix() => Proficiencies.Aggregate(
        new SkillMatrix().WithDefault(DefaultProficiency),
        (m, s) => m.WithSkill(s.WorkerId, s.OperationType, s.Proficiency));
}

internal sealed record SkillDocument(
    [property: JsonRequired] string WorkerId,
    [property: JsonRequired] string OperationType,
    [property: JsonRequired] double Proficiency);

internal sealed class CertificationMatrixDocument
{
    public List<Certification> Certifications { get; set; } = [];
}

internal sealed class WorkerTimeOverrideDocument
{
    public List<WorkerTimeDocument> Overrides { get; set; } = [];

    public static WorkerTimeOverrideDocument From(WorkerTimeOverride o) => new()
    {
        Overrides = [.. o.ToDto().Entries.Select(e => new WorkerTimeDocument
        {
            WorkerId = e.WorkerId,
            OperationType = e.OperationType,
            SetupMs = e.SetupMs,
            ProcessMs = e.ProcessMs,
            WaitMs = e.WaitMs,
        })],
    };

    public WorkerTimeOverride ToOverride() => Overrides.Aggregate(new WorkerTimeOverride(), (o, t) => o.WithOverride(
        t.WorkerId, t.OperationType, new TimeOverrideEntry { SetupMs = t.SetupMs, ProcessMs = t.ProcessMs, WaitMs = t.WaitMs }));
}

internal sealed class WorkerTimeDocument
{
    public required string WorkerId { get; set; }
    public required string OperationType { get; set; }
    public long? SetupMs { get; set; }
    public long? ProcessMs { get; set; }
    public long? WaitMs { get; set; }
}

internal sealed class CrewManagerDocument
{
    public List<Crew> Crews { get; set; } = [];
}

internal sealed class OutsourcingManagerDocument
{
    public List<OutsourcingProvider> Providers { get; set; } = [];
}
