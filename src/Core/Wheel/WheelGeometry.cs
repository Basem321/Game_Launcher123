#nullable enable
using System;

namespace RadialLauncher.Core.Wheel;

/// <summary>Pure mathematical functions for radial wheel layout, trigonometry, and hit-testing.</summary>
public static class WheelGeometry
{
    public static (double X, double Y) Polar(double cx, double cy, double r, double degrees)
    {
        double rad = degrees * Math.PI / 180.0;
        return (cx + r * Math.Cos(rad), cy + r * Math.Sin(rad));
    }

    public static double SliceSpan(int count) => count <= 0 ? 360.0 : 360.0 / count;

    public static double SliceCenterAngle(int index, int count)
    {
        if (count <= 0) return -90.0;
        return -90.0 + index * (360.0 / count);
    }

    public static int HitTest(double px, double py, double cx, double cy, int count, double deadZone, double outerRadius)
    {
        double dx = px - cx;
        double dy = py - cy;
        double dist = Math.Sqrt(dx * dx + dy * dy);
        if (count <= 0 || dist < deadZone || dist > outerRadius + 64.0) return -1;

        double a = Math.Atan2(dy, dx) * 180.0 / Math.PI;
        double sliceSpan = 360.0 / count;
        double rel = (a + 90.0 + sliceSpan * 0.5) % 360.0;
        if (rel < 0) rel += 360.0;
        return ((int)(rel / sliceSpan)) % count;
    }

    public static bool TryFranchiseHit(
        double px, double py, double cx, double cy, int count, IReadOnlyList<int> franchiseCounts,
        double outerRadius, out int parentIdx, out int childIdx)
    {
        parentIdx = -1;
        childIdx = -1;
        if (count <= 0 || franchiseCounts == null || franchiseCounts.Count < count) return false;

        double dx = px - cx;
        double dy = py - cy;
        double dist = Math.Sqrt(dx * dx + dy * dy);
        if (dist < outerRadius + 6.0 || dist > outerRadius + 62.0) return false;

        double a = Math.Atan2(dy, dx) * 180.0 / Math.PI;
        double sliceSpan = 360.0 / count;
        double rel = (a + 90.0 + sliceSpan * 0.5) % 360.0;
        if (rel < 0) rel += 360.0;
        int idx = ((int)(rel / sliceSpan)) % count;

        int m = franchiseCounts[idx];
        if (m <= 0) return false;

        double fan = FanSpan(m);
        double fanStart = SliceCenterAngle(idx, count) - fan * 0.5;
        double offset = ((a - fanStart) % 360.0 + 360.0) % 360.0;
        if (offset > 180.0) offset -= 360.0;
        if (offset < 0.0 || offset > fan) return false;

        int j = (int)(offset / (fan / m));
        if (j >= m) j = m - 1;

        parentIdx = idx;
        childIdx = j;
        return true;
    }

    public static double FanSpan(int childCount) => Math.Clamp(childCount * 11.0, 26.0, 68.0);

    public static double FanChildAngle(double parentAngle, double fan, int m, int j)
    {
        return parentAngle - fan * 0.5 + ((j + 0.5) * fan / m);
    }

    public static bool IsCenter(double px, double py, double cx, double cy, double centerRadius)
    {
        double dx = px - cx;
        double dy = py - cy;
        return dx * dx + dy * dy <= centerRadius * centerRadius;
    }
}
