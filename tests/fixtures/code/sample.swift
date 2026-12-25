import Foundation

let limit = 3
var name: String = "x"
typealias Handler = (Int) -> Void

/// A shape.
@objc
public final class Shape<T: Any>: Base, Drawable where T: Equatable {
    private let width: Int
    var area: Double { return 1 }
    static var count = 0

    init(width: Int, height: Int = 1) {
        self.width = width
    }

    deinit {}

    /// Draws it.
    override func draw(on canvas: Canvas, times: Int) async throws -> Bool {
        func local() {}
        return true
    }

    subscript(index: Int) -> Int { return index }

    enum Kind: String {
        case round, square
        case other(Int)
    }
}

struct Point {
    let x: Int
}

protocol Drawable: AnyObject {
    var area: Double { get }
    func draw(on canvas: Canvas) -> Bool
}

extension Shape: CustomStringConvertible {
    var description: String { "" }
    func extra() {}
}

actor Counter {
    func bump() {}
}

func helper<T>(_ value: T) -> T {
    return value
}

var watched: Int = 1 {
    didSet { helper(1) }
}
