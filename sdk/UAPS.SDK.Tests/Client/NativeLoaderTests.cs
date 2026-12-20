using System.Reflection;
using AwesomeAssertions;
using UAPS.SDK.Interop;
using Xunit;

namespace UAPS.SDK.Tests.Client;

/// <summary>A downloaded engine belongs to one version: an upgrade never runs the engine of the version before it.</summary>
public class NativeLoaderTests
{
    [Fact]
    public void The_downloaded_engine_is_kept_by_version_and_defaults_to_this_one()
    {
        var own = typeof(NativeLoader).Assembly.GetCustomAttribute<AssemblyInformationalVersionAttribute>()!
            .InformationalVersion.Split('+')[0];

        NativeLoader.GetLibraryPath().Should().Be(NativeLoader.GetLibraryPath(own));
        NativeLoader.GetLibraryPath().Should().NotBe(NativeLoader.GetLibraryPath("1.0.0"));
        Path.GetFileName(Path.GetDirectoryName(NativeLoader.GetLibraryPath("1.0.0"))).Should().Be("1.0.0");
    }
}
