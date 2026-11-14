using System;
using Xunit;
using RadialLauncher.Core.Wheel;

namespace RadialLauncher.Tests;

public class WheelGeometryGoldenTests
{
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
            double actual = WheelGeometry.SliceCenterAngle(i, sliceCount);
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
            double angleDeg = WheelGeometry.SliceCenterAngle(i, sliceCount);
            double rad = angleDeg * Math.PI / 180.0;
            double px = cx + testRadius * Math.Cos(rad);
            double py = cy + testRadius * Math.Sin(rad);

            int hit = WheelGeometry.HitTest(px, py, cx, cy, sliceCount, 78.72, 300);
            Assert.Equal(i, hit);
        }
    }

    [Fact]
    public void HitTest_InsideDeadZone_ReturnsMinusOne()
    {
        double cx = 500, cy = 500;
        // Radius 50 is inside deadZone (78.72)
        int hit = WheelGeometry.HitTest(cx + 50, cy, cx, cy, 8, 78.72, 300);
        Assert.Equal(-1, hit);
    }

    [Fact]
    public void HitTest_OutsideOuterRadius_ReturnsMinusOne()
    {
        double cx = 500, cy = 500;
        // Radius 400 is outside outer + 64 (364)
        int hit = WheelGeometry.HitTest(cx + 400, cy, cx, cy, 8, 78.72, 300);
        Assert.Equal(-1, hit);
    }

    [Fact]
    public void CenterCircle_HitTesting()
    {
        double cx = 500, cy = 500, r = 82;
        Assert.True(WheelGeometry.IsCenter(cx, cy, cx, cy, r));
        Assert.True(WheelGeometry.IsCenter(cx + 80, cy, cx, cy, r));
        Assert.False(WheelGeometry.IsCenter(cx + 85, cy, cx, cy, r));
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
        Assert.Equal(expectedSpan, WheelGeometry.FanSpan(childCount));
    }

    [Fact]
    public void FanChildAngle_Symmetry()
    {
        double parentAngle = 0;
        double fan = 40.0;
        int m = 2;
        double child0 = WheelGeometry.FanChildAngle(parentAngle, fan, m, 0);
        double child1 = WheelGeometry.FanChildAngle(parentAngle, fan, m, 1);
        Assert.Equal(-10.0, child0, 5);
        Assert.Equal(10.0, child1, 5);
    }
}
