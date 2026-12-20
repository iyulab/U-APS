using System.Collections;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Json;
using AwesomeAssertions;
using UAPS.SDK.Client;
using UAPS.SDK.Models;
using Xunit;

namespace UAPS.SDK.Tests.Client;

/// <summary>
/// A request written to a file reads back as the same request, and nothing in a file is skipped without a word.
/// </summary>
public class ScheduleRequestJsonTests
{
    [Fact]
    public void Every_model_property_is_carried()
    {
        // Filled by reflection: a property added to a model and not to the file format fails here.
        var request = (ScheduleRequest)ModelFiller.Fill(typeof(ScheduleRequest));
        foreach (var job in request.Jobs)
            foreach (var operation in job.Operations)
                operation.JobId = job.Id; // the file nests operations in their job instead of naming it

        var read = ScheduleRequestJson.Read(ScheduleRequestJson.Write(request));

        ModelFiller.Dump(read).Should().Be(ModelFiller.Dump(request));
    }

    [Fact]
    public void A_request_at_its_defaults_reads_back_the_same()
    {
        var request = new ScheduleRequest
        {
            Jobs = [Job.Create("J1").WithOperation(Operation.Create("O1", "J1", 1).WithEquipment())],
            Resources = [Resource.Equipment("M1")],
        };

        var read = ScheduleRequestJson.Read(ScheduleRequestJson.Write(request));

        ModelFiller.Dump(read).Should().Be(ModelFiller.Dump(request));
    }

    [Fact]
    public void A_value_of_zero_is_not_read_as_the_default()
    {
        var job = Job.Create("J1").WithPriority(0).WithQuantity(0);
        var machine = Resource.Equipment("M1").WithCapacity(0).WithEfficiency(0);

        var read = ScheduleRequestJson.Read(ScheduleRequestJson.Write(new ScheduleRequest { Jobs = [job], Resources = [machine] }));

        (read.Jobs[0].Priority, read.Jobs[0].Quantity).Should().Be((0, 0));
        (read.Resources[0].Capacity, read.Resources[0].Efficiency).Should().Be((0, 0.0));
    }

    [Fact]
    public void The_engine_receives_the_same_request_after_a_round_trip()
    {
        var request = RequestWireContractTests.FullRequest();
        request.Calendars[0].WithTimeZone("Asia/Seoul");

        var read = ScheduleRequestJson.Read(ScheduleRequestJson.Write(request));

        SchedulerClient.SerializeRequest(read).Should().Be(SchedulerClient.SerializeRequest(request));
    }

    [Fact]
    public void A_key_the_format_does_not_have_is_refused_with_its_place()
    {
        const string json = """{ "jobs": [{ "id": "J1", "colour": "red", "operations": [{ "id": "O1", "procesMs": 5 }] }], "notes": {} }""";

        var read = () => ScheduleRequestJson.Read(json);
        read.Should().Throw<JsonException>().WithMessage("*$.jobs[0].colour, $.jobs[0].operations[0].procesMs, $.notes*");

        var reported = new List<string>();
        ScheduleRequestJson.Read(json, reported.Add).Jobs.Should().ContainSingle().Which.Id.Should().Be("J1");
        reported.Should().Equal("$.jobs[0].colour", "$.jobs[0].operations[0].procesMs", "$.notes");
    }

    [Theory]
    [InlineData("""{ "jobs": [{ "id": "J", "operations": [{ "id": "O", "requiredResources": [{ "resourceType": "Robot" }] }] }] }""", "*resourceType*")]
    [InlineData("""{ "jobs": [{ "priority": 1 }] }""", "*id*")]
    [InlineData("""{ "jobs": [null] }""", "*$.jobs[0] is null*")]
    [InlineData("""{ "resources": [{ "id": "M", "capability": "a", "capabilities": ["b"] }] }""", "*'M'*both*")]
    [InlineData("""{ "calendars": [{ "id": "C", "timeZone": "Nowhere/Land" }] }""", "*'C'*Nowhere/Land*")]
    [InlineData("""{ "calendars": [{ "id": "C", "shifts": [{ "days": ["Funday"] }] }] }""", "*days*")]
    [InlineData("null", "*null*")]
    public void A_value_the_format_cannot_hold_is_refused(string json, string message)
    {
        var read = () => ScheduleRequestJson.Read(json);
        read.Should().Throw<JsonException>().WithMessage(message);
    }

    [Fact]
    public void The_short_forms_are_read()
    {
        var read = ScheduleRequestJson.Read("""
            {
              // comments, trailing commas and any key case
              "Jobs": [{ "id": "J1", "dueDateMs": 3600000, "operations": [{
                "id": "O1", "sequence": 1, "processMs": 1000,
                "requiredResources": [{ "resourceType": "worker", "candidates": null }],
              }] }],
              "resources": [{ "id": "W1", "type": "Worker", "capability": "cutting" }],
              "options": { "startTimeMs": 5 },
            }
            """);

        read.StartTimeMs.Should().Be(5);
        read.Jobs[0].DueDate.Should().Be(new DateTime(1970, 1, 1, 1, 0, 0, DateTimeKind.Utc));
        read.Jobs[0].Priority.Should().Be(new Job().Priority);
        read.Jobs[0].Operations[0].JobId.Should().Be("J1");
        read.Jobs[0].Operations[0].RequiredResources.Should().ContainSingle()
            .Which.Should().Match<ResourceRequirement>(r => r.ResourceType == ResourceType.Worker && r.Quantity == 1 && r.Candidates.Count == 0);
        read.Resources[0].Capabilities.Should().Equal("cutting");
    }

    [Fact]
    public void Dates_are_read_as_instants()
    {
        var read = ScheduleRequestJson.Read("""{ "jobs": [{ "id": "A", "dueDate": "2026-01-05T09:00:00+09:00" }] }""");

        read.Jobs[0].DueDate.Should().Be(new DateTime(2026, 1, 5, 0, 0, 0, DateTimeKind.Utc));
        read.Jobs[0].DueDate!.Value.Kind.Should().Be(DateTimeKind.Utc);
    }

    [Fact]
    public void The_Workbench_sample_is_in_this_format_and_schedules()
    {
        var dir = new DirectoryInfo(AppContext.BaseDirectory);
        while (dir != null && !Directory.Exists(Path.Combine(dir.FullName, "UAPS.Workbench"))) dir = dir.Parent;
        var samples = Directory.GetFiles(Path.Combine(dir!.FullName, "UAPS.Workbench", "Samples"), "*.json");
        samples.Should().NotBeEmpty();

        using var client = new SchedulerClient();
        foreach (var sample in samples)
        {
            var result = client.Schedule(ScheduleRequestJson.Read(File.ReadAllText(sample)));
            result.Success.Should().BeTrue($"{sample}: {result.Error}");
        }
    }

    /// <summary>Fills every settable public property of a model graph with a value other than its default, and prints one.</summary>
    private static class ModelFiller
    {
        private static int _next = 10;

        public static object Fill(Type type)
        {
            type = Nullable.GetUnderlyingType(type) ?? type;
            var n = Interlocked.Increment(ref _next);
            if (type == typeof(string)) return $"text-{n}";
            if (type == typeof(bool)) return true;
            if (type == typeof(DateTime)) return new DateTime(2026, 1, 1, 0, 0, 0, DateTimeKind.Utc).AddMinutes(n);
            if (type == typeof(TimeZoneInfo)) return TimeZoneInfo.FindSystemTimeZoneById("Asia/Seoul");
            if (type.IsEnum) return Enum.GetValues(type).Cast<object>().Last();
            if (type.IsPrimitive || type == typeof(decimal)) return Convert.ChangeType(n, type);
            if (type == typeof(SkillMatrix)) return new SkillMatrix().WithDefault(0.5).WithSkill("w", "t", 1.5);
            if (type == typeof(WorkerTimeOverride)) return new WorkerTimeOverride().WithOverride("w", "t", (TimeOverrideEntry)Fill(typeof(TimeOverrideEntry)));
            if (type == typeof(CertificationMatrix)) return new CertificationMatrix().WithCertification((Certification)Fill(typeof(Certification)));
            if (type == typeof(CrewManager)) return new CrewManager().WithCrew((Crew)Fill(typeof(Crew)));
            if (type == typeof(OutsourcingManager)) return new OutsourcingManager().WithProvider((OutsourcingProvider)Fill(typeof(OutsourcingProvider)));
            if (typeof(IList).IsAssignableFrom(type))
            {
                var list = (IList)Activator.CreateInstance(type)!;
                for (var i = 0; i < 2; i++) list.Add(Fill(type.GetGenericArguments()[0]));
                return list;
            }
            if (typeof(IDictionary).IsAssignableFrom(type))
            {
                var map = (IDictionary)Activator.CreateInstance(type)!;
                map.Add($"key-{n}", Fill(type.GetGenericArguments()[1]));
                return map;
            }

            var properties = Settable(type);
            properties.Should().NotBeEmpty($"{type} holds its data out of reach — say here how to fill it");
            var filled = type.GetConstructor(Type.EmptyTypes) is null ? RuntimeHelpers.GetUninitializedObject(type) : Activator.CreateInstance(type)!;
            foreach (var property in properties)
            {
                property.SetValue(filled, property.PropertyType == typeof(bool)
                    ? !(bool)property.GetValue(filled)!
                    : Fill(property.PropertyType));
            }
            return filled;
        }

        public static string Dump(object? value)
        {
            var text = new StringBuilder();
            Append(value, "$");
            return text.ToString();

            void Append(object? at, string path)
            {
                switch (at)
                {
                    case SkillMatrix m: Append(m.ToDto(), path); break;
                    case WorkerTimeOverride o: Append(o.ToDto(), path); break;
                    case CertificationMatrix m: Append(m.Certifications, path); break;
                    case CrewManager m: Append(m.GetAllCrews(), path); break;
                    case OutsourcingManager m: Append(m.Providers, path); break;
                    case TimeZoneInfo zone: text.AppendLine($"{path} = {zone.Id}"); break;
                    case DateTime date: text.AppendLine($"{path} = {date:O}"); break;
                    case null or string or decimal: text.AppendLine($"{path} = {at}"); break;
                    case IDictionary map:
                        foreach (DictionaryEntry entry in map) Append(entry.Value, $"{path}['{entry.Key}']");
                        break;
                    case IEnumerable items:
                        var i = 0;
                        foreach (var item in items) Append(item, $"{path}[{i++}]");
                        text.AppendLine($"{path}.Count = {i}");
                        break;
                    default:
                        if (at.GetType().IsPrimitive || at.GetType().IsEnum) text.AppendLine($"{path} = {at}");
                        else foreach (var p in Settable(at.GetType())) Append(p.GetValue(at), $"{path}.{p.Name}");
                        break;
                }
            }
        }

        private static List<PropertyInfo> Settable(Type type) =>
            [.. type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(p => p.SetMethod?.IsPublic == true && p.GetIndexParameters().Length == 0)];
    }
}
