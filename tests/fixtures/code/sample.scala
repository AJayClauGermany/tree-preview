package acme.tools

import scala.collection.mutable

/** A shape. */
sealed abstract class Shape[T](val width: Int) extends Base with Drawable {
  private val items = mutable.Buffer[T]()
  var title: String = ""
  type Key = String

  def area: Double
  override def draw(canvas: Canvas)(implicit ctx: Context): Boolean = {
    def local = 1
    true
  }
}

case class Point(x: Int, y: Int)

trait Drawable {
  def draw(): Unit = ()
}

object Main extends App {
  val limit = 3
  def run(args: Array[String]): Unit = println(limit)
}

enum Color {
  case Red, Green
}

given ordering: Ordering[Point] with {
  def compare(a: Point, b: Point): Int = 0
}

extension (s: String) def shout: String = s.toUpperCase
