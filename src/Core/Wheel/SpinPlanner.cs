#nullable enable
using System;
using System.Collections.Generic;

namespace RadialLauncher.Core.Wheel;

/// <summary>
/// A scheduled step during a wheel spin animation.
/// </summary>
public record SpinStep(int SliceIndex, double DelaySeconds, double CumulativeSeconds);

/// <summary>
/// Execution plan for the "Surprise Me" (Spin) feature:
/// Selects a target slice, plans 2-3 full revolutions with ease-out cubic deceleration over ~2.8s.
/// </summary>
public class SpinPlan
{
    public int TargetSlice { get; init; }
    public IReadOnlyList<SpinStep> Steps { get; init; } = Array.Empty<SpinStep>();
    public double TotalDurationSeconds { get; init; }
}

public static class SpinPlanner
{
    public const double DefaultDurationSeconds = 2.8;
    public const int DefaultFullRevolutions = 2;

    public static SpinPlan PlanSpin(int sliceCount, Random? random = null, double totalDuration = DefaultDurationSeconds)
    {
        if (sliceCount <= 0)
        {
            return new SpinPlan { TargetSlice = 0, Steps = Array.Empty<SpinStep>(), TotalDurationSeconds = 0 };
        }

        if (sliceCount == 1)
        {
            return new SpinPlan
            {
                TargetSlice = 0,
                Steps = new List<SpinStep> { new SpinStep(0, totalDuration, totalDuration) },
                TotalDurationSeconds = totalDuration
            };
        }

        var rnd = random ?? new Random();
        int targetSlice = rnd.Next(sliceCount);

        // 2 full revolutions + offset to target (1-based count so last step k=totalHops-1 lands on targetSlice)
        int totalHops = (DefaultFullRevolutions * sliceCount) + targetSlice + 1;
        if (totalHops < sliceCount * 2) totalHops += sliceCount;

        // Ease-out cubic timing: compute raw weights that increase cubically
        // raw_weight[k] = 1.0 + 9.0 * (k / (totalHops - 1))^3
        double[] rawWeights = new double[totalHops];
        double weightSum = 0;
        for (int k = 0; k < totalHops; k++)
        {
            double progress = (double)k / (totalHops - 1);
            // Cubic ease-out weight curve: starts light, ends heavy (longer delays)
            double w = 0.12 + 0.88 * Math.Pow(progress, 3);
            rawWeights[k] = w;
            weightSum += w;
        }

        var steps = new List<SpinStep>(totalHops);
        double cumulative = 0;
        for (int k = 0; k < totalHops; k++)
        {
            int sliceIndex = k % sliceCount;
            double delay = (rawWeights[k] / weightSum) * totalDuration;
            cumulative += delay;
            steps.Add(new SpinStep(sliceIndex, delay, cumulative));
        }

        return new SpinPlan
        {
            TargetSlice = targetSlice,
            Steps = steps,
            TotalDurationSeconds = cumulative
        };
    }
}
