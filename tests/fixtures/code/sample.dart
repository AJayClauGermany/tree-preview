import 'dart:async';

const int limit = 3;
final name = 'x';
typedef Callback = void Function(int);

/// A shape.
abstract class Shape<T> extends Base with Mixin implements Other {
  final double width;
  static int count = 0;

  Shape(this.width);
  Shape.square(double side) : width = side;
  factory Shape.from(Map json) => throw json;

  double get area => width;
  set area(double value) {}
  double scale(double by) {
    return width * by;
  }

  void draw();
}

mixin Mixin on Base {
  void mix() {}
}

enum Color { red, green }

extension Ext on String {
  int twice() => length * 2;
}

Future<void> main(List<String> args) async {
  print(args);
}
