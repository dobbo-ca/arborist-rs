
class Test {
    let a: Int
    let b: Int

    init(_ a: Int, _ b: Int) {
        self.a = a
        self.b = b
    }

    convenience override init() {
        self.init(0, 0)
    }

    required init?(from: String) {
        self.init(1, 2)
    }

    required init!(from value: Int) {
        self.init(value, value)
    }
}
