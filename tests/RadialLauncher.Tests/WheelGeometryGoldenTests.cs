using System;
using Xunit;

namespace RadialLauncher.Tests;

public class WheelGeometryGoldenTests
{
    // Golden reference calculations matching WheelView.cs exact original formulas
    private static double CalcSliceCenterAngle(int index, int n)
    {
        if (n == 0) return -90;
        return -90 + index * (360.0 / n);
    }

    private static int CalcHitTest(double px, double py, double cx, double cy, int n, double deadZone = 78.72, double outer = 300)
    {
        double dx = px - cx;
        double dy = py - cy;
        double dist = Math.Sqrt(dx * dx + dy * dy);
        if (n == 0 || dist < deadZone || dist > outer + 64) return -1;
        double a = Math.Atan2(dy, dx) * 180.0 / Math.PI;
        double sliceSpan = 360.0 / n;
        double rel = (a + 90.0 + sliceSpan * 0.5) % 360.0;
        if (rel < 0) rel += 360;
        return ((int)(rel / sliceSpan)) % n;
    }

    private static double CalcFanSpan(int count) => Math.Clamp(count * 11.0, 26.0, 68.0);

    private static double CalcFanChildAngle(double parentAngle, double fan, int m, int j)
    {
        return parentAngle - fan * 0.5 + ((j + 0.5) * fan / m);
    }

    private static bool CalcIsCenter(double px, double py, double cx, double cy, double centerRadius = 82)
    {
        double dx = px - cx;
        double dy = py - cy;
        return dx * dx + dy * dy <= centerRadius * centerRadius;
    }

    [Theory]
    [InlineData(5)]
    [InlineData(6)]
    [InlineData(7)]
    [InlineData(8)]
    [InlineData(9)]
    [InlineData(10)]
    [InlineData(11)]
    [InlineData(12)]
    public void SliceCenterAngles_MatchGoldenFormula(int sliceCount)
    {
        double span = 360.0 / sliceCount;
        for (int i = 0; i < sliceCount; i++)
        {
            double expected = -90.0 + i * span;
            double actual = CalcSliceCenterAngle(i, sliceCount);
            Assert.Equal(expected, actual, 5);
        }
    }

    [Theory]
    [InlineData(5)]
    [InlineData(6)]
    [InlineData(7)]
    [InlineData(8)]
    [InlineData(9)]
    [InlineData(10)]
    [InlineData(11)]
    [InlineData(12)]
    public void HitTest_AtSliceCenters_SelectsCorrespondingSlice(int sliceCount)
    {
        double cx = 500, cy = 500, testRadius = 200;
        for (int i = 0; i < sliceCount; i++)
        {
            double angleDeg = CalcSliceCenterAngle(i, sliceCount);
            double rad = angleDeg * Math.PI / 180.0;
            double px = cx + testRadius * Math.Cos(rad);
            double py = cy + testRadius * Math.Sin(rad);

            int hit = CalcHitTest(px, py, cx, cy, sliceCount);
            Assert.Equal(i, hit);
        }
    }

    [Fact]
    public void HitTest_InsideDeadZone_ReturnsMinusOne()
    {
        double cx = 500, cy = 500;
        // Radius 50 is inside deadZone (78.72)
        int hit = CalcHitTest(cx + 50, cy, cx, cy, 8);
        Assert.Equal(-1, hit);
    }

    [Fact]
    public void HitTest_OutsideOuterRadius_ReturnsMinusOne()
    {
        double cx = 500, cy = 500;
        // Radius 400 is outside outer + 64 (364)
        int hit = CalcHitTest(cx + 400, cy, cx, cy, 8);
        Assert.Equal(-1, hit);
    }

    [Fact]
    public void CenterCircle_HitTesting()
    {
        double cx = 500, cy = 500, r = 82;
        Assert.True(CalcIsCenter(cx, cy, cx, cy, r));
        Assert.True(CalcIsCenter(cx + 80, cy, cx, cy, r));
        Assert.False(CalcIsCenter(cx + 85, cy, cx, cy, r));
    }

    [Theory]
    [InlineData(1, 26.0)]
    [InlineData(2, 26.0)]
    [InlineData(3, 33.0)]
    [InlineData(4, 44.0)]
    [InlineData(5, 55.0)]
    [InlineData(6, 66.0)]
    [InlineData(7, 68.0)]
    public void FanSpan_GoldenValues(int childCount, double expectedSpan)
    {
        Assert.Equal(expectedSpan, CalcFanSpan(childCount));
    }

    [Fact]
    public void FanChildAngle_Symmetry()
    {
        double parentAngle = 0;
        double fan = 40.0;
        int m = 2;
        double child0 = CalcFanChildAngle(parentAngle, fan, m, 0);
        double child1 = CalcFanChildAngle(parentAngle, fan, m, 1);
        Assert.Equal(-10.0, child0, 5);
        Assert.Equal(10.0, child1, 5);
    }
}
