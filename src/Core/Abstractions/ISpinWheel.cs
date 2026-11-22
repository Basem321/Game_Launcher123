using System.Threading.Tasks;

namespace RadialLauncher.Core.Abstractions;

/// <summary>Small boundary between mascot choreography and the existing wheel spin.</summary>
public interface ISpinWheel
{
    void StartSpin();

    /// <summary>Completes when the wheel has stopped and its target is ready to reveal.</summary>
    Task Completed { get; }
}
