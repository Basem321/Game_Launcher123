#nullable enable

namespace RadialLauncher.Core.Abstractions;

/// <summary>Plays user feedback audio cues and UI sound effects.</summary>
public interface ISoundPlayer
{
    void Play(string soundFile);
}
