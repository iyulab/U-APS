using UAPS.SDK.Client;

namespace UAPS.CLI.Json;

/// <summary>
/// JSON input file parser: the SDK's request format (<see cref="ScheduleRequestJson"/>).
/// </summary>
public class JsonInputParser
{
    /// <summary>
    /// Parse a JSON input file. A key the format does not have is named on standard error and the rest is read.
    /// </summary>
    public ScheduleRequest Parse(string filePath) =>
        ScheduleRequestJson.Read(
            File.ReadAllText(filePath),
            key => Console.Error.WriteLine($"Warning: {key} is not a key of the input format; it is ignored."));
}
