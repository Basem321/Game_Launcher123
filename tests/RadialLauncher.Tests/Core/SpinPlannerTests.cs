using System;
using RadialLauncher.Core.Wheel;
using Xunit;

namespace RadialLauncher.Tests.Core;

public class SpinPlannerTests
{
    [Fact]
    public void PlanSpin_FixedSeed_IsDeterministic()
    {
        var plan1 = SpinPlanner.PlanSpin(sliceCount: 8, new Random(42));
        var plan2 = SpinPlanner.PlanSpin(sliceCount: 8, new Random(42));

        Assert.Equal(plan1.TargetSlice, plan2.TargetSlice);
        Assert.Equal(plan1.Steps.Count, plan2.Steps.Count);
        Assert.Equal(plan1.TotalDurationSeconds, plan2.TotalDurationSeconds, precision: 4);

        for (int i = 0; i < plan1.Steps.Count; i++)
        {
            Assert.Equal(plan1.Steps[i].SliceIndex, plan2.Steps[i].SliceIndex);
            Assert.Equal(plan1.Steps[i].DelaySeconds, plan2.Steps[i].DelaySeconds, precision: 4);
        }
    }

    [Fact]
    public void PlanSpin_FinalStep_LandsOnTargetSlice()
    {
        var plan = SpinPlanner.PlanSpin(sliceCount: 8, new Random(123));

        Assert.NotEmpty(plan.Steps);
        var lastStep = plan.Steps[^1];
        Assert.Equal(plan.TargetSlice, lastStep.SliceIndex);
    }

    [Fact]
    public void PlanSpin_TotalDuration_MatchesRequestedDuration()
    {
        const double duration = 2.8;
        var plan = SpinPlanner.PlanSpin(sliceCount: 6, new Random(99), duration);

        Assert.InRange(plan.TotalDurationSeconds, duration - 0.01, duration + 0.01);
    }

    [Fact]
    public void PlanSpin_DeceleratesWithEaseOutCubic()
    {
        var plan = SpinPlanner.PlanSpin(sliceCount: 8, new Random(42));

        double firstDelay = plan.Steps[0].DelaySeconds;
        double lastDelay = plan.Steps[^1].DelaySeconds;

        // Last slice delay should be significantly longer than the first slice delay (deceleration)
        Assert.True(lastDelay > firstDelay * 3, $"Expected last delay ({lastDelay:F3}) > 3x first delay ({firstDelay:F3})");
    }

    [Fact]
    public void PlanSpin_EdgeCases_ZeroAndOneSlice()
    {
        var zeroPlan = SpinPlanner.PlanSpin(sliceCount: 0);
        Assert.Empty(zeroPlan.Steps);

        var singlePlan = SpinPlanner.PlanSpin(sliceCount: 1);
        Assert.Single(singlePlan.Steps);
        Assert.Equal(0, singlePlan.TargetSlice);
    }
}
