using System;
using System.Collections.Generic;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace RadialLauncher.Core.Mascot;

/// <summary>Validated, UI-independent representation of assets/web/mascot/character.json.</summary>
public sealed class CharacterDefinition
{
    [JsonPropertyName("name")]
    public string Name { get; init; }

    [JsonPropertyName("model")]
    public string Model { get; init; }

    [JsonPropertyName("clips")]
    public Dictionary<string, string> Clips { get; init; }

    [JsonPropertyName("steps")]
    public Dictionary<string, string> Steps { get; init; }

    [JsonPropertyName("loop")]
    public List<string> Loop { get; init; }

    [JsonPropertyName("timing")]
    public CharacterTiming Timing { get; init; }

    [JsonPropertyName("morphTargets")]
    public Dictionary<string, string> MorphTargets { get; init; }

    [JsonPropertyName("tuning")]
    public CharacterTuning Tuning { get; init; }

    [JsonPropertyName("fadeSeconds")]
    public double FadeSeconds { get; init; } = 0.2;

    [JsonPropertyName("walk")]
    public CharacterWalk Walk { get; init; }

    [JsonPropertyName("timeline")]
    public Dictionary<string, List<CharacterTimelineEntry>> Timeline { get; init; }

    [JsonPropertyName("clipEvents")]
    public Dictionary<string, List<CharacterClipEvent>> ClipEvents { get; init; }

    public static CharacterDefinition Load(string json)
    {
        if (string.IsNullOrWhiteSpace(json))
            throw new CharacterDefinitionException("character.json is empty.");

        CharacterDefinition definition;
        try
        {
            definition = JsonSerializer.Deserialize<CharacterDefinition>(json);
        }
        catch (JsonException ex)
        {
            throw new CharacterDefinitionException($"character.json is invalid: {ex.Message}", ex);
        }

        if (definition == null)
            throw new CharacterDefinitionException("character.json must contain an object.");

        definition.Validate();
        return definition;
    }

    private void Validate()
    {
        Require(!string.IsNullOrWhiteSpace(Name), "name", "is required.");
        Require(!string.IsNullOrWhiteSpace(Model), "model", "is required.");
        Require(Clips is { Count: > 0 }, "clips", "must contain at least one named clip.");
        foreach (var clip in Clips)
            Require(!string.IsNullOrWhiteSpace(clip.Value), $"clips.{clip.Key}", "is required.");

        string[] requiredSteps = { "enter", "reach", "push", "walkAway", "wait", "react", "exit" };
        Require(Steps != null, "steps", "is required.");
        foreach (string step in requiredSteps)
        {
            Require(Steps.TryGetValue(step, out string clipKey), $"steps.{step}", "is required.");
            Require(Clips.ContainsKey(clipKey), $"steps.{step}", $"references missing clips key '{clipKey}'.");
        }

        Require(Loop is { Count: > 0 }, "loop", "must contain at least one clips key.");
        foreach (string clipKey in Loop)
            Require(Clips.ContainsKey(clipKey), "loop", $"references missing clips key '{clipKey}'.");

        Require(Timing != null, "timing", "is required.");
        Require(double.IsFinite(Timing.PushImpactSeconds) && Timing.PushImpactSeconds >= 0,
            "timing.pushImpactSeconds", "must be a finite non-negative number.");
        string[] timedSteps = { "enter", "reach", "push", "walkAway", "react", "exit", "abort" };
        Require(Timing.StepDurationsSeconds != null, "timing.stepDurationsSeconds", "is required.");
        foreach (string step in timedSteps)
        {
            Require(Timing.StepDurationsSeconds.TryGetValue(step, out double seconds),
                $"timing.stepDurationsSeconds.{step}", "is required.");
            Require(double.IsFinite(seconds) && seconds > 0,
                $"timing.stepDurationsSeconds.{step}", "must be finite and positive.");
        }

        Require(MorphTargets is { Count: > 0 }, "morphTargets", "must contain named targets.");
        foreach (var target in MorphTargets)
            Require(!string.IsNullOrWhiteSpace(target.Value), $"morphTargets.{target.Key}", "is required.");

        Require(Tuning != null, "tuning", "is required.");
        Require(double.IsFinite(Tuning.Scale) && Tuning.Scale > 0,
            "tuning.scale", "must be a finite positive number.");
        Require(double.IsFinite(Tuning.YawDegrees), "tuning.yawDegrees", "must be finite.");
        if (Tuning.ReferencePosition != null)
        {
            Require(double.IsFinite(Tuning.ReferencePosition.X) && Tuning.ReferencePosition.X is >= -1 and <= 1,
                "tuning.referencePosition.x", "must be between -1 and 1.");
            Require(double.IsFinite(Tuning.ReferencePosition.Y) && Tuning.ReferencePosition.Y is >= -1 and <= 1,
                "tuning.referencePosition.y", "must be between -1 and 1.");
        }
    }

    private static void Require(bool condition, string field, string message)
    {
        if (!condition)
            throw new CharacterDefinitionException($"character.json: {field} {message}");
    }
}

public sealed class CharacterTiming
{
    [JsonPropertyName("pushImpactSeconds")]
    public double PushImpactSeconds { get; init; }

    [JsonPropertyName("hitStopSeconds")]
    public double HitStopSeconds { get; init; } = 0.06;

    [JsonPropertyName("recoilRatio")]
    public double RecoilRatio { get; init; } = 0.14;

    [JsonPropertyName("anticipationSeconds")]
    public double AnticipationSeconds { get; init; } = 0.1;

    [JsonPropertyName("yawSmoothSeconds")]
    public double YawSmoothSeconds { get; init; } = 0.15;

    [JsonPropertyName("stepDurationsSeconds")]
    public Dictionary<string, double> StepDurationsSeconds { get; init; }
}

public sealed class CharacterWalk
{
    [JsonPropertyName("strideRatio")]
    public double StrideRatio { get; init; } = 0.72;

    [JsonPropertyName("speedRatio")]
    public double SpeedRatio { get; init; } = 1.65;
}

public sealed class CharacterTimelineEntry
{
    [JsonPropertyName("clip")]
    public string Clip { get; init; }

    [JsonPropertyName("at")]
    public double At { get; init; }

    [JsonPropertyName("event")]
    public string Event { get; init; }
}

public sealed class CharacterClipEvent
{
    [JsonPropertyName("phase")]
    public double? Phase { get; init; }

    [JsonPropertyName("time")]
    public double? Time { get; init; }

    [JsonPropertyName("event")]
    public string Event { get; init; }
}

public sealed class CharacterTuning
{
    [JsonPropertyName("scale")]
    public double Scale { get; init; }

    [JsonPropertyName("yawDegrees")]
    public double YawDegrees { get; init; }

    [JsonPropertyName("referencePosition")]
    public CharacterReferencePosition ReferencePosition { get; init; }
}

public sealed class CharacterReferencePosition
{
    [JsonPropertyName("x")]
    public double X { get; init; }

    [JsonPropertyName("y")]
    public double Y { get; init; }

    [JsonPropertyName("space")]
    public string Space { get; init; }
}

public sealed class CharacterDefinitionException : FormatException
{
    public CharacterDefinitionException(string message) : base(message) { }

    public CharacterDefinitionException(string message, Exception innerException)
        : base(message, innerException) { }
}
