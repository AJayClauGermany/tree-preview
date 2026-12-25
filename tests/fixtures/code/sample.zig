//! A module.
const std = @import("std");

pub const limit: usize = 3;
var counter: u32 = 0;

/// A shape.
pub const Shape = struct {
    width: u32,
    height: u32 = 1,

    const Self = @This();

    pub fn init(width: u32) Shape {
        return .{ .width = width };
    }

    fn area(self: Self) u32 {
        return self.width * self.height;
    }
};

const Color = enum { red, green };
const Value = union(enum) { int: i64, none };
const Failure = error{ OutOfMemory, Other };

export fn add(a: i32, b: i32) i32 {
    return a + b;
}

fn List(comptime T: type) type {
    return struct { items: []T };
}

test "adds" {
    _ = add(1, 2);
}
