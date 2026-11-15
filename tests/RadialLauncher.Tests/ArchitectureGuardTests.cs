#nullable enable
using System;
using System.Linq;
using System.Reflection;
using Xunit;

namespace RadialLauncher.Tests;

public class ArchitectureGuardTests
{
    private static readonly Assembly LauncherAssembly = typeof(Program).Assembly;

    [Fact]
    public void Core_MustNotDependOn_Wpf_Drawing_Or_Registry()
    {
        var coreTypes = LauncherAssembly.GetTypes()
            .Where(t => t.Namespace != null && t.Namespace.StartsWith("RadialLauncher.Core"))
            .ToList();

        Assert.NotEmpty(coreTypes);

        var forbiddenNamespaces = new[]
        {
            "System.Windows",
            "System.Drawing",
            "Microsoft.Win32"
        };

        foreach (var type in coreTypes)
        {
            // Check base type
            if (type.BaseType != null && type.BaseType != typeof(object))
            {
                foreach (var forbidden in forbiddenNamespaces)
                {
                    Assert.False(
                        type.BaseType.FullName?.StartsWith(forbidden) == true,
                        $"Core type {type.FullName} inherits from forbidden type {type.BaseType.FullName}");
                }
            }

            // Check fields
            foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static))
            {
                foreach (var forbidden in forbiddenNamespaces)
                {
                    Assert.False(
                        field.FieldType.FullName?.StartsWith(forbidden) == true,
                        $"Core type {type.FullName} has field {field.Name} of forbidden type {field.FieldType.FullName}");
                }
            }

            // Check properties
            foreach (var prop in type.GetProperties(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static))
            {
                foreach (var forbidden in forbiddenNamespaces)
                {
                    Assert.False(
                        prop.PropertyType.FullName?.StartsWith(forbidden) == true,
                        $"Core type {type.FullName} has property {prop.Name} of forbidden type {prop.PropertyType.FullName}");
                }
            }

            // Check methods
            foreach (var method in type.GetMethods(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly))
            {
                foreach (var param in method.GetParameters())
                {
                    foreach (var forbidden in forbiddenNamespaces)
                    {
                        Assert.False(
                            param.ParameterType.FullName?.StartsWith(forbidden) == true,
                            $"Core type {type.FullName} method {method.Name} has parameter of forbidden type {param.ParameterType.FullName}");
                    }
                }
            }
        }
    }

    [Fact]
    public void Media_MustNotDependOn_WpfUiElements()
    {
        var mediaTypes = LauncherAssembly.GetTypes()
            .Where(t => t.Namespace != null && t.Namespace.StartsWith("RadialLauncher.Media"))
            .ToList();

        Assert.NotEmpty(mediaTypes);

        var forbiddenWpfTypes = new[]
        {
            "System.Windows.UIElement",
            "System.Windows.FrameworkElement",
            "System.Windows.Controls",
            "System.Windows.Media.Imaging.BitmapImage"
        };

        foreach (var type in mediaTypes)
        {
            foreach (var prop in type.GetProperties(BindingFlags.Public | BindingFlags.Instance))
            {
                foreach (var forbidden in forbiddenWpfTypes)
                {
                    Assert.False(
                        prop.PropertyType.FullName?.StartsWith(forbidden) == true,
                        $"Media type {type.FullName} exposes UI property {prop.Name} of type {prop.PropertyType.FullName}");
                }
            }
        }
    }
}
