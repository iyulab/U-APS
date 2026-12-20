using System.IO;
using UAPS.SDK.Client;

namespace UAPS.Workbench.Services;

/// <summary>
/// Schedule requests as files, in the format the SDK defines and <c>uaps</c> reads.
/// </summary>
public class FileService
{
    public async Task<ScheduleRequest> ImportJsonAsync(string filePath) =>
        ScheduleRequestJson.Read(await File.ReadAllTextAsync(filePath));

    public Task ExportJsonAsync(string filePath, ScheduleRequest request) =>
        File.WriteAllTextAsync(filePath, ScheduleRequestJson.Write(request));
}
