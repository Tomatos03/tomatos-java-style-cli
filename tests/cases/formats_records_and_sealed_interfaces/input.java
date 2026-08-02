public sealed interface Shape permits Circle, Square {
}

public record Circle(double radius) implements Shape {
}

public record Square(double sideLength) implements Shape {
}
