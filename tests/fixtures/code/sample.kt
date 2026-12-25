package acme.tools

import kotlin.math.max

const val LIMIT = 3
val names: List<String> = listOf()
typealias Handler = (Int) -> Unit

/** A shape. */
sealed class Shape<T : Any>(val width: Int, private var height: Int = 1) : Base(), Drawable {
    private val items = mutableListOf<T>()
    var title: String = ""
        get() = field
    lateinit var later: String

    constructor(side: Int) : this(side, side)

    init {
        println(width)
    }

    override suspend fun draw(canvas: Canvas, times: Int): Boolean {
        fun local() = 1
        return true
    }

    abstract fun area(): Double

    companion object {
        fun create(): Shape<Int> = TODO()
    }
}

data class Point(val x: Int, val y: Int)

interface Drawable {
    fun draw(): Boolean
}

object Registry {
    fun register() {}
}

enum class Color(val rgb: Int) {
    RED(1),
    GREEN(2);

    fun hex() = rgb.toString()
}

fun String.shout(): String = uppercase()

fun <T> generic(value: T) where T : Any {
    println(value)
}
